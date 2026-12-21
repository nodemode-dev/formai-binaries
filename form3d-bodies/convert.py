#!/usr/bin/env python3
"""Convert the upstream body files into F3BODY files that form3d's frg-body reads.

    python3 form3d-bodies/convert.py mhr --common mhr-assets-v1-common.zip \
        --lod-zip mhr-assets-v1-lod1.zip --lod 1 --expressions face_expression.py --out mhr-lod1.f3body
    python3 form3d-bodies/convert.py mpfb2 --root <folder holding src/mpfb/data> --out mpfb2.f3body

Standard library only (Python 3.11 or later). NumPy files are read by this
module's own .npy reader, which accepts plain numeric, boolean and fixed-width
string arrays only and refuses object arrays, so nothing is ever unpickled
(the same guarantee as numpy's allow_pickle=False). The upstream files are read
as data; no upstream code is imported or run. The output is the same bytes for
the same inputs on every machine: fixed iteration order, IEEE single precision
rounding through struct, and Python's own round().

F3BODY, format 1, little-endian:

    b"F3BODY", u16 format, u32 section count,
    then per section: 4-byte tag, u32 offset, u32 length,
    then the sections, each starting on a 4-byte boundary.

    META  UTF-8 JSON: name, kind (mhr or mpfb), units, counts, joints, roles,
          components, controls, parameters, the macro axes, the source
    BASE  f32[V*3]   rest positions of every vertex (the mesh vertices first,
                     then helper vertices that only place joints)
    TRIS  u32[T*3]   triangles over the mesh vertices
    QUAD  u32[Q*4]   quads over the mesh vertices
    UVXY  f32[U*2]   texture coordinates
    UVTR  u32[T*3]   texture coordinate of each triangle corner
    UVQD  u32[Q*4]   texture coordinate of each quad corner
    SKIN  u16[M*K] joints, then u16[M*K] weights (w * 65535), K influences per mesh vertex
    JPOS  f32[J*3]   rest world position of each joint
    JROT  f32[J*4]   rest world rotation of each joint (x, y, z, w)
    JPAR  i32[J]     parent of each joint, -1 for a root
    JREG  u32[J+1] row starts, u32[n] vertices, f32[n] weights:
                     joint position = rest position + sum w * (shaped - base) of those vertices
    SHAP  per component: u32 k, f32 scale, the k vertex indices (u16 or u32 by
          META index_bytes, padded to 4; left out when k equals V), then
          i16[k*3] deltas (delta = q * scale), padded to 4
    PXFM  u32 rows, u32 cols, u32[rows+1] row starts, u32[n] columns, f32[n] values
    CRW1  the same layout: the first pose corrective layer, hidden units by features
    CRW2  per hidden unit, the SHAP block layout: that unit's vertex deltas
    CRWN  u32[n]     crown vertices for the height pin
"""

from __future__ import annotations

import argparse
import array
import ast
import gzip
import io
import json
import math
import shutil
import struct
import sys
import tempfile
import zipfile
from pathlib import Path

