"""Gives Ellie's body mesh a closed, plain bodysuit as a surface of its own: neck to upper thigh, short sleeves.

The source body is arms and legs only; there is nothing under the clothes. The suit's shape comes from the clothes,
not from a body: a torso whose radius at each height and angle is the clear space inside the jacket and shorts,
made the same on both sides and heavily smoothed, joined to straight tubes round the arms and legs. It is meshed
as one closed surface whose ends close inside the sleeves' and legs' hems, where the skin comes out. Lengths are
metres in the T-pose. HASHOUT_LOG.md has the choices.
"""

from __future__ import annotations

import copy
import json
import struct
from pathlib import Path

import bpy  # noqa: F401  (makes mathutils importable)
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

from glb import COMPONENT, G

LEG_HEM, SLEEVE_HEM, NECK = 0.548, 0.183, 0.932
CLEAR = 0.007
TUCK = 0.012
CELL = 0.004
ANGLES = 72
COLOUR = [0.33, 0.33, 0.34, 1]
SEE_THROUGH = {"ellie.highlights.001", "ellie.watch_glass.001"}
CUT_OUT = {"ellie.pins_blue.001"}


def tree(points, triangles) -> BVHTree:
    return BVHTree.FromPolygons(points.tolist(), triangles.tolist())


def merged(parts):
    points, triangles, at = [], [], 0
    for p, t in parts:
        points.append(p)
        triangles.append(t + at)
        at += len(p)
    return np.concatenate(points), np.concatenate(triangles)


def edges(t):
    return np.concatenate([t[:, [0, 1]], t[:, [1, 2]], t[:, [2, 0]]])


def smooth(a, sigma, axis, wrap):
    r = int(3 * sigma) + 1
    k = np.exp(-0.5 * (np.arange(-r, r + 1) / sigma) ** 2)
    k /= k.sum()
    padded = np.pad(a, [(r, r) if i == axis else (0, 0) for i in range(a.ndim)], mode="wrap" if wrap else "edge")
    return np.apply_along_axis(lambda v: np.convolve(v, k, "valid"), axis, padded)


