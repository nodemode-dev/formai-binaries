#!/usr/bin/env python3
"""Convert Blender's Human Base Meshes bundle into the F3BASE files form3d's frg-basemesh reads.

    python -I form3d-basemeshes/convert.py --bundle human-base-meshes-bundle-v1_4_1.zip --out DIR [--weights DIR]

Run without --weights first, then bake/ on DIR, then again with the weights bake/ wrote. It runs offline, in a scratch virtual environment holding Blender's own Python module (bpy 5.0.1, Python 3.11,
which brings numpy); nothing of Blender ships. The bundle must have the SHA-256 basemeshes.json pins. Every entry
of basemeshes.json becomes meshes/<id>.f3base, export/<id>.glb, export/<id>.obj and thumbnails/<id>.png in DIR,
beside index.json and a SHA256SUMS over all of them; pack.py packs DIR when that SHA256SUMS is the pinned one.

Space: metres, Y up, facing +Z, the character's left at +X (the bundle's x, z, -y). Bodies and the skeleton keep
their height above the floor (y = 0) and their depth and are centred on x = 0 by their root's display offset;
everything else is moved so its own origin is at 0. No scale is changed.

F3BASE (format 1), little-endian: the magic b"F3BASE\\0\\0", u32 format, u32 length of the META JSON, the JSON padded
with spaces so that the data after it starts at a multiple of 4, then the data. An array in META is
{"at": byte offset in the data, "n": number of items}, starting at a multiple of 4. META holds id, name, category,
style, sex, description, authors, height, parts, on a person `depicts` ("adult", "young-looking" or "child"; a shape key of a child's head has its
own, "child") and, on the four sculpting bodies, joints (see joints.json) and weights: the
skin weights of the first part's cage, as joints (names), counts (n = vertices, u8), then for all vertices in turn
influences (u8, places in joints) and values (u16, summing to 65535 per vertex).
Each part has
  name, side ("l", "r" or null), role, vertices, faces, corners, levels (0 when the cage is all there is)
  positions   n = vertices, f32[3]
  sizes       n = faces, u8 corners of each face; absent when every face is a quad
  indices     n = corners, u32, counter-clockwise seen from outside
  uvs, uv_indices   n distinct f32[2] (v up), and n = corners u32 into them; absent without a UV map
  face_sets   n = faces, u16; absent when the part has one set
  creases     n edges as u32[2], crease_values n f32 (0 to 1); absent without creases
  detail      n = vertices at the finest level, i16[3], with "step" in metres: the offset from the linear refinement
  keys        shape keys: name, deltas (n = vertices, f32[3]), and detail (as above, on the refined deltas)
Linear refinement, `levels` times: the vertices keep their numbers, then one vertex at the middle of every edge in
ascending order of (lower, higher) vertex number, then one at the mean of every face; a face with corners v0..vk-1
becomes the quads (v_i, middle of v_i v_i+1, face, middle of v_i-1 v_i). So the first vertices of the finest level
are the vertices of every level before it.
Vertices no face uses are left out.

LAYERS names the two bodies that wear a base layer: their surface between its hems is made plain and moved out before
anything is written, at the cage and at the finest level. META and the index have base_layer (true), base_layer_parts
(part name to the face set that is the layer, null for a whole part) and base_layer_color (linear RGBA); a part has
base_layer ({"face_set": n} or true). Their thumbnails are drawn here, and an export/<id>.mtl goes with the OBJ.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import struct
import tempfile
import zipfile
import zlib
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
MAGIC = b"F3BASE\0\0"
FORMAT = 1
CLAY = [0.6, 0.55, 0.5, 1.0]
GREY = [0.3, 0.3, 0.3, 1.0]
# hems: the loop where face sets a and b meet, or the loop so many rings from it into set c; core: a loop under the layer;
# volumes: the hem's ring over the cap at a limb's lower end, None for the whole volume
LAYERS = {
    "body-female-stylized": {"parts": 1, "part": "body","hems": ((0, 14, None, 0), (16, 17, 17, 7), (11, 12, 11, 11)), "core": (13, 14)},
    "body-female-primitive-stylized": {
        "parts": 11,
        "volumes": {"shoulder": None, "chest": None, "belly": None, "pelvis": None, "arm_upper": 2, "leg_upper": 4},
        "trunk": ("chest", "belly", "pelvis"),
        "sunk":{"breast": "chest_front"},
    },
}


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def edges_of(sizes: np.ndarray, corners: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    start = np.concatenate([[0], np.cumsum(sizes)[:-1]]).astype(np.int64)
    face = np.repeat(np.arange(len(sizes)), sizes)
    k = np.arange(len(corners)) - start[face]
    following = np.where(k + 1 == sizes[face], start[face], np.arange(len(corners)) + 1)
    previous = np.where(k == 0, start[face] + sizes[face] - 1, np.arange(len(corners)) - 1)
    pair = np.sort(np.stack([corners, corners[following]], axis=1), axis=1).astype(np.int64)
    edges, edge = np.unique(pair, axis=0, return_inverse=True)
    return face, previous, edges, edge.reshape(-1)


def refine(count: int, sizes: np.ndarray, corners: np.ndarray) -> tuple[int, np.ndarray, np.ndarray, tuple]:
    face, previous, edges, edge = edges_of(sizes, corners)
    mid = count + edge
    centre = count + len(edges) + face
    quads = np.stack([corners, mid, centre, mid[previous]], axis=1)
    return count + len(edges) + len(sizes), np.full(len(quads), 4), quads.reshape(-1), (sizes, corners, face, edges)


def refine_values(values: np.ndarray, step: tuple) -> np.ndarray:
    sizes, corners, face, edges = step
    middle = (values[edges[:, 0]] + values[edges[:, 1]]) * 0.5
    total = np.zeros((len(sizes), values.shape[1]))
    np.add.at(total, face, values[corners])
    return np.concatenate([values, middle, total / sizes[:, None]])


def ladder(count: int, sizes: np.ndarray, corners: np.ndarray, levels: int) -> tuple[np.ndarray, list, int]:
    steps = []
    for _ in range(levels):
        count, sizes, corners, step = refine(count, sizes, corners)
        steps.append(step)
    return corners.reshape(-1, 4), steps, count


def climb(values: np.ndarray, steps: list) -> np.ndarray:
    values = values.astype(np.float64)
    for step in steps:
        values = refine_values(values, step)
    return values


def flood(ours: np.ndarray, theirs: np.ndarray, first: int) -> tuple[np.ndarray, np.ndarray]:
    """For one refined face, the row and rotation in `theirs` of every quad of `ours`."""
    near = {}
    for table, quads in ((0, ours), (1, theirs)):
        for q, quad in enumerate(quads):
            for k in range(4):
                near[(table, int(quad[k]), int(quad[(k + 1) % 4]))] = (q, k)
    row = np.full(len(ours), -1)
    turn = np.zeros(len(ours), np.int64)
    found = np.argwhere(theirs == first)
    if len(found) != 1:
        raise SystemExit("a refined face does not hold its first corner once")
    row[0], turn[0] = found[0]
    todo = [0]
    while todo:
        q = todo.pop()
        for k in range(4):
            a, b = int(ours[q][k]), int(ours[q][(k + 1) % 4])
            other = near.get((0, b, a))
            if other is None or row[other[0]] >= 0:
                continue
            t = theirs[row[q]]
            hit = near.get((1, int(t[(k + 1 + turn[q]) % 4]), int(t[(k + turn[q]) % 4])))
            if hit is None:
                raise SystemExit("a refined face is not the grid this converter knows")
            row[other[0]] = hit[0]
            turn[other[0]] = (hit[1] - other[1]) % 4
            todo.append(other[0])
    return row, turn


def matched(kept: np.ndarray, sizes: np.ndarray, corners: np.ndarray, levels: int, theirs: np.ndarray) -> tuple[np.ndarray, list]:
    """The number in Blender's evaluated mesh of every vertex of our refinement, checked to be one to one."""
    quads, steps, made = ladder(len(kept), sizes, corners, levels)
    if made != len(np.unique(theirs)) or len(quads) != len(theirs):
        raise SystemExit(f"the refinement has {made} vertices and {len(quads)} quads, Blender's {len(np.unique(theirs))} and {len(theirs)}")
    to = np.full(made, -1, np.int64)
    per = sizes * 4 ** (levels - 1)
    start = np.concatenate([[0], np.cumsum(per)[:-1]])
    corner = np.concatenate([[0], np.cumsum(sizes)[:-1]])
    known: dict[int, tuple[np.ndarray, np.ndarray]] = {}
    for size in np.unique(sizes):
        which = np.flatnonzero(sizes == size)
        f = which[0]
        rows = np.arange(per[f])
        known[size] = flood(quads[start[f] + rows], theirs[start[f] + rows], int(kept[corners[corner[f]]]))
        row, turn = known[size]
        ours = quads[(start[which][:, None] + rows).reshape(-1)]
        block = theirs[(start[which][:, None] + row).reshape(-1)]
        roll = (np.arange(4) + np.tile(turn, len(which))[:, None]) % 4
        block = np.take_along_axis(block, roll, axis=1)
        to[ours.reshape(-1)] = block.reshape(-1)
        if not (to[ours] == block).all():
            raise SystemExit("Blender's refined faces do not follow one grid")
    if len(np.unique(to)) != made or not np.array_equal(to[: len(kept)], kept):
        raise SystemExit("the refinement does not match Blender's one to one")
    full = np.sort(np.sort(to[quads], axis=1).view("i8,i8,i8,i8").reshape(-1))
    if not np.array_equal(full, np.sort(np.sort(theirs.astype(np.int64), axis=1).view("i8,i8,i8,i8").reshape(-1))):
        raise SystemExit("the refined quads are not Blender's")
    return to, steps