MAGIC = b"F3BODY"
FORMAT = 1
NPY_TYPES = {"<f4": ("f", 4), "<i4": ("i", 4), "<i8": ("q", 8), "|b1": ("B", 1), "<u2": ("H", 2), "<i2": ("h", 2)}
CROWN = 0.92
NEAREST = 24
MHR_UNITS = 0.01
MPFB_UNITS = 0.1
MPFB_DATA = "src/mpfb/data"
MPFB_RACES = ("african", "asian", "caucasian")
MPFB_GENDERS = ("female", "male")
MPFB_AGES = ("child", "young", "old")
MPFB_MUSCLE = ("minmuscle", "averagemuscle", "maxmuscle")
MPFB_WEIGHT = ("minweight", "averageweight", "maxweight")
MPFB_HEIGHT = ("minheight", "maxheight")
MPFB_PROPORTIONS = ("uncommonproportions", "idealproportions")
MPFB_CUP = ("mincup", "averagecup", "maxcup")
MPFB_FIRMNESS = ("minfirmness", "averagefirmness", "maxfirmness")
MPFB_NEW_AXES = ("height", "proportions", "cupsize", "firmness")
MPFB_ENDS = {"trans": ("down", "up"), "volume-vert": ("down", "up")}
MPFB_CONTROLS_03 = (
    ("torso_depth", "Torso", "torso/torso-scale-depth"),
    ("torso_width", "Torso", "torso/torso-scale-horiz"),
    ("torso_length", "Torso", "torso/measure-napetowaist-dist"),
    ("pectorals", "Torso", "torso/torso-muscle-pectoral"),
    ("hip_width", "Torso", "hip/hip-scale-horiz"),
    ("breast_spacing", "Torso", "breast/breast-dist"),
    ("breast_point", "Torso", "breast/breast-point"),
    ("breast_height", "Torso", "breast/breast-trans"),
    ("breast_fullness", "Torso", "breast/breast-volume-vert"),
    ("forearm_girth_l", "Arms", "arms/l-lowerarm-fat"),
    ("forearm_girth_r", "Arms", "arms/r-lowerarm-fat"),
    ("wrist_girth", "Arms", "hands/measure-wrist-circ"),
    ("hand_scale_l", "Arms", "hands/l-hand-scale"),
    ("hand_scale_r", "Arms", "hands/r-hand-scale"),
    ("finger_length_l", "Arms", "hands/l-hand-fingers-length"),
    ("finger_length_r", "Arms", "hands/r-hand-fingers-length"),
    ("knee_alignment_l", "Legs", "legs/l-leg-valgus"),
    ("knee_alignment_r", "Legs", "legs/r-leg-valgus"),
    ("ankle_girth", "Legs", "feet/measure-ankle-circ"),
    ("foot_length_l", "Legs", "feet/l-foot-scale-depth"),
    ("foot_length_r", "Legs", "feet/r-foot-scale-depth"),
)
MPFB_CONTROLS = (
    ("shoulders", "Torso", "torso/measure-shoulder-dist"),
    ("bust", "Torso", "torso/measure-bust-circ"),
    ("underbust", "Torso", "torso/measure-underbust-circ"),
    ("waist", "Torso", "torso/measure-waist-circ"),
    ("hips", "Torso", "torso/measure-hips-circ"),
    ("v_shape", "Torso", "torso/torso-vshape"),
    ("belly", "Torso", "stomach/stomach-pregnant"),
    ("buttocks", "Torso", "buttocks/buttocks-volume"),
    ("upper_arm_length", "Arms", "arms/measure-upperarm-length"),
    ("forearm_length", "Arms", "arms/measure-lowerarm-length"),
    ("upper_arm_girth", "Arms", "arms/measure-upperarm-circ"),
    ("thigh_length", "Legs", "legs/measure-upperleg-height"),
    ("shin_length", "Legs", "legs/measure-lowerleg-height"),
    ("thigh_girth", "Legs", "legs/measure-thigh-circ"),
    ("calf_girth", "Legs", "legs/measure-calf-circ"),
    ("neck_length", "Head", "neck/measure-neck-height"),
    ("neck_girth", "Head", "neck/measure-neck-circ"),
)
MPFB_FACE = (
    ("cheek", (
        "l-cheek-bones-decr", "l-cheek-bones-incr", "l-cheek-inner-decr", "l-cheek-inner-incr", "l-cheek-trans-down",
        "l-cheek-trans-up", "l-cheek-volume-decr", "l-cheek-volume-incr", "r-cheek-bones-decr", "r-cheek-bones-incr",
        "r-cheek-inner-decr", "r-cheek-inner-incr", "r-cheek-trans-down", "r-cheek-trans-up", "r-cheek-volume-decr",
        "r-cheek-volume-incr",
    )),
    ("chin", (
        "chin-bones-decr", "chin-bones-incr", "chin-cleft-decr", "chin-cleft-incr", "chin-height-decr",
        "chin-height-incr", "chin-jaw-drop-decr", "chin-jaw-drop-incr", "chin-prognathism-decr",
        "chin-prognathism-incr", "chin-prominent-decr", "chin-prominent-incr", "chin-triangle", "chin-width-decr",
        "chin-width-incr",
    )),
    ("ears", (
        "l-ear-flap-decr", "l-ear-flap-incr", "l-ear-lobe-decr", "l-ear-lobe-incr", "l-ear-rot-backward",
        "l-ear-rot-forward", "l-ear-scale-decr", "l-ear-scale-depth-decr", "l-ear-scale-depth-incr",
        "l-ear-scale-incr", "l-ear-scale-vert-decr", "l-ear-scale-vert-incr", "l-ear-shape-pointed",
        "l-ear-shape-round", "l-ear-shape-square", "l-ear-shape-triangle", "l-ear-trans-backward", "l-ear-trans-down",
        "l-ear-trans-forward", "l-ear-trans-up", "l-ear-wing-decr", "l-ear-wing-incr", "r-ear-flap-decr",
        "r-ear-flap-incr", "r-ear-lobe-decr", "r-ear-lobe-incr", "r-ear-rot-backward", "r-ear-rot-forward",
        "r-ear-scale-decr", "r-ear-scale-depth-decr", "r-ear-scale-depth-incr", "r-ear-scale-incr",
        "r-ear-scale-vert-decr", "r-ear-scale-vert-incr", "r-ear-shape-pointed", "r-ear-shape-round",
        "r-ear-shape-square", "r-ear-shape-triangle", "r-ear-trans-backward", "r-ear-trans-down",
        "r-ear-trans-forward", "r-ear-trans-up", "r-ear-wing-decr", "r-ear-wing-incr",
    )),
    ("eyebrows", (
        "eyebrows-angle-down", "eyebrows-angle-up", "eyebrows-trans-backward", "eyebrows-trans-down",
        "eyebrows-trans-forward", "eyebrows-trans-up",
    )),
    ("eyes", (
        "l-eye-bag-decr", "l-eye-bag-height-decr", "l-eye-bag-height-incr", "l-eye-bag-in", "l-eye-bag-incr",
        "l-eye-bag-out", "l-eye-corner1-down", "l-eye-corner1-up", "l-eye-corner2-down", "l-eye-corner2-up",
        "l-eye-epicanthus-in", "l-eye-epicanthus-out", "l-eye-eyefold-angle-down", "l-eye-eyefold-angle-up",
        "l-eye-eyefold-concave", "l-eye-eyefold-convex", "l-eye-eyefold-down", "l-eye-eyefold-up",
        "l-eye-height1-decr", "l-eye-height1-incr", "l-eye-height2-decr", "l-eye-height2-incr", "l-eye-height3-decr",
        "l-eye-height3-incr", "l-eye-push1-in", "l-eye-push1-out", "l-eye-push2-in", "l-eye-push2-out",
        "l-eye-scale-decr", "l-eye-scale-incr", "l-eye-trans-down", "l-eye-trans-in", "l-eye-trans-out",
        "l-eye-trans-up", "r-eye-bag-decr", "r-eye-bag-height-decr", "r-eye-bag-height-incr", "r-eye-bag-in",
        "r-eye-bag-incr", "r-eye-bag-out", "r-eye-corner1-down", "r-eye-corner1-up", "r-eye-corner2-down",
        "r-eye-corner2-up", "r-eye-epicanthus-in", "r-eye-epicanthus-out", "r-eye-eyefold-angle-down",
        "r-eye-eyefold-angle-up", "r-eye-eyefold-concave", "r-eye-eyefold-convex", "r-eye-eyefold-down",
        "r-eye-eyefold-up", "r-eye-height1-decr", "r-eye-height1-incr", "r-eye-height2-decr", "r-eye-height2-incr",
        "r-eye-height3-decr", "r-eye-height3-incr", "r-eye-push1-in", "r-eye-push1-out", "r-eye-push2-in",
        "r-eye-push2-out", "r-eye-scale-decr", "r-eye-scale-incr", "r-eye-trans-down", "r-eye-trans-in",
        "r-eye-trans-out", "r-eye-trans-up",
    )),
    ("forehead", (
        "forehead-nubian-decr", "forehead-nubian-incr", "forehead-scale-vert-decr", "forehead-scale-vert-incr",
        "forehead-temple-decr", "forehead-temple-incr", "forehead-trans-backward", "forehead-trans-forward",
    )),
    ("head", (
        "head-age-decr", "head-age-incr", "head-angle-in", "head-angle-out", "head-back-scale-depth-decr",
        "head-back-scale-depth-incr", "head-diamond", "head-fat-decr", "head-fat-incr", "head-invertedtriangular",
        "head-oval", "head-rectangular", "head-round", "head-scale-depth-decr", "head-scale-depth-incr",
        "head-scale-horiz-decr", "head-scale-horiz-incr", "head-scale-vert-decr", "head-scale-vert-incr",
        "head-square", "head-triangular",
    )),
    ("mouth", (
        "mouth-angles-down", "mouth-angles-up", "mouth-cupidsbow-decr", "mouth-cupidsbow-incr",
        "mouth-cupidsbow-width-decr", "mouth-cupidsbow-width-incr", "mouth-dimples-in", "mouth-dimples-out",
        "mouth-laugh-lines-in", "mouth-laugh-lines-out", "mouth-lowerlip-ext-down", "mouth-lowerlip-ext-up",
        "mouth-lowerlip-height-decr", "mouth-lowerlip-height-incr", "mouth-lowerlip-middle-down",
        "mouth-lowerlip-middle-up", "mouth-lowerlip-volume-decr", "mouth-lowerlip-volume-incr",
        "mouth-lowerlip-width-decr", "mouth-lowerlip-width-incr", "mouth-philtrum-volume-decr",
        "mouth-philtrum-volume-incr", "mouth-scale-depth-decr", "mouth-scale-depth-incr", "mouth-scale-horiz-decr",
        "mouth-scale-horiz-incr", "mouth-scale-vert-decr", "mouth-scale-vert-incr", "mouth-trans-backward",
        "mouth-trans-down", "mouth-trans-forward", "mouth-trans-in", "mouth-trans-out", "mouth-trans-up",
        "mouth-upperlip-ext-down", "mouth-upperlip-ext-up", "mouth-upperlip-height-decr",
        "mouth-upperlip-height-incr", "mouth-upperlip-middle-down", "mouth-upperlip-middle-up",
        "mouth-upperlip-volume-decr", "mouth-upperlip-volume-incr", "mouth-upperlip-width-decr",
        "mouth-upperlip-width-incr",
    )),
    ("nose", (
        "nose-base-down", "nose-base-up", "nose-compression-compress", "nose-compression-uncompress",
        "nose-curve-concave", "nose-curve-convex", "nose-flaring-decr", "nose-flaring-incr", "nose-greek-decr",
        "nose-greek-incr", "nose-hump-decr", "nose-hump-incr", "nose-nostrils-angle-down", "nose-nostrils-angle-up",
        "nose-nostrils-width-decr", "nose-nostrils-width-incr", "nose-point-down", "nose-point-up",
        "nose-point-width-decr", "nose-point-width-incr", "nose-scale-depth-decr", "nose-scale-depth-incr",
        "nose-scale-horiz-decr", "nose-scale-horiz-incr", "nose-scale-vert-decr", "nose-scale-vert-incr",
        "nose-septumangle-decr", "nose-septumangle-incr", "nose-trans-backward", "nose-trans-down",
        "nose-trans-forward", "nose-trans-in", "nose-trans-out", "nose-trans-up", "nose-volume-decr",
        "nose-volume-incr", "nose-width1-decr", "nose-width1-incr", "nose-width2-decr", "nose-width2-incr",
        "nose-width3-decr", "nose-width3-incr",
    )),
)
MPFB_RIG ="rigs/standard/rig.game_engine.json"
MPFB_WEIGHTS = "rigs/standard/weights.game_engine.json"
MPFB_ROLES = {
    "pelvis": "pelvis", "spine": ["spine_01", "spine_02", "spine_03"], "neck": "neck_01", "head": "head",
    "clavicle_l": "clavicle_l", "upperarm_l": "upperarm_l", "lowerarm_l": "lowerarm_l", "hand_l": "hand_l",
    "thigh_l": "thigh_l", "shin_l": "calf_l", "foot_l": "foot_l", "toe_l": "ball_l",
    "clavicle_r": "clavicle_r", "upperarm_r": "upperarm_r", "lowerarm_r": "lowerarm_r", "hand_r": "hand_r",
    "thigh_r": "thigh_r", "shin_r": "calf_r", "foot_r": "foot_r", "toe_r": "ball_r",
}
MPFB_FEET = {"left": ["foot_l", "ball_l"], "right": ["foot_r", "ball_r"]}
MHR_ROLES = {
    "pelvis": "root", "spine": ["c_spine0", "c_spine1", "c_spine2", "c_spine3"], "neck": "c_neck", "head": "c_head",
    "clavicle_l": "l_clavicle", "upperarm_l": "l_uparm", "lowerarm_l": "l_lowarm", "hand_l": "l_wrist",
    "thigh_l": "l_upleg", "shin_l": "l_lowleg", "foot_l": "l_foot", "toe_l": "l_ball",
    "clavicle_r": "r_clavicle", "upperarm_r": "r_uparm", "lowerarm_r": "r_lowarm", "hand_r": "r_wrist",
    "thigh_r": "r_upleg", "shin_r": "r_lowleg", "foot_r": "r_foot", "toe_r": "r_ball",
}
MHR_FEET = {
    "left": ["l_foot", "l_talocrural", "l_subtalar", "l_transversetarsal", "l_ball"],
    "right": ["r_foot", "r_talocrural", "r_subtalar", "r_transversetarsal", "r_ball"],
}


