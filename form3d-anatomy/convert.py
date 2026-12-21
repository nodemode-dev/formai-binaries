#!/usr/bin/env python3
"""Convert the BodyParts3D skull bones into the F3ANAT file form3d's frg-tissue reads.

F3ANAT, little-endian:

    magic      6 bytes  b"F3ANAT"
    format     u16      FORMAT
    length     u32      bytes of the JSON header that follows
    header     JSON     UTF-8, padded with spaces to a multiple of 4 bytes (length counts the padding)
    positions  f32      3 per vertex, millimetres, in the frame the header names
    triangles  u32      3 per triangle, indices into positions

The header holds: format, name, units ("mm"), frame, vertices, triangles, cell_mm,
bones (name, fma, file, first_vertex, vertices, first_triangle, triangles: each
bone's vertices and triangles are one contiguous run), landmarks (from
landmarks.json: name, marker, point, depth_mm), cables (from cables.json: name,
group, contraction, stiffness, points as [x, y, z, f]) and source (the upstream
file, its SHA-256, licence and credit).

The frame is x to the subject's left, y up, z to the front: BodyParts3D's (x, y, z)
becomes (x, z, -y). Each bone is simplified on its own by vertex clustering on a
grid of cell_mm: the vertices in one cell become their mean, triangles that
collapse are dropped and a triangle met twice is kept once. Bones are written in
the order anatomy.json lists them and vertices in the order their cells are
first met, so the same input always gives the same bytes. Standard library only.
"""

from __future__ import annotations

import json
import math
import re
import struct
import zipfile
from pathlib import Path

FORMAT = 1
MAGIC = b"F3ANAT"
FRAME = "millimetres, x to the subject's left, y up, z to the front (BodyParts3D x, z, -y)"


def read_obj(text: str) -> tuple[list[tuple[float, float, float]], list[tuple[int, int, int]], str]:
    positions = []
    faces = []
    fma = ""
    for line in text.splitlines():
        if line.startswith("v "):
            x, y, z = (float(v) for v in line.split()[1:4])
            positions.append((x, z, -y))
        elif line.startswith("f "):
            ids = [int(part.split("/")[0]) - 1 for part in line.split()[1:]]
            for k in range(1, len(ids) - 1):
                faces.append((ids[0], ids[k], ids[k + 1]))
        elif line.startswith("# Concept ID"):
            match = re.search(r"FMA\d+", line)
            fma = match.group(0) if match else ""
    return positions, faces, fma


def cluster(positions: list[tuple[float, float, float]], faces: list[tuple[int, int, int]], cell: float) -> tuple[list[tuple[float, float, float]], list[tuple[int, int, int]]]:
    slot: dict[tuple[int, int, int], int] = {}
    sums: list[list[float]] = []
    remap = []
    for p in positions:
        key = (math.floor(p[0] / cell), math.floor(p[1] / cell), math.floor(p[2] / cell))
        k = slot.get(key)
        if k is None:
            k = slot[key] = len(sums)
            sums.append([0.0, 0.0, 0.0, 0.0])
        s = sums[k]
        s[0] += p[0]
        s[1] += p[1]
        s[2] += p[2]
        s[3] += 1.0
        remap.append(k)
    used: dict[int, int] = {}
    out_faces = []
    seen = set()
    for a, b, c in faces:
        t = (remap[a], remap[b], remap[c])
        if t[0] == t[1] or t[1] == t[2] or t[0] == t[2]:
            continue
        key = tuple(sorted(t))
        if key in seen:
            continue
        seen.add(key)
        out_faces.append(t)
        for v in t:
            if v not in used:
                used[v] = len(used)
    out_positions = [None] * len(used)
    for old, new in used.items():
        s = sums[old]
        out_positions[new] = (s[0] / s[3], s[1] / s[3], s[2] / s[3])
    return out_positions, [(used[a], used[b], used[c]) for a, b, c in out_faces]


def convert(archive: Path, spec: dict, landmarks: dict, cables: dict) -> bytes:
    source = spec["bodyparts3d"]
    cell = float(spec["cell_mm"])
    bones = []
    positions: list[tuple[float, float, float]] = []
    triangles: list[tuple[int, int, int]] = []
    with zipfile.ZipFile(archive) as bundle:
        for fj, name in source["bones"].items():
            text = bundle.read(f"{source['folder']}/{fj}.obj").decode("utf-8")
            raw, faces, fma = read_obj(text)
            pts, tris = cluster(raw, faces, cell)
            base = len(positions)
            bones.append({"name": name, "fma": fma, "file": f"{fj}.obj", "first_vertex": base, "vertices": len(pts), "first_triangle": len(triangles), "triangles": len(tris)})
            positions.extend(pts)
            triangles.extend((a + base, b + base, c + base) for a, b, c in tris)
    header = {
        "format": FORMAT,
        "name": "skull",
        "units": "mm",
        "frame": FRAME,
        "vertices": len(positions),
        "triangles": len(triangles),
        "cell_mm": cell,
        "bones": bones,
        "landmarks": landmarks["landmarks"],
        "cables": cables["cables"],
        "source": {"name": source["name"], "publisher": source["publisher"], "file": source["file"], "sha256": source["sha256"], "licence": source["licence"], "credit": source["credit"]},
    }
    text = json.dumps(header, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    text += b" " * (-len(text) % 4)
    out = bytearray(MAGIC)
    out += struct.pack("<HI", FORMAT, len(text))
    out += text
    out += struct.pack(f"<{3 * len(positions)}f", *(c for p in positions for c in p))
    out += struct.pack(f"<{3 * len(triangles)}I", *(i for t in triangles for i in t))
    return bytes(out)


def summary(data: bytes) -> dict:
    length = struct.unpack_from("<I", data, 8)[0]
    header = json.loads(data[12:12 + length])
    return {"format": header["format"], "vertices": header["vertices"], "triangles": header["triangles"], "bones": len(header["bones"]), "landmarks": len(header["landmarks"]), "cables": len(header["cables"])}