class Blob:
    def __init__(self) -> None:
        self.data = bytearray()

    def add(self, array: np.ndarray, n: int | None = None) -> dict:
        self.data += b"\0" * (-len(self.data) % 4)
        at = len(self.data)
        self.data += np.ascontiguousarray(array).tobytes()
        return {"at": at, "n": len(array) if n is None else n}


def quantized(blob: Blob, exact: np.ndarray, linear: np.ndarray) -> dict:
    offset = exact - linear
    step = float(np.abs(offset).max()) / 32767 or 1e-9
    row = blob.add(np.rint(offset / step).astype("<i2"))
    return row | {"step": step}


def read(ob, bpy) -> dict:
    """The object's cage in world space (Blender's axes): the mesh with its mirror applied, its attributes and keys."""
    shown = {m.name: m.show_viewport for m in ob.modifiers}
    for m in ob.modifiers:
        if m.type not in ("MIRROR", "SUBSURF", "MULTIRES"):
            raise SystemExit(f"{ob.name}: a {m.type} modifier, which this converter does not know")
        m.show_viewport = m.type == "MIRROR"
    if ob.data.shape_keys:
        ob.show_only_shape_key = False
        for key in ob.data.shape_keys.key_blocks:
            key.value = 0.0
    ob.update_tag()
    evaluated = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me = evaluated.to_mesh()
    out = {
        "co": pull(me.vertices, "co", 3, np.float32).astype(np.float64),
        "sizes": pull(me.polygons, "loop_total", 1, np.int32).astype(np.int64),
        "corners": pull(me.loops, "vertex_index", 1, np.int32).astype(np.int64),
        "uv": pull(me.uv_layers.active.uv, "vector", 2, np.float32) if me.uv_layers.active else None,
        "sets": pull(me.attributes[".sculpt_face_set"].data, "value", 1, np.int32) if ".sculpt_face_set" in me.attributes else None,
        "creases": None,
    }
    if "crease_edge" in me.attributes:
        value = pull(me.attributes["crease_edge"].data, "value", 1, np.float32)
        ends = pull(me.edges, "vertices", 2, np.int32)
        if (value > 0).any():
            out["creases"] = (ends[value > 0], value[value > 0])
    evaluated.to_mesh_clear()
    for m in ob.modifiers:
        m.show_viewport = shown[m.name]
    return out