def f32(x: float) -> float:
    return struct.unpack("<f", struct.pack("<f", x))[0]


def le(values: array.array) -> bytes:
    if sys.byteorder == "big" and values.itemsize > 1:
        values = array.array(values.typecode, values)
        values.byteswap()
    return values.tobytes()


def pad4(data: bytearray) -> None:
    data.extend(b"\0" * (-len(data) % 4))


class Npy:
    def __init__(self, stream, name: str):
        if stream.read(6) != b"\x93NUMPY":
            raise SystemExit(f"{name}: not a .npy array")
        major = stream.read(2)[0]
        size = struct.unpack("<H" if major == 1 else "<I", stream.read(2 if major == 1 else 4))[0]
        header = ast.literal_eval(stream.read(size).decode("latin-1"))
        if not isinstance(header, dict) or header.get("fortran_order"):
            raise SystemExit(f"{name}: only C-ordered arrays are read")
        self.descr, self.shape, self.stream, self.name = header["descr"], tuple(header["shape"]), stream, name
        if self.descr not in NPY_TYPES and not self.descr.startswith("<U"):
            raise SystemExit(f"{name}: dtype {self.descr} is refused (no object or pickled arrays)")

    def count(self) -> int:
        return math.prod(self.shape)

    def read(self, items: int | None = None) -> array.array:
        code, width = NPY_TYPES[self.descr]
        items = self.count() if items is None else items
        raw = self.stream.read(items * width)
        if len(raw) != items * width:
            raise SystemExit(f"{self.name}: truncated")
        values = array.array(code)
        values.frombytes(raw)
        if sys.byteorder == "big" and width > 1:
            values.byteswap()
        return values

    def strings(self) -> list[str]:
        width = int(self.descr[2:])
        raw = self.stream.read(self.count() * width * 4)
        return [raw[i * width * 4:(i + 1) * width * 4].decode("utf-32-le").rstrip("\0") for i in range(self.count())]