def torso(clothes: BVHTree):
    heights = np.arange(0.59, 0.955, 0.005)
    r = np.zeros((len(heights), ANGLES))
    for i, y in enumerate(heights):
        for j in range(ANGLES):
            a = j * 2 * np.pi / ANGLES
            hit = clothes.ray_cast(Vector((0, y, 0)), Vector((np.cos(a), 0, np.sin(a))))
            r[i, j] = min(hit[3] if hit[0] is not None else 0.06, 0.073 if y < 0.70 else 0.064)
    low = heights < 0.657
    r[low] = r[np.argmin(abs(heights - 0.66))] * np.interp(heights[low], [0.60, 0.655], [0.80, 1])[:, None]
    even = np.minimum(r, r[:, (ANGLES // 2 - np.arange(ANGLES)) % ANGLES])
    least = np.min([np.roll(even, s, 1) for s in range(-2, 3)], 0)
    padded = np.pad(least, ((2, 2), (0, 0)), mode="edge")
    least = np.min([padded[i:i + len(heights)] for i in range(5)], 0)
    return heights, smooth(smooth(least, 3.5, 1, True), 4, 0, False) - CLEAR


def joined(a, b, k):
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b * (1 - h) + a * h - k * h * (1 - h)


def both(a, b, k):
    return -joined(-a, -b, k)


def field(points, heights, r):
    x, y, z = points.T
    a = (np.arctan2(z, x) % (2 * np.pi)) / (2 * np.pi) * ANGLES
    i = np.clip((y - heights[0]) / (heights[1] - heights[0]), 0, len(heights) - 1.001)
    i0, a0, fa = i.astype(int), a.astype(int) % ANGLES, a - a.astype(int)
    fi = i - i0
    row = lambda k: r[k, a0] * (1 - fa) + r[k, (a0 + 1) % ANGLES] * fa  # noqa: E731
    radius = row(i0) * (1 - fi) + row(i0 + 1) * fi
    neck = np.clip((y - 0.885) / 0.03, 0, 1)
    neck = neck * neck * (3 - 2 * neck)
    radius = radius * (1 - neck) + np.minimum(0.0315, radius) * neck
    body = np.maximum(np.hypot(x, z) - radius, np.maximum(y - NECK, 0.603 - y))
    out = abs(x)
    arm = both(np.hypot(y - 0.9185, z + 0.001) - np.interp(out, [0.05, 0.11, 0.16], [0.0245, 0.0225, 0.0222]), np.maximum(out - SLEEVE_HEM, 0.012 - out), 0.007)
    leg = both(np.hypot(out - np.interp(y, [0.545, 0.62], [0.0402, 0.037]), z + 0.0005) - np.interp(y, [0.545, 0.60, 0.645], [0.0327, 0.034, 0.027]), np.maximum(LEG_HEM - y, y - 0.64), 0.007)
    return np.maximum(joined(joined(body, arm, 0.018), leg, 0.012), y - (0.933 + 0.012 * np.clip((out - 0.028) / 0.04, 0, 1)))


def surface(heights, r):
    """The field's zero surface by naive surface nets: one point per crossed cell, one quad per crossed edge."""
    low = np.array([-0.2, 0.535, -0.075])
    n = (np.array([0.4, 0.43, 0.15]) / CELL).astype(int) + 1
    grid = np.stack(np.meshgrid(*[low[i] + CELL * np.arange(n[i]) for i in range(3)], indexing="ij"), -1)
    f = field(grid.reshape(-1, 3), heights, r).reshape(n)
    inside = f < 0
    corners = [(i, j, k) for i in (0, 1) for j in (0, 1) for k in (0, 1)]
    stack = np.stack([inside[i:n[0] - 1 + i, j:n[1] - 1 + j, k:n[2] - 1 + k] for i, j, k in corners])
    crossed = stack.any(0) & ~stack.all(0)
    cells = np.argwhere(crossed)
    ident = -np.ones(n - 1, int)
    ident[crossed] = np.arange(len(cells))
    total, count = np.zeros((len(cells), 3)), np.zeros(len(cells))
    for a in range(8):
        for b in range(a + 1, 8):
            if sum(p != q for p, q in zip(corners[a], corners[b])) != 1:
                continue
            pa, pb = cells + corners[a], cells + corners[b]
            fa, fb = f[tuple(pa.T)], f[tuple(pb.T)]
            m = (fa < 0) != (fb < 0)
            total[m] += pa[m] + (pb[m] - pa[m]) * (fa[m] / (fa[m] - fb[m]))[:, None]
            count[m] += 1
    points = low + CELL * total / count[:, None]
    quads, unit = [], np.eye(3, dtype=int)
    for axis in range(3):
        u, v = (axis + 1) % 3, (axis + 2) % 3
        e = np.argwhere(inside != np.roll(inside, -1, axis))
        e = e[(e[:, axis] < n[axis] - 1) & (e[:, u] > 0) & (e[:, v] > 0) & (e[:, u] < n[u] - 1) & (e[:, v] < n[v] - 1)]
        q = np.stack([ident[tuple((e - o).T)] for o in (unit[u] * 0, unit[u], unit[u] + unit[v], unit[v])], 1)
        flip = ~inside[tuple(e.T)]
        q[flip] = q[flip][:, ::-1]
        quads.append(q)
    q = np.concatenate(quads)
    t = np.concatenate([q[:, [0, 1, 2]], q[:, [0, 2, 3]]])
    e = edges(t)
    for _ in range(4):
        s, c = np.zeros_like(points), np.zeros(len(points))
        np.add.at(s, e[:, 0], points[e[:, 1]])
        np.add.at(c, e[:, 0], 1)
        points = points + 0.5 * (s / c[:, None] - points)
    if np.einsum("ij,ij->i", np.cross(points[t[:, 0]], points[t[:, 1]]), points[t[:, 2]]).sum() < 0:
        t = t[:, ::-1]
    _, uses = np.unique(np.sort(edges(t), 1), axis=0, return_counts=True)
    if (uses != 2).any():
        raise SystemExit("the bodysuit is not closed")
    face = np.cross(points[t[:, 1]] - points[t[:, 0]], points[t[:, 2]] - points[t[:, 0]])
    normal = np.zeros_like(points)
    for i in range(3):
        np.add.at(normal, t[:, i], face)
    return points, t, normal / np.linalg.norm(normal, axis=1, keepdims=True)


def nearest(points, triangles, values, at):
    """`values` (per point) read at the nearest place on a mesh to each of `at`."""
    bvh = tree(points, triangles)
    out = np.zeros((len(at), values.shape[1]))
    for i, p in enumerate(at):
        where, _, f, _ = bvh.find_nearest(Vector(p))
        a, b, c = points[triangles[f]]
        uv = np.linalg.lstsq(np.stack([b - a, c - a], 1), np.array(where) - a, rcond=None)[0]
        u = np.clip([1 - uv.sum(), *uv], 0, 1)
        out[i] = (u / u.sum()) @ values[triangles[f]]
    return out


def influences(g: G, name: str):
    rows = []
    mesh = next(m for m in g.j["meshes"] if m["name"] == name)
    for p in mesh["primitives"]:
        joints, weights = g.acc(p["attributes"]["JOINTS_0"]), g.acc(p["attributes"]["WEIGHTS_0"])
        d = np.zeros((len(joints), len(g.j["skins"][0]["joints"])))
        for k in range(4):
            np.add.at(d, (np.arange(len(joints)), joints[:, k]), weights[:, k])
        rows.append(d / d.sum(1, keepdims=True))
    return np.concatenate(rows)


def eased(v):
    v = np.clip(v, 0, 1)
    return v * v * (3 - 2 * v)


def suit(g: G):
    """The suit's points, triangles, normals, four joints and weights a point, and its share of the body's morphs."""
    parts: dict = {}
    for name, _, p, t in g.meshes(*g.state([], 0)):
        parts.setdefault(name, []).append((p, t))
    jacket, shorts, head, skin = (merged(parts[n]) for n in ("Ellie_jacket", "Ellie_trousers", "Ellie_head", "Ellie_body"))
    heights, r = torso(tree(*merged([jacket, shorts])))
    points, t, normal = surface(heights, r)
    x, y, z = points.T
    upper = eased((y - 0.70) / 0.035 + 0.5)[:, None]
    w = nearest(*jacket, influences(g, "Ellie_jacket"), points) * upper + nearest(*shorts, influences(g, "Ellie_trousers"), points) * (1 - upper)
    e = edges(t)
    for _ in range(12):
        s, c = np.zeros_like(w), np.zeros(len(w))
        np.add.at(s, e[:, 0], w[e[:, 1]])
        np.add.at(c, e[:, 0], 1)
        w = 0.5 * w + 0.5 * s / c[:, None]
    hem = np.where(y > 0.85, (abs(x) - (SLEEVE_HEM - 0.03)) / 0.024, np.where(y < 0.61, (LEG_HEM + 0.045 - y) / 0.035, 0))
    hem = eased(hem)[:, None]
    w = w * (1 - hem) + nearest(*skin, influences(g, "Ellie_body"), points) * hem
    neck = (np.clip((y - 0.905) / 0.02, 0, 1) * np.clip((0.045 - np.hypot(x, z)) / 0.012, 0, 1))[:, None]
    w = w * (1 - neck) + nearest(*head, influences(g, "Ellie_head"), points) * neck
    joints = np.argsort(-w, 1, kind="stable")[:, :4]
    weights = np.take_along_axis(w, joints, 1)
    body = next(m for m in g.j["meshes"] if m["name"] == "Ellie_body")["primitives"][0]
    morphs = [nearest(*skin, g.acc(m["POSITION"]).astype(float), points) * hem for m in body["targets"]]
    return points, t, normal, joints, weights / weights.sum(1, keepdims=True), morphs, skin


CATEGORIES = {"idle": "idle", "full": "full", "hand": "hands", "hands": "hands", "eyemask": "eyes", "eymask": "eyes", "face": "face", "mouth": "mouth", "ponytail": "hair"}


def category(clip: str) -> str:
    return CATEGORIES[clip.lower().removeprefix("ellie ").split()[0]]


def complete(g: G, j: dict, add) -> int:
    """Holds at rest, in every clip, what the clips it can follow move and it does not.

    The conversion left out each channel that stays at the default pose, so a clip played after another kept that
    one's turns: Waving after Scared kept the bent chest. The idle and the full poses now key all that any clip
    moves, and a hand, face, eye or mouth pose all that its own category moves, so it still layers over a full pose.
    """
    moved: dict[str, dict] = {}
    for clip in g.j["animations"]:
        for c in clip["channels"]:
            key = (c["target"]["node"], c["target"]["path"])
            for group in (category(clip["name"]), "all"):
                moved.setdefault(group, {})[key] = None
    held, added = {}, 0
    for clip in j["animations"]:
        kind = category(clip["name"])
        have = {(c["target"]["node"], c["target"]["path"]) for c in clip["channels"]}
        end = max(float(g.acc(s["input"])[-1, 0]) for s in clip["samplers"])
        times = None
        for node, path in moved["all" if kind in ("idle", "full") else kind]:
            if (node, path) in have:
                continue
            if times is None:
                times = add(np.array([[0.0], [end]]), "SCALAR", 5126, None, True)
            if (node, path) not in held:
                n = g.nodes[node]
                if path == "weights":
                    mesh = g.j["meshes"][n["mesh"]]
                    rest = n.get("weights") or mesh.get("weights") or [0.0] * len(mesh["primitives"][0]["targets"])
                    held[node, path] = add(np.array([*rest, *rest])[:, None], "SCALAR", 5126, None)
                else:
                    rest = n.get(path, {"translation": [0, 0, 0], "rotation": [0, 0, 0, 1], "scale": [1, 1, 1]}[path])
                    held[node, path] = add(np.array([rest, rest], float), "VEC4" if path == "rotation" else "VEC3", 5126, None)
            clip["samplers"].append({"input": times, "interpolation": "LINEAR", "output": held[node, path]})
            clip["channels"].append({"sampler": len(clip["samplers"]) - 1, "target": {"node": node, "path": path}})
            added += 1
    return added


def write(source: Path, out: Path) -> None:
    g = G(source)
    points, t, normal, joints, weights, morphs, (skin, faces) = suit(g)
    j, blob = copy.deepcopy(g.j), bytearray(g.b)

    def add(a, kind, component, target, bounds=False) -> int:
        blob.extend(b"\0" * (-len(blob) % 4))
        raw = a.astype(COMPONENT[component]).tobytes()
        j["bufferViews"].append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(raw)} | ({"target": target} if target else {}))
        blob.extend(raw)
        row = {"bufferView": len(j["bufferViews"]) - 1, "componentType": component, "count": len(a), "type": kind}
        if bounds:
            row |= {"min": a.astype("f4").min(0).tolist(), "max": a.astype("f4").max(0).tolist()}
        j["accessors"].append(row)
        return len(j["accessors"]) - 1

    body = next(m for m in j["meshes"] if m["name"] == "Ellie_body")
    first = body["primitives"][0]
    middle = skin[faces].mean(1)
    under = ((middle[:, 1] > 0.85) & (abs(middle[:, 0]) < SLEEVE_HEM - TUCK)) | ((middle[:, 1] < 0.7) & (middle[:, 1] > LEG_HEM + TUCK))
    first["indices"] = add(faces[~under].reshape(-1), "SCALAR", j["accessors"][first["indices"]]["componentType"], 34963)
    j["materials"].append({"name": "ellie.bodysuit", "doubleSided": True, "pbrMetallicRoughness": {"baseColorFactor": COLOUR, "metallicFactor": 0, "roughnessFactor": 0.85}})
    still = add(np.zeros_like(points), "VEC3", 5126, 34962)
    body["primitives"].append({
        "attributes": {
            "POSITION": add(points, "VEC3", 5126, 34962, True),
            "NORMAL": add(normal, "VEC3", 5126, 34962),
            "TEXCOORD_0": add(np.stack([np.arctan2(points[:, 2], points[:, 0]) / (2 * np.pi) + 0.5, 1 - points[:, 1]], 1), "VEC2", 5126, 34962),
            "JOINTS_0": add(joints, "VEC4", 5123, 34962),
            "WEIGHTS_0": add(weights, "VEC4", 5126, 34962),
        },
        "indices": add(t.reshape(-1), "SCALAR", 5123, 34963),
        "material": len(j["materials"]) - 1,
        "targets": [{"POSITION": add(m, "VEC3", 5126, 34962, True)} | ({"NORMAL": still} if "NORMAL" in first["targets"][k] else {}) for k, m in enumerate(morphs)],
    })
    body.setdefault("extras", {})["primitiveNames"] = ["Ellie_body", "Ellie_bodysuit"]
    for m in j["materials"]:
        if m.get("alphaMode") == "BLEND" and m["name"] not in SEE_THROUGH:
            del m["alphaMode"]
            if m["name"] in CUT_OUT:
                m["alphaMode"] = "MASK"
    held = complete(g, j, add)
    blob.extend(b"\0" * (-len(blob) % 4))
    j["buffers"][0]["byteLength"] = len(blob)
    text = json.dumps(j, separators=(",", ":"), ensure_ascii=False).encode()
    text += b" " * (-len(text) % 4)
    head = struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(blob)) + struct.pack("<I4s", len(text), b"JSON")
    out.write_bytes(head + text + struct.pack("<I4s", len(blob), b"BIN\0") + blob)
    print(f"{out.name}: bodysuit of {len(points)} points and {len(t)} triangles, {int(under.sum())} skin triangles under it cut, {held} channels held at rest")