def pull(rows, field: str, width: int, kind) -> np.ndarray:
    out = np.empty(len(rows) * width, kind)
    rows.foreach_get(field, out)
    return out.reshape(-1, width) if width > 1 else out


def finest(ob, bpy) -> tuple[int, np.ndarray, np.ndarray]:
    levels = 0
    for m in ob.modifiers:
        if m.type == "MULTIRES":
            levels = m.levels = m.total_levels
        elif m.type == "SUBSURF":
            levels = m.levels
        m.show_viewport = True
    if levels == 0:
        return 0, np.empty((0, 3)), np.empty((0, 4), np.int64)
    ob.update_tag()
    evaluated = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me = evaluated.to_mesh()
    co = pull(me.vertices, "co", 3, np.float32).astype(np.float64)
    corners = pull(me.loops, "vertex_index", 1, np.int32).astype(np.int64).reshape(-1, 4)
    evaluated.to_mesh_clear()
    return levels, co, corners


def part_name(name: str, entry: dict) -> tuple[str, str | None]:
    text = re.sub(r"^GEO-", "", name.strip()).replace("skeletion.", "").replace("ripcage", "ribcage")
    side = {".L": "l", ".R": "r"}.get(text[-2:])
    text = text[:-2] if side else text
    text = re.sub(r"_?(primitive|primitve|primtive|female|male|stylized|realistic|sculpting|animation)(?=_|\.|$)", "", text)
    text = re.sub(r"[^a-z0-9]+", "_", text.lower()).strip("_") or entry["category"]
    text = re.sub(r"^(body|head)_(?=eye|iris|sclera)", "", text).replace("teo_big", "toe_big").replace("tibula", "tibia").replace("foot_005", "foot")
    text = re.sub(r"^spine_thoracic_(\d+)$", r"spine_thoracic_t\1", text)
    if entry["category"] == text or len(entry["objects_seen"]) == 1:
        text = entry["category"]
    return (f"{text}_{side}" if side else text), side


def role_of(name: str, entry: dict) -> str:
    if entry["category"] == "skeleton":
        return "bone"
    for word in ("iris", "eyelid", "eye", "sclera"):
        if word in name:
            return "eye" if word == "sclera" else word
    return "surface"


def place(co: np.ndarray, matrix: np.ndarray, anchor: np.ndarray) -> np.ndarray:
    world = co @ matrix[:3, :3].T + matrix[:3, 3] - anchor
    return np.stack([world[:, 0], world[:, 2], -world[:, 1]], axis=1)


def turned(vectors: np.ndarray, matrix: np.ndarray) -> np.ndarray:
    world = vectors @ matrix[:3, :3].T
    return np.stack([world[:, 0], world[:, 2], -world[:, 1]], axis=1)


def flip(sizes: np.ndarray, corners: np.ndarray) -> np.ndarray:
    """The order that turns every face round and keeps its first corner."""
    start = np.concatenate([[0], np.cumsum(sizes)[:-1]])
    face = np.repeat(np.arange(len(sizes)), sizes)
    k = np.arange(len(corners)) - start[face]
    return start[face] + (-k) % sizes[face]


def rings(edges: np.ndarray, start: np.ndarray, allowed: np.ndarray) -> np.ndarray:
    far = np.where(start, 0, -1)
    now, k = start, 0
    while now.any():
        k += 1
        near = np.zeros(len(start), bool)
        near[edges[now[edges[:, 0]], 1]] = True
        near[edges[now[edges[:, 1]], 0]] = True
        now = near & allowed & (far < 0)
        far[now] = k
    return far


def relax(values: np.ndarray, edges: np.ndarray, passes: int, rate: np.ndarray) -> np.ndarray:
    count = np.bincount(edges.reshape(-1), minlength=len(values))[:, None]
    for _ in range(passes):
        total = np.zeros_like(values)
        np.add.at(total, edges[:, 0], values[edges[:, 1]])
        np.add.at(total, edges[:, 1], values[edges[:, 0]])
        values = values + rate * (total / count - values)
    return values