class Npz:
    def __init__(self, source, name: str):
        self.zip, self.name = zipfile.ZipFile(source), name

    def array(self, key: str) -> Npy:
        return Npy(self.zip.open(f"{key}.npy"), f"{self.name}:{key}")

    def values(self, key: str) -> array.array:
        return self.array(key).read()


def sparse_rows(npy: Npy, rows: int, vertices: int):
    for _ in range(rows):
        row = npy.read(vertices * 3)
        xs, ys, zs = row[0::3], row[1::3], row[2::3]
        keep = [i for i, (x, y, z) in enumerate(zip(xs, ys, zs)) if x or y or z]
        values = array.array("f")
        for i in keep:
            values.extend((xs[i], ys[i], zs[i]))
        yield keep, values


def block(indices: list[int], values, vertices: int, index_bytes: int) -> bytes:
    out = bytearray()
    peak = max((abs(v) for v in values), default=0.0)
    scale = f32(peak / 32767.0) if peak > 0.0 else 0.0
    out += struct.pack("<If", len(indices), scale)
    if len(indices) != vertices:
        out += le(array.array("H" if index_bytes == 2 else "I", indices))
        pad4(out)
    if scale > 0.0:
        quantized = array.array("h", (max(-32767, min(32767, round(v / scale))) for v in values))
    else:
        quantized = array.array("h", bytes(2 * len(values)))
    out += le(quantized)
    pad4(out)
    return bytes(out)


def csr(rows: int, cols: int, entries: list[tuple[int, int, float]]) -> bytes:
    entries = sorted(entries)
    starts = array.array("I", [0] * (rows + 1))
    for r, _, _ in entries:
        starts[r + 1] += 1
    for r in range(rows):
        starts[r + 1] += starts[r]
    return struct.pack("<II", rows, cols) + le(starts) + le(array.array("I", (c for _, c, _ in entries))) + le(array.array("f", (v for _, _, v in entries)))


def skin(joints_of, weights_of, count: int, k: int) -> bytes:
    joints = array.array("H")
    weights = array.array("H")
    for v in range(count):
        pairs = sorted(((w, j) for j, w in zip(joints_of(v), weights_of(v)) if w > 0.0), key=lambda p: (-p[0], p[1]))[:k]
        total = sum(w for w, _ in pairs) or 1.0
        pairs += [(0.0, 0)] * (k - len(pairs))
        joints.extend(j for _, j in pairs)
        weights.extend(round(w / total * 65535.0) for w, _ in pairs)
    return le(joints) + le(weights)


def crown(base: array.array, vertices: int) -> list[int]:
    ys = base[1:vertices * 3:3]
    low, high = min(ys), max(ys)
    edge = low + CROWN * (high - low)
    return [i for i, y in enumerate(ys) if y >= edge]


def write(sections: list[tuple[bytes, bytes]]) -> bytes:
    head = len(MAGIC) + 2 + 4 + 12 * len(sections)
    head += -head % 4
    table = bytearray(MAGIC + struct.pack("<HI", FORMAT, len(sections)))
    body = bytearray()
    for tag, data in sections:
        table += tag + struct.pack("<II", head + len(body), len(data))
        body += data
        pad4(body)
    table.extend(b"\0" * (head - len(table)))
    return bytes(table + body)


def meta(data: dict) -> bytes:
    return json.dumps(data, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def qmul(a, b):
    x1, y1, z1, w1 = a
    x2, y2, z2, w2 = b
    return (w1 * x2 + x1 * w2 + y1 * z2 - z1 * y2, w1 * y2 - x1 * z2 + y1 * w2 + z1 * x2, w1 * z2 + x1 * y2 - y1 * x2 + z1 * w2, w1 * w2 - x1 * x2 - y1 * y2 - z1 * z2)


def qrot(q, v):
    ax, ay, az, s = q
    cx, cy, cz = ay * v[2] - az * v[1], az * v[0] - ax * v[2], ax * v[1] - ay * v[0]
    dx, dy, dz = ay * cz - az * cy, az * cx - ax * cz, ax * cy - ay * cx
    return (v[0] + 2 * (s * cx + dx), v[1] + 2 * (s * cy + dy), v[2] + 2 * (s * cz + dz))


def nearest(base: array.array, vertices: int, point, count: int) -> list[tuple[int, float]]:
    found = []
    for i in range(vertices):
        dx, dy, dz = base[3 * i] - point[0], base[3 * i + 1] - point[1], base[3 * i + 2] - point[2]
        found.append((dx * dx + dy * dy + dz * dz, i))
    found.sort()
    pick = found[:count]
    weights = [1.0 / (d + 1e-6) for d, _ in pick]
    total = sum(weights)
    return [(i, w / total) for (_, i), w in zip(pick, weights)]


def regressor(rows: list[list[tuple[int, float]]]) -> bytes:
    starts = array.array("I", [0])
    index = array.array("I")
    weight = array.array("f")
    for row in rows:
        for i, w in row:
            index.append(i)
            weight.append(w)
        starts.append(len(index))
    return le(starts) + le(index) + le(weight)


def expression_names(path: Path) -> list[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"))
    for node in tree.body:
        target = node.target if isinstance(node, ast.AnnAssign) else (node.targets[0] if isinstance(node, ast.Assign) else None)
        if isinstance(target, ast.Name) and target.id == "FACE_EXPRESSION_NAMES":
            return [str(x) for x in ast.literal_eval(node.value)]
    raise SystemExit(f"{path}: no FACE_EXPRESSION_NAMES")


def convert_mhr(common: Path, lod_zip: Path, lod: int, expressions: Path, work: Path) -> bytes:
    with zipfile.ZipFile(common) as bundle:
        rig = Npz(io.BytesIO(bundle.read("rig.npz")), "rig.npz")
    work.mkdir(parents=True, exist_ok=True)
    unpacked = work / f"lod{lod}.npz"
    with zipfile.ZipFile(lod_zip) as bundle, bundle.open(f"lod{lod}.npz") as src, open(unpacked, "wb") as dst:
        shutil.copyfileobj(src, dst, 1 << 20)
    try:
        return mhr_body(rig, Npz(unpacked, unpacked.name), lod, expression_names(expressions))
    finally:
        unpacked.unlink()


def mhr_body(rig: Npz, lod_npz: Npz, lod: int, expressions: list[str]) -> bytes:
    names = rig.array("joint_names").strings()
    parents = list(rig.values("joint_parents"))
    offsets = rig.values("joint_offsets")
    pre = rig.values("joint_prerotations")
    inverse = rig.values("inverse_bind_pose")
    joints = len(names)
    position, rotation = [], []
    for j in range(joints):
        local_t, local_q = tuple(offsets[3 * j:3 * j + 3]), tuple(pre[4 * j:4 * j + 4])
        p = parents[j]
        if p < 0:
            position.append(local_t)
            rotation.append(local_q)
        else:
            if p >= j:
                raise SystemExit("rig.npz: a parent follows its child")
            moved = qrot(rotation[p], local_t)
            position.append(tuple(a + b for a, b in zip(position[p], moved)))
            rotation.append(qmul(rotation[p], local_q))
    worst = 0.0
    for j in range(joints):
        t, q = tuple(inverse[8 * j:8 * j + 3]), tuple(inverse[8 * j + 3:8 * j + 7])
        moved = qrot(rotation[j], t)
        worst = max(worst, *(abs(position[j][k] + moved[k]) for k in range(3)))
        product = qmul(rotation[j], q)
        worst = max(worst, min(max(abs(a - b) for a, b in zip(product, (0, 0, 0, 1))), max(abs(a + b) for a, b in zip(product, (0, 0, 0, 1)))) * 100.0)
    if worst > 0.01:
        raise SystemExit(f"rig.npz: the inverse bind pose is not the zero-parameter skeleton (off by {worst})")

    transform = rig.array("parameter_transform")
    rows, cols = transform.shape
    values = transform.read()
    params = rig.array("parameter_names").strings()
    used = max((c for r in range(rows) for c in range(cols) if values[r * cols + c] != 0.0), default=-1) + 1
    entries = [(r, c, values[r * cols + c]) for r in range(rows) for c in range(used) if values[r * cols + c] != 0.0]
    pose_mask = list(rig.values("pose_parameters"))[:used]
    scale_mask = list(rig.values("scaling_parameters"))[:used]

    w1_index = rig.values("0.sparse_indices")
    w1_weight = rig.values("0.sparse_weight")
    mask = rig.array("posedirs_sparse_mask")
    hidden, features = mask.shape
    count = len(w1_weight)
    w1 = [(w1_index[k], w1_index[count + k], w1_weight[k]) for k in range(count)]

    base_npy = lod_npz.array("base_shape")
    vertices = base_npy.shape[0]
    base = base_npy.read()
    faces = lod_npz.values("faces")
    uv = lod_npz.values("texcoords")
    uv_faces = lod_npz.values("texcoord_faces")
    skin_npy = lod_npz.array("skin_indices")
    width = skin_npy.shape[1]
    skin_j = skin_npy.read()
    skin_w = lod_npz.values("skin_weights")
    k = max(sum(1 for w in skin_w[v * width:(v + 1) * width] if w > 0.0) for v in range(vertices))
    index_bytes = 2 if vertices <= 65536 else 4

    shapes = lod_npz.array("shape_vectors")
    total = shapes.shape[0]
    identity = total - len(expressions)
    if identity != 45:
        raise SystemExit(f"lod{lod}.npz: {total} blend shapes, expected 45 identity and {len(expressions)} expression shapes")
    shap = bytearray()
    components = []
    for c, (keep, deltas) in enumerate(sparse_rows(shapes, total, vertices)):
        shap += block(keep, deltas, vertices, index_bytes)
        if c < identity:
            components.append({"name": f"identity_{c:02d}", "group": "identity", "range": [-3.0, 3.0]})
        else:
            components.append({"name": expressions[c - identity], "group": "expression", "range": [0.0, 1.0]})
    crw2 = bytearray()
    correctives = lod_npz.array("corrective_blendshapes")
    for keep, deltas in sparse_rows(correctives, correctives.shape[0], vertices):
        crw2 += block(keep, deltas, vertices, index_bytes)

    dominant = []
    for v in range(vertices):
        ws = skin_w[v * width:(v + 1) * width]
        best = max(range(width), key=lambda i: (ws[i], -i))
        dominant.append(skin_j[v * width + best])
    rows_reg = [[] if parents[j] < 0 else nearest(base, vertices, position[j], NEAREST) for j in range(joints)]

    info = {
        "format": FORMAT, "name": f"mhr-lod{lod}", "kind": "mhr", "lod": lod, "metres_per_unit": MHR_UNITS,
        "up": [0, 1, 0], "forward": [0, 0, 1], "left": [1, 0, 0],
        "vertices": vertices, "mesh_vertices": vertices, "triangles": len(faces) // 3, "quads": 0, "uvs": len(uv) // 2,
        "influences": k, "index_bytes": index_bytes,
        "joints": names, "parents": parents, "roles": MHR_ROLES, "feet": MHR_FEET,
        "components": components, "controls": [],
        "parameters": params[:used], "pose_parameters": [bool(x) for x in pose_mask], "scale_parameters": [bool(x) for x in scale_mask],
        "correctives": {"hidden": hidden, "features": features, "first_joint": 2},
        "source": {"name": "Momentum Human Rig v1.2.2", "licence": "Apache-2.0", "copyright": "Copyright (c) Meta Platforms, Inc. and affiliates",
                   "files": ["mhr-assets-v1-common.zip:rig.npz", f"mhr-assets-v1-lod{lod}.zip:lod{lod}.npz", "mhr/face_expression.py"]},
    }
    return write([
        (b"META", meta(info)),
        (b"BASE", le(base)),
        (b"TRIS", le(array.array("I", faces))),
        (b"UVXY", le(uv)),
        (b"UVTR", le(array.array("I", uv_faces))),
        (b"SKIN", skin(lambda v: skin_j[v * width:(v + 1) * width], lambda v: skin_w[v * width:(v + 1) * width], vertices, k)),
        (b"JPOS", le(array.array("f", (x for p in position for x in p)))),
        (b"JROT", le(array.array("f", (x for q in rotation for x in q)))),
        (b"JPAR", le(array.array("i", parents))),
        (b"JREG", regressor(rows_reg)),
        (b"SHAP", bytes(shap)),
        (b"PXFM", csr(rows, used, entries)),
        (b"CRW1", csr(hidden, features, w1)),
        (b"CRW2", bytes(crw2)),
        (b"CRWN", le(array.array("I", crown(base, vertices)))),
    ])


def read_target(path: Path) -> dict[int, tuple[float, float, float]]:
    out = {}
    with gzip.open(path, "rt", encoding="utf-8") as text:
        for line in text:
            parts = line.split()
            if len(parts) == 4 and not parts[0].startswith("#"):
                out[int(parts[0])] = (float(parts[1]), float(parts[2]), float(parts[3]))
    return out


def macro_axes(path: Path) -> dict[str, list[list]]:
    spec = json.loads(path.read_text(encoding="utf-8"))["macrotargets"]
    axes = {}
    for axis in ("gender", "age", "muscle", "weight") + MPFB_NEW_AXES:
        parts = spec[axis]["parts"]
        points = [[parts[0]["low"], 0.0]] + [[p["high"], min(1.0, round(p["highest"], 4))] for p in parts]
        axes[axis] = [[label, 0.5 if label == "" or abs(at - 0.5) < 0.001 else at] for label, at in points]
    return axes


def ends(stem: str) -> tuple[str, str]:
    for tail, pair in MPFB_ENDS.items():
        if stem.endswith("-" + tail):
            return pair
    return ("decr", "incr")


def corner_families() -> list[tuple[str, str, list[dict[str, str]]]]:
    out = []
    for g in MPFB_GENDERS:
        for a in MPFB_AGES:
            for m in MPFB_MUSCLE:
                for w in MPFB_WEIGHT:
                    base = {"gender": g, "age": a, "muscle": m, "weight": w}
                    for h in MPFB_HEIGHT:
                        out.append(("height", f"macrodetails/height/{g}-{a}-{m}-{w}-{h}", [base | {"height": h}]))
                    for p in MPFB_PROPORTIONS:
                        out.append(("proportions", f"macrodetails/proportions/{g}-{a}-{m}-{w}-{p}", [base | {"proportions": p}]))
                    if g != "female":
                        continue
                    for c in MPFB_CUP:
                        for f in MPFB_FIRMNESS:
                            if c != "averagecup" or f != "averagefirmness":
                                out.append(("breast", f"breast/{g}-{a}-{m}-{w}-{c}-{f}", [base | {"cupsize": c, "firmness": f}]))
    return out


def mpfb2_files() -> list[str]:
    targets = [f"macrodetails/{r}-{g}-{a}" for g in MPFB_GENDERS for a in MPFB_AGES for r in MPFB_RACES]
    targets += [f"macrodetails/universal-{g}-{a}-{m}-{w}" for g in MPFB_GENDERS for a in MPFB_AGES for m in MPFB_MUSCLE for w in MPFB_WEIGHT]
    targets += [f"{stem}-{side}" for _, _, stem in MPFB_CONTROLS + MPFB_CONTROLS_03 for side in ends(stem)]
    targets += [f"{folder}/{name}" for folder, names in MPFB_FACE for name in names]
    targets += [rel for _, rel, _ in corner_families()]
    files =["3dobjs/base.obj", MPFB_RIG, MPFB_WEIGHTS, "targets/macrodetails/macro.json"] + [f"targets/{t}.target.gz" for t in targets]
    return sorted(f"{MPFB_DATA}/{f}" for f in files)


def convert_mpfb2(root: Path) -> bytes:
    data = root / MPFB_DATA
    positions, uvs, groups, current = [], [], {}, None
    for line in (data / "3dobjs/base.obj").read_text(encoding="utf-8").splitlines():
        if line.startswith("v "):
            positions.append(tuple(float(x) for x in line.split()[1:4]))
        elif line.startswith("vt "):
            uvs.append(tuple(float(x) for x in line.split()[1:3]))
        elif line.startswith("g "):
            current = line.split()[1]
        elif line.startswith("f "):
            corners = [tuple(int(x) - 1 if x else -1 for x in (t.split("/") + [""])[:2]) for t in line.split()[1:]]
            groups.setdefault(current, []).append(corners)
    body = groups["body"]
    mesh = sorted({v for face in body for v, _ in face})
    if mesh != list(range(len(mesh))):
        raise SystemExit("base.obj: the body vertices are not the first vertices")
    rig = json.loads((data / MPFB_RIG).read_text(encoding="utf-8"))
    children: dict[str, list[str]] = {}
    for name in sorted(rig):
        children.setdefault(rig[name]["parent"] or "", []).append(name)
    order, queue = [], list(children.get("", []))
    while queue:
        name = queue.pop(0)
        order.append(name)
        queue.extend(children.get(name, []))
    if len(order) != len(rig):
        raise SystemExit(f"{MPFB_RIG}: the bones do not form one tree")
    cubes = {}
    for name in order:
        head = rig[name]["head"]
        if head.get("strategy") != "CUBE":
            raise SystemExit(f"{MPFB_RIG}: {name} is not placed by a joint cube")
        cubes[name] = sorted({v for face in groups[head["cube_name"]] for v, _ in face})
    helpers = sorted({v for cube in cubes.values() for v in cube} - set(mesh))
    keep = mesh + helpers
    new = {old: i for i, old in enumerate(keep)}
    base = array.array("f", (x for v in keep for x in positions[v]))
    vertices = len(keep)
    index_bytes = 2 if vertices <= 65536 else 4
    names = order
    parents = [names.index(rig[n]["parent"]) if rig[n]["parent"] else -1 for n in names]
    position = [tuple(sum(positions[v][k] for v in cubes[n]) / len(cubes[n]) for k in range(3)) for n in names]
    rows_reg = [[(new[v], 1.0 / len(cubes[n])) for v in cubes[n]] for n in names]

    weights = json.loads((data / MPFB_WEIGHTS).read_text(encoding="utf-8"))["weights"]
    per_vertex: list[list[tuple[int, float]]] = [[] for _ in mesh]
    for bone, pairs in weights.items():
        j = names.index(bone)
        for v, w in pairs:
            if v < len(mesh) and w > 0.0:
                per_vertex[v].append((j, w))
    k = min(8, max(len(p) for p in per_vertex))

    def target(rel: str) -> dict[int, tuple[float, float, float]]:
        return {new[i]: d for i, d in read_target(data / "targets" / f"{rel}.target.gz").items() if i in new}

    shap = bytearray()
    components = []

    def add(name: str, group: str, deltas: dict[int, tuple[float, float, float]], **extra) -> None:
        idx = sorted(deltas)
        values = array.array("f", (f32(x) for i in idx for x in deltas[i]))
        nonlocal shap
        shap += block(idx, values, vertices, index_bytes)
        components.append({"name": name, "group": group, **extra})

    for gender in MPFB_GENDERS:
        for age in MPFB_AGES:
            mixed: dict[int, list[float]] = {}
            for race in MPFB_RACES:
                for i, d in target(f"macrodetails/{race}-{gender}-{age}").items():
                    acc = mixed.setdefault(i, [0.0, 0.0, 0.0])
                    for c in range(3):
                        acc[c] += d[c] / len(MPFB_RACES)
            add(f"{gender}-{age}", "macro", {i: tuple(d) for i, d in mixed.items()}, corner={"gender": gender, "age": age})
    for gender in MPFB_GENDERS:
        for age in MPFB_AGES:
            for muscle in MPFB_MUSCLE:
                for weight in MPFB_WEIGHT:
                    name = f"universal-{gender}-{age}-{muscle}-{weight}"
                    add(name, "macro", target(f"macrodetails/{name}"), corner={"gender": gender, "age": age, "muscle": muscle, "weight": weight})
    controls = []
    for control, group, stem in MPFB_CONTROLS + MPFB_CONTROLS_03:
        folder, base_name = stem.split("/")
        low, high = ends(stem)
        for side in (low, high):
            add(f"{base_name}-{side}", "target", target(f"{folder}/{base_name}-{side}"))
        controls.append({"name": control, "group": group, "negative": f"{base_name}-{low}", "positive": f"{base_name}-{high}", "range": [-1.0, 1.0]})
    for folder, stems in MPFB_FACE:
        for stem in stems:
            add(stem, "face", target(f"{folder}/{stem}"), region=folder)
    for _, rel, corners in corner_families():
        add(rel.rsplit("/", 1)[1], "macro", target(rel), corner=corners[0])
    rotations = [f"{n}_{axis}" for n in names for axis in ("rx", "ry", "rz")]
    transform = csr(len(names) * 7, len(rotations), [(j * 7 + 3 + a, j * 3 + a, 1.0) for j in range(len(names)) for a in range(3)])

    tris, quads, uv_tris, uv_quads = array.array("I"), array.array("I"), array.array("I"), array.array("I")
    for face in body:
        if len(face) == 4:
            quads.extend(v for v, _ in face)
            uv_quads.extend(t for _, t in face)
        elif len(face) == 3:
            tris.extend(v for v, _ in face)
            uv_tris.extend(t for _, t in face)
        else:
            raise SystemExit("base.obj: a body face with more than four corners")

    info = {
        "format": FORMAT, "name": "mpfb2", "kind": "mpfb", "metres_per_unit": MPFB_UNITS,
        "up": [0, 1, 0], "forward": [0, 0, 1], "left": [1, 0, 0],
        "vertices": vertices, "mesh_vertices": len(mesh), "triangles": len(tris) // 3, "quads": len(quads) // 4, "uvs": len(uvs),
        "influences": k, "index_bytes": index_bytes,
        "joints": names, "parents": parents, "roles": MPFB_ROLES, "feet": MPFB_FEET,
        "components": components, "controls": controls,
        "macro": {"axes": macro_axes(data / "targets/macrodetails/macro.json"), "default": {axis: 0.5 for axis in ("gender", "age", "muscle", "weight") + MPFB_NEW_AXES}},
        "parameters": rotations, "pose_parameters": [True] * len(rotations), "scale_parameters": [False] * len(rotations),
        "source": {"name": "MPFB2 (MakeHuman) base mesh hm08, game engine rig and weights, shape targets", "licence": "CC0-1.0",
                   "copyright": "Released as CC0 by Data Collection AB, Joel Palmius and Jonas Hauquier", "files": [f"{MPFB_DATA}/3dobjs/base.obj", f"{MPFB_DATA}/{MPFB_RIG}", f"{MPFB_DATA}/{MPFB_WEIGHTS}", f"{MPFB_DATA}/targets"]},
    }
    return write([
        (b"META", meta(info)),
        (b"BASE", le(base)),
        (b"TRIS", le(tris)),
        (b"QUAD", le(quads)),
        (b"UVXY", le(array.array("f", (x for t in uvs for x in t)))),
        (b"UVTR", le(uv_tris)),
        (b"UVQD", le(uv_quads)),
        (b"SKIN", skin(lambda v: [j for j, _ in per_vertex[v]], lambda v: [w for _, w in per_vertex[v]], len(mesh), k)),
        (b"JPOS", le(array.array("f", (x for p in position for x in p)))),
        (b"JROT", le(array.array("f", (0.0, 0.0, 0.0, 1.0) * len(names)))),
        (b"JPAR", le(array.array("i", parents))),
        (b"JREG", regressor(rows_reg)),
        (b"SHAP", bytes(shap)),
        (b"PXFM", transform),
        (b"CRWN", le(array.array("I", crown(base, len(mesh))))),
    ])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="kind", required=True)
    mhr = sub.add_parser("mhr")
    mhr.add_argument("--common", type=Path, required=True)
    mhr.add_argument("--lod-zip", type=Path, required=True)
    mhr.add_argument("--lod", type=int, default=1)
    mhr.add_argument("--expressions", type=Path, required=True)
    mhr.add_argument("--out", type=Path, required=True)
    mpfb = sub.add_parser("mpfb2")
    mpfb.add_argument("--root", type=Path, required=True)
    mpfb.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.kind == "mhr":
        with tempfile.TemporaryDirectory() as work:
            data = convert_mhr(args.common, args.lod_zip, args.lod, args.expressions, Path(work))
    else:
        data = convert_mpfb2(args.root)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(data)
    print(f"  wrote {args.out} ({len(data)} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