def draped(v: np.ndarray, edges: np.ndarray, corners: np.ndarray, tris: np.ndarray, under: np.ndarray, ease: np.ndarray, passes: int, reach: int) -> tuple[np.ndarray, np.ndarray]:
    """The surface smoothed until it is plain, then lifted over the smoothed outline of what it was; and its normals."""
    flat = relax(v, edges, passes, 0.7 * ease)
    normal = smooth(flat, corners, tris)
    lift = ((v - flat) * normal).sum(axis=1)[:, None] * under[:, None]
    for _ in range(reach):
        most = lift.copy()
        np.maximum.at(most, edges[:, 0], lift[edges[:, 1]])
        np.maximum.at(most, edges[:, 1], lift[edges[:, 0]])
        lift = most * under[:, None]
    lift = relax(lift * ease, edges, 8 * reach, 0.5 * ease)
    normal = relax(normal, edges, 6 * reach, 0.5 * ease)
    normal /= np.maximum(np.linalg.norm(normal, axis=1), 1e-30)[:, None]
    return flat + normal * (lift + 0.003) * under[:, None], normal


def base_layer(rest:np.ndarray, sizes: np.ndarray, corners: np.ndarray, sets: np.ndarray, table: dict, spec: dict) -> tuple[np.ndarray, np.ndarray]:
    """The body with a plain fitted base layer for its surface between the hems, and which faces the layer is."""
    v, n = rest.astype(np.float64), len(rest)
    face, _, edges, _ = edges_of(sizes, corners)
    tris = triangles(sizes)

    def touching(which: int) -> np.ndarray:
        out = np.zeros(n, bool)
        out[corners[sets[face] == which]] = True
        return out

    hem = np.zeros(n, bool)
    for a, b, into, steps in spec["hems"]:
        loop = touching(a) & touching(b)
        hem |= loop if steps == 0 else rings(edges, loop, touching(into)) == steps
    under = rings(edges, touching(spec["core"][0]) & touching(spec["core"][1]), ~hem) >= 0
    row = {tuple(p): i for i, p in enumerate(rest.tolist())}
    twin = np.array([row[(-x if x else x, y, z)] for x, y, z in rest.tolist()])
    far = rings(edges, hem, under | hem)
    ease = (np.clip(far / 6, 0, 1) * under)[:, None]
    out, normal = draped(v, edges, corners, tris, under, ease, 40, 4)
    first = far == 1
    edge = np.zeros((n, 3))
    held = np.zeros((n, 1))
    for a, b in (edges.T, edges.T[::-1]):
        pick = first[a] & hem[b]
        np.add.at(edge, a[pick], v[b[pick]])
        np.add.at(held, a[pick], 1)
    out[first] += 0.8 * (edge / np.maximum(held, 1) + normal * 0.003 - out)[first]

    rows = [j["of"] for j in (*table["joints"], *table["markers"]) if "of" in j]
    pull_on = np.zeros((n, len(rows)))
    for k, of in enumerate(rows):
        for weight, which in of:
            pull_on[which, k] += weight / len(which)
    pull_on = pull_on[:, (np.abs(pull_on) * under[:, None]).sum(axis=0) > 0]
    spread = relax(pull_on * ease, edges, 150, 0.5 * ease) * ease
    for _ in range(4):
        own = out[:, 0] * np.sign(v[:, 0])
        out[:, 0] = np.where(under, np.sign(v[:, 0]) * np.maximum(own, np.minimum(np.abs(v[:, 0]), 0.0015)), v[:, 0])
        out += spread @ (np.linalg.pinv(pull_on.T @ spread, rcond=1e-9) @ (pull_on.T @ (v - out)))
        out = (out + out[twin] * [-1, 1, 1]) / 2
    out[~under] = v[~under]
    worn = np.zeros(len(sizes), bool)
    np.logical_or.at(worn, face, under[corners])
    return out.astype("<f4"), worn


def sleeve(at: np.ndarray, sizes: np.ndarray, corners: np.ndarray, steps: int | None) -> np.ndarray:
    """The faces of a limb's cage above the loop `steps` rings over the cap at its lower end."""
    if steps is None:
        return np.ones(len(sizes), bool)
    face, _, edges, _ = edges_of(sizes, corners)
    tip = np.unique(face[corners == at[:, 1].argmin()])
    cap = np.zeros(len(at), bool)
    cap[corners[np.isin(face, tip)]] = True
    over = rings(edges, cap, np.ones(len(at), bool)) >= steps
    return np.bincount(face, over[corners]) == sizes


def volume(at: np.ndarray, sizes: np.ndarray, corners: np.ndarray, worn: np.ndarray, level: int, plain: bool, middle: np.ndarray | None) -> np.ndarray:
    """A separate volume at one level with the layer on its `worn` faces: 3 mm larger, made plain first on the trunk, or a small ball inside its neighbours."""
    if middle is not None:
        out = at - middle
        return middle - [0.0, 0.0, 0.04] + 0.02 * out / np.linalg.norm(out, axis=1)[:, None]
    face, _, edges, _ = edges_of(sizes, corners)
    under = np.ones(len(at), bool)
    under[corners[~worn[face]]] = False
    tris = triangles(sizes)
    if plain:
        return draped(at, edges, corners, tris, under, under[:, None].astype(float), 10 * 4 ** level, 2 * 2 ** level)[0]
    return at + 0.003 * smooth(at, corners, tris) * under[:, None]


def convert_part(ob, entry: dict, anchor: np.ndarray, blob: Blob, bpy, table: dict, final: bool) -> tuple[dict, dict]:
    cage = read(ob, bpy)
    matrix = np.array(ob.matrix_world, np.float64)
    sizes, corners = cage["sizes"], cage["corners"]
    kept, corners = np.unique(corners, return_inverse=True)
    corners = corners.reshape(-1)
    levels, fine, quads = finest(ob, bpy)
    turn = np.linalg.det(matrix[:3, :3]) < 0
    order = flip(sizes, corners) if turn else np.arange(len(corners))
    corners = corners[order]
    to, steps = matched(kept, sizes, corners, levels, np.ascontiguousarray(quads[:, [0, 3, 2, 1]]) if turn else quads) if levels else (None, [])
    name, side = part_name(ob.name, entry)
    rest = place(cage["co"][kept], matrix, anchor).astype("<f4")
    sets = np.unique(cage["sets"], return_inverse=True)[1].reshape(-1) if cage["sets"] is not None and len(np.unique(cage["sets"])) > 1 else None
    layer = LAYERS.get(entry["id"], {})
    stem = name[:-2] if side else name
    worn, middle = None, None
    if name == layer.get("part"):
        rest, worn = base_layer(rest, sizes, corners, sets, table, layer)
        if final:
            sets = np.where(worn, sets.max() + 1, sets)
    elif stem in layer.get("volumes", {}) or stem in layer.get("sunk", {}):
        if stem in layer["sunk"]:
            middle = rest.astype(np.float64).mean(axis=0)
            name = f"{layer['sunk'][stem]}_{side}"
        worn = sleeve(rest, sizes, corners, layer["volumes"].get(stem))
        rest = volume(rest.astype(np.float64), sizes, corners, worn, 0, stem in layer["trunk"], middle).astype("<f4")
        sets = None if worn.all() else worn.astype(np.int64)
    row = {"name": name, "side": side, "role": role_of(name, entry), "vertices": len(rest), "faces": len(sizes), "corners": len(corners), "levels": levels}
    row["positions"] = blob.add(rest)
    if not (sizes == 4).all():
        row["sizes"] = blob.add(sizes.astype("u1"))
    row["indices"] = blob.add(corners.astype("<u4"))
    plain = {"name": name, "positions": rest, "sizes": sizes, "corners": corners, "uv": None, "sets": sets, "keys": [], "worn": worn, "shown": (rest, sizes, corners, worn)}
    if worn is not None:
        row["base_layer"] = True if worn.all() else {"face_set": int(sets[worn][0])}
    if cage["uv"] is not None:
        uv, index = np.unique(cage["uv"][order], axis=0, return_inverse=True)
        row["uvs"] = blob.add(uv.astype("<f4"))
        row["uv_indices"] = blob.add(index.reshape(-1).astype("<u4"))
        plain["uv"] = (uv, index.reshape(-1))
    if sets is not None:
        row["face_sets"] = blob.add(sets.astype("<u2"))
    if cage["creases"] is not None:
        ends, value = cage["creases"]
        row["creases"] = blob.add(np.sort(np.searchsorted(kept, ends), axis=1).astype("<u4"))
        row["crease_values"] = blob.add(value.astype("<f4"))
    exact = None
    if levels:
        exact = place(fine[to], matrix, anchor)
        if layer:
            quads = ladder(len(rest), sizes, corners, levels)[0]
            four = np.full(len(quads), 4)
            clad = np.repeat(worn, sizes * 4 ** (levels - 1)) if worn is not None else None
            if worn is not None:
                exact = volume(exact, four, quads.reshape(-1), clad, levels, stem in layer["trunk"], middle)
            plain["shown"] = (exact, four, quads.reshape(-1), clad)
        row["detail"] = quantized(blob, exact, climb(rest, steps))
        row["detail_vertices"] = len(exact)
    keys = ob.data.shape_keys
    if keys:
        blocks = keys.key_blocks
        base = pull(blocks[0].data, "co", 3, np.float32).astype(np.float64)
        row["keys"] = []
        left = {b.name for b in blocks[1:]} ^ set(entry["keys"])
        if left or set(entry.get("key_depicts", {})) - set(entry["keys"].values()):
            raise SystemExit(f"{ob.name}: its shape keys are not the ones basemeshes.json names: {sorted(left)}")
        for source, key in entry["keys"].items():
            delta = turned(pull(blocks[source].data, "co", 3, np.float32).astype(np.float64) - base, matrix)[kept].astype("<f4")
            item = {"name": key, "deltas": blob.add(delta)}
            if key in entry.get("key_depicts", {}):
                item["depicts"] = entry["key_depicts"][key]
            if levels:
                blocks[source].value = 1.0
                shaped = place(finest(ob, bpy)[1][to], matrix, anchor)
                blocks[source].value = 0.0
                if np.abs(shaped - exact).max() < 0.5 * np.abs(delta).max():
                    raise SystemExit(f"{ob.name}: shape key {source} does not move the finest level")
                item["detail"] = quantized(blob, shaped - exact, climb(delta, steps))
            row["keys"].append(item)
            plain["keys"].append((key, delta))
    if layer and row.get("keys"):
        raise SystemExit(f"{ob.name}: a body with a base layer has shape keys, which this converter does not dress")
    for m in ob.modifiers:
        m.show_viewport = False
    return row, plain


def triangles(sizes: np.ndarray) -> np.ndarray:
    start = np.concatenate([[0], np.cumsum(sizes)[:-1]])
    out = []
    for size in np.unique(sizes):
        first = start[sizes == size]
        fan = np.array([(0, k, k + 1) for k in range(1, size - 1)]).reshape(-1)
        out.append((np.flatnonzero(sizes == size), (first[:, None] + fan).reshape(len(first), -1, 3)))
    rows = [(f, t) for which, block in out for f, t in zip(which, block)]
    rows.sort(key=lambda r: r[0])
    return np.concatenate([t for _, t in rows])


def smooth(positions: np.ndarray, corners: np.ndarray, tris: np.ndarray) -> np.ndarray:
    p = positions.astype(np.float64)[corners[tris]]
    n = np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0])
    out = np.zeros((len(positions), 3))
    for k in range(3):
        np.add.at(out, corners[tris[:, k]], n)
    return out / np.maximum(np.linalg.norm(out, axis=1), 1e-30)[:, None]


def glb(entry: dict, parts: list[dict]) -> bytes:
    data = bytearray()
    views, accessors, meshes, nodes = [], [], [], []

    def add(array: np.ndarray, kind: str, component: int, target: int, bounds: bool = False) -> int:
        nonlocal data
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": array.nbytes, "target": target})
        row = {"bufferView": len(views) - 1, "componentType": component, "count": len(array), "type": kind}
        if bounds:
            row |= {"min": array.min(axis=0).tolist(), "max": array.max(axis=0).tolist()}
        accessors.append(row)
        data += array.tobytes()
        data += b"\0" * (-len(data) % 4)
        return len(accessors) - 1

    for part in parts:
        tris = triangles(part["sizes"])
        normal = smooth(part["positions"], part["corners"], tris)
        uv_index = part["uv"][1] if part["uv"] else np.zeros(len(part["corners"]), np.int64)
        pair, index = np.unique(np.stack([part["corners"], uv_index], axis=1), axis=0, return_inverse=True)
        attributes = {"POSITION": add(part["positions"][pair[:, 0]].astype("<f4"), "VEC3", 5126, 34962, True), "NORMAL": add(normal[pair[:, 0]].astype("<f4"), "VEC3", 5126, 34962)}
        if part["uv"]:
            uv = part["uv"][0][pair[:, 1]].astype(np.float64)
            attributes["TEXCOORD_0"] = add(np.stack([uv[:, 0], 1.0 - uv[:, 1]], axis=1).astype("<f4"), "VEC2", 5126, 34962)
        clad = np.repeat(part["worn"], part["sizes"] - 2) if part["worn"] is not None else np.zeros(len(tris), bool)
        runs = [(m, tris[clad == bool(m)]) for m in (0, 1) if (clad == bool(m)).any()]
        primitives = [{"attributes": attributes, "indices": add(index.reshape(-1)[t].reshape(-1).astype("<u4"), "SCALAR", 5125, 34963), "material": m} for m, t in runs]
        mesh = {"name": part["name"], "primitives": primitives}
        if part["keys"]:
            primitives[0]["targets"] =[{"POSITION": add(delta[pair[:, 0]].astype("<f4"), "VEC3", 5126, 34962, True)} for _, delta in part["keys"]]
            mesh["weights"] = [0.0] * len(part["keys"])
            mesh["extras"] = {"targetNames": [name for name, _ in part["keys"]]}
        meshes.append(mesh)
        nodes.append({"name": part["name"], "mesh": len(meshes) - 1})
    root = {"name": entry["id"], "children": list(range(len(nodes)))}
    head = {
        "asset": {"version": "2.0", "generator": "form3d-basemeshes convert.py", "copyright": "CC0 1.0, Blender Studio Human Base Meshes: " + ", ".join(entry["authors"])},
        "scene": 0, "scenes": [{"nodes": [len(nodes)]}], "nodes": nodes + [root], "meshes": meshes,
        "materials": [{"name": n, "pbrMetallicRoughness": {"baseColorFactor": c, "metallicFactor": 0.0, "roughnessFactor": 0.7}} for n, c in (("clay", CLAY), ("base_layer", GREY))[: 2 if entry["id"] in LAYERS else 1]],
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(data)}],
    }
    text = json.dumps(head, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    body = struct.pack("<I4s", len(text), b"JSON") + text + struct.pack("<I4s", len(data), b"BIN\0") + bytes(data)
    return struct.pack("<4sII", b"glTF", 2, 12 + len(body)) + body


def obj(entry: dict, parts: list[dict]) -> bytes:
    lines = [f"# {entry['name']}, Blender Studio Human Base Meshes, CC0 1.0: {', '.join(entry['authors'])}", "# metres, Y up, facing +Z"]
    base_v = base_t = 1
    if entry["id"] in LAYERS:
        lines.append(f"mtllib {entry['id']}.mtl")
    for part in parts:
        lines.append(f"o {part['name']}")
        worn = part["worn"].tolist() if part["worn"] is not None else None
        if entry["id"] in LAYERS:
            lines.append("usemtl base_layer" if worn and all(worn) else "usemtl clay")
        lines += ["v %.6f %.6f %.6f" % tuple(p) for p in part["positions"].tolist()]
        if part["uv"]:
            lines += ["vt %.6f %.6f" % tuple(t) for t in part["uv"][0].tolist()]
        at = part["corners"].tolist()
        uv = part["uv"][1].tolist() if part["uv"] else None
        sets = part["sets"].tolist() if part["sets"] is not None else None
        faces = sorted(range(len(part["sizes"])), key=lambda f: sets[f]) if sets else range(len(part["sizes"]))
        starts = np.concatenate([[0], np.cumsum(part["sizes"])[:-1]]).tolist()
        last = None
        for f in faces:
            if sets and sets[f] != last:
                last = sets[f]
                lines += [f"g {part['name']}_base_layer", "usemtl base_layer"] if worn and worn[f] else [f"g {part['name']}_set_{last}"]
            start = starts[f]
            span = range(start, start + int(part["sizes"][f]))
            lines.append("f " + " ".join(f"{base_v + at[c]}/{base_t + uv[c]}" if uv else str(base_v + at[c]) for c in span))
        base_v += len(part["positions"])
        base_t += len(part["uv"][0]) if part["uv"] else 0
    return ("\n".join(lines) + "\n").encode("utf-8")


def mtl() -> bytes:
    return "".join(f"newmtl {n}\nKd {c[0]} {c[1]} {c[2]}\nd 1\nillum 1\n" for n, c in (("clay", CLAY), ("base_layer", GREY))).encode()


def drawn(parts: list[dict], size: int = 256, over: int = 3) -> bytes:
    """A PNG of the entry from the front, a little to its left."""
    n, turn = size * over, 0.45
    view = np.array([[np.cos(turn), 0, -np.sin(turn)], [0, 1, 0], [np.sin(turn), 0, np.cos(turn)]])
    light = np.array([0.35, 0.5, 0.8]) / np.linalg.norm([0.35, 0.5, 0.8])
    shapes = [(p["shown"][0].astype(np.float64) @ view.T, p) for p in parts]
    lo, hi = np.min([v.min(axis=0) for v, _ in shapes], axis=0), np.max([v.max(axis=0) for v, _ in shapes], axis=0)
    scale, centre = n * 0.94 / (hi - lo)[:2].max(), (lo + hi) / 2
    depth, image = np.full((n, n), -np.inf), np.full((n, n, 3), 0.05)
    for v, part in shapes:
        _, sizes, corners, worn = part["shown"]
        tris = triangles(sizes)
        normal = smooth(v, corners, tris)
        colour = np.tile([0.85, 0.85, 0.85] if part["name"].startswith("eye_") and len(part["name"]) == 5 else CLAY[:3], (len(tris), 1))
        if worn is not None:
            colour[np.repeat(worn, sizes - 2)] = GREY[:3]
        at = np.stack([(v[:, 0] - centre[0]) * scale + n / 2, n / 2 - (v[:, 1] - centre[1]) * scale], axis=1)
        for t, c in zip(corners[tris], colour):
            a, b, e = at[t]
            area = (b[1] - e[1]) * (a[0] - e[0]) + (e[0] - b[0]) * (a[1] - e[1])
            if area >= -1e-12:
                continue
            x0, y0 = np.maximum(np.floor(at[t].min(axis=0)).astype(int), 0)
            x1, y1 = np.minimum(np.ceil(at[t].max(axis=0)).astype(int) + 1, n)
            gx, gy = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
            u = ((b[1] - e[1]) * (gx - e[0]) + (e[0] - b[0]) * (gy - e[1])) / area
            w = ((e[1] - a[1]) * (gx - e[0]) + (a[0] - e[0]) * (gy - e[1])) / area
            mix = np.stack([u, w, 1 - u - w], axis=2)
            z = mix @ v[t, 2]
            hit = (mix >= -1e-9).all(axis=2) & (z > depth[y0:y1, x0:x1])
            shade = mix[hit] @ normal[t]
            shade /= np.maximum(np.linalg.norm(shade, axis=1), 1e-9)[:, None]
            depth[y0:y1, x0:x1][hit] = z[hit]
            image[y0:y1, x0:x1][hit] = c * (0.2 + 0.8 * np.clip(shade @ light, 0, 1))[:, None]
    small = image.reshape(size, over, size, over, 3).mean(axis=(1, 3))
    rows = np.rint(np.clip(small, 0, 1) ** (1 / 2.2) * 255).astype("u1")
    raw = b"".join(b"\0" + r.tobytes() for r in rows)
    chunks = ((b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)), (b"IDAT", zlib.compress(raw, 9)), (b"IEND", b""))
    return b"\x89PNG\r\n\x1a\n" + b"".join(struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d)) for k, d in chunks)


def skin(data: bytes, vertices: int, blob: Blob) -> dict:
    size = struct.unpack("<I", data[:4])[0]
    names, rest = json.loads(data[4:4 + size]), np.frombuffer(data, "u1", offset=4 + size)
    counts, held = rest[:vertices], int(rest[:vertices].sum())
    if len(rest) != vertices + 3 * held:
        raise SystemExit("the weights are not for this cage: run bake/ on this data again")
    influences, values = rest[vertices:vertices + held], rest[vertices + held:]
    return {"joints": names, "counts": blob.add(counts), "influences": blob.add(influences), "values": blob.add(values, held)}


def convert_entry(entry: dict, joints: dict, weights: Path | None, bpy) -> tuple[bytes, dict, list[dict]]:
    if "collection" in entry:
        objects = [o for o in bpy.data.collections[entry["collection"]].all_objects if o.type == "MESH"]
    else:
        objects = [bpy.data.objects[entry["object"]]]
    entry = entry | {"objects_seen": objects}
    objects.sort(key=lambda o: (o.parent in objects, o.name))
    roots = [o for o in objects if o.parent not in objects]
    root = roots[0] if len(roots) == 1 else next(o for o in roots if o.name == entry["root"])
    anchor = np.array(root.matrix_world.translation, np.float64)
    if entry["category"] in ("body", "skeleton"):
        anchor[1:] = 0.0
    blob = Blob()
    rows, plain = [], []
    for ob in objects:
        row, part = convert_part(ob, entry, anchor, blob, bpy, joints.get(entry.get("joints")), weights is not None)
        rows.append(row)
        plain.append(part)
    names = [r["name"] for r in rows]
    if len(set(names)) != len(names):
        raise SystemExit(f"{entry['id']}: two parts share a name: {sorted(n for n in names if names.count(n) > 1)}")
    points = np.concatenate([p["positions"] for p in plain])
    lo, hi = points.min(axis=0).tolist(), points.max(axis=0).tolist()
    head = {k: entry[k] for k in ("id", "name", "category", "style", "sex", "description", "authors")}
    if entry["category"] in ("body", "head"):
        head["depicts"] = entry.get("depicts", "adult")
    if entry["id"] in LAYERS:
        clad = {r["name"]: r["base_layer"]["face_set"] if r["base_layer"] is not True else None for r in rows if "base_layer" in r}
        if len(clad) != LAYERS[entry["id"]]["parts"]:
            raise SystemExit(f"{entry['id']}: its base layer is on {sorted(clad)}")
        head |= {"base_layer": True, "base_layer_parts": clad, "base_layer_color": GREY}
    meta = head | {"height": hi[1] - lo[1], "min": lo, "max": hi, "parts": rows}
    if entry.get("joints"):
        meta |= {"joints": joints[entry["joints"]]}
        if weights is not None:
            meta |= {"weights": skin((weights / f"{entry['id']}.f3w").read_bytes(), rows[0]["vertices"], blob)}
    text = json.dumps(meta, separators=(",", ":"), ensure_ascii=True).encode()
    text += b" " * (-(16 + len(text)) % 4)
    data = MAGIC + struct.pack("<II", FORMAT, len(text)) + text + bytes(blob.data)
    summary = head | {
        "file": f"meshes/{entry['id']}.f3base", "glb": f"export/{entry['id']}.glb", "obj": f"export/{entry['id']}.obj", "thumbnail": f"thumbnails/{entry['id']}.png",
        "height": meta["height"], "min": lo, "max": hi, "parts": len(rows), "levels": max(r["levels"] for r in rows),
        "vertices": sum(r["vertices"] for r in rows), "faces": sum(r["faces"] for r in rows),
        "detail_vertices": sum(r.get("detail_vertices", r["vertices"]) for r in rows),
        "detail_faces": sum(r["corners"] * 4 ** (r["levels"] - 1) if r["levels"] else r["faces"] for r in rows),
        "keys": [k["name"] for r in rows for k in r.get("keys", [])], "key_depicts": entry.get("key_depicts", {}), "joints": len(meta["joints"]["joints"]) if "joints" in meta else 0,
    }
    return data, summary, plain


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--weights", type=Path, help="the folder bake/ wrote from a first run without this")
    args = parser.parse_args()
    import bpy

    spec = json.loads((HERE / "basemeshes.json").read_text(encoding="utf-8"))
    joints = json.loads((HERE / "joints.json").read_text(encoding="utf-8"))["topologies"]
    archive = args.bundle.read_bytes()
    if sha(archive) != spec["bundle"]["sha256"]:
        raise SystemExit(f"{args.bundle}: its SHA-256 is not the one basemeshes.json pins")
    files: dict[str, bytes] = {}
    index = []
    with tempfile.TemporaryDirectory() as folder, zipfile.ZipFile(args.bundle) as bundle:
        blend = Path(folder) / "bundle.blend"
        blend.write_bytes(bundle.read(spec["bundle"]["blend"]))
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        for m in (m for o in bpy.data.objects for m in o.modifiers):
            m.show_viewport = False
        for entry in spec["entries"]:
            source = bpy.data.collections[entry["collection"]] if "collection" in entry else bpy.data.objects[entry["object"]]
            if source.asset_data.license != "CC0" or source.asset_data.author != ", ".join(entry["authors"]):
                raise SystemExit(f"{entry['id']}: its licence or authors are not the ones basemeshes.json names")
            data, row, plain = convert_entry(entry, joints, args.weights, bpy)
            files[row["file"]] = data
            files[row["glb"]] = glb(entry, plain)
            files[row["obj"]] = obj(entry, plain)
            if entry["id"] in LAYERS:
                files[f"export/{entry['id']}.mtl"] = mtl()
                files[row["thumbnail"]] = drawn(plain)
            else:
                files[row["thumbnail"]] = bundle.read(spec["bundle"]["thumbnails"] + entry["thumbnail"])
            index.append(row)
            print(f"  {entry['id']}: {row['parts']} parts, {row['faces']} faces, {row['detail_faces']} at level {row['levels']}, {row['height']:.4f} m, {len(data)} bytes", flush=True)
    text = {"format": FORMAT, "version": spec["version"], "default": spec["default"], "entries": index}
    files["index.json"] = (json.dumps(text, indent=1, ensure_ascii=True) + "\n").encode()
    for name, data in files.items():
        path = args.out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    sums = "".join(f"{sha(data)}  {name}\n" for name, data in sorted(files.items())).encode()
    (args.out / "SHA256SUMS").write_bytes(sums)
    print(f"  {len(files)} files, {sum(map(len, files.values()))} bytes; SHA256SUMS {sha(sums)}")


if __name__ == "__main__":
    main()
