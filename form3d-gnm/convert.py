#!/usr/bin/env python3
"""Convert Google's GNM Head v4.0 weights into F3GNM files that form3d's frg-gnm reads.

    python3 form3d-gnm/convert.py --weights gnm_head.npz --landmarks head_sparse_68.txt \
        [--identity-decoder identity_decoder_model.npz --expression-decoder expression_decoder_model.npz] \
        --name gnm-head --out gnm-head.f3gnm

Standard library only (Python 3.11 or later). The NumPy archives are read by this
module's own .npy reader, which accepts plain numeric and fixed-width string
arrays only and refuses object arrays, so nothing is ever unpickled. No GNM code
is imported or run. Every float is copied bit for bit from the published float32
arrays (no quantization), so frg-gnm evaluates the published model exactly; the
same inputs give the same bytes on every machine.

F3GNM, format 1, little-endian:

    b"F3GNM\\0", u16 format, u32 section count,
    then per section: 4-byte tag, u32 offset, u32 length,
    then the sections, each starting on a 4-byte boundary.

    META  UTF-8 JSON: name, variant, GNM version, units (metres), counts, the
          joints with their parents, identity, expression, component and group
          names, the rotation frame, the landmark sets, the decoders, the source
          and what was left out
    TMPL  f32[V*3]   template vertex positions
    JTMP  f32[J*3]   template joint positions
    JPAR  i32[J]     parent of each joint, -1 for the root
    BONE  f32[J*9]   bone-aligned template joint orientations, row-major
    IDVB  sparse basis (below): the vertex identity basis, I components
    IDJB  f32[I*J*3] the joint identity basis
    EXPB  sparse basis: the expression basis, E components
    SKIN  f32[J*V]   skinning weights, joint-major
    JREG  u32[J+1] row starts, u32[n] vertices, f32[n] weights: the joint regressor
    QUAD  u32[Q*4]   quads; the triangles are Q[:, (0, 1, 2)] then Q[:, (2, 3, 0)],
                     exactly the published triangle array (checked here)
    QUVS  f32[Q*4*2] per-quad-corner texture coordinates in the per-region layout;
                     the triangle coordinates follow the same corner rule (checked)
    GRPS  u32[G+1] starts, u32[n] vertices, f32[n] values: the vertex groups, sparse
    MIRR  u32[V]     the mirror vertex of each vertex
    LM68  u32[L*3] vertices, f32[L*3] weights: head_sparse_68 landmarks
    DECI  decoder (below): the identity sampler, when given
    DECE  decoder: the expression sampler, when given

    Sparse basis: u32 components, then per component u32 runs, u32 vertices,
    u32[runs*2] (first vertex, count) pairs, f32[vertices*3] the deltas of the
    vertices the runs cover, in order. A vertex whose delta is zero (of either
    sign) in all three coordinates is left out; nothing else is.

    Decoder: u32 latent size, u32 condition size, u32 layers, then per layer
    u32 inputs, u32 outputs, u32 activation (0 linear, 1 relu), f32[inputs*outputs]
    the kernel row-major (input rows), f32[outputs] the bias.
"""

from __future__ import annotations

import argparse
import array
import ast
import json
import math
import struct
import sys
import zipfile
from pathlib import Path

MAGIC = b"F3GNM\0"
FORMAT = 1
NPY_TYPES = {"<f4": ("f", 4), "<i4": ("i", 4), "<i8": ("q", 8)}
LEFT_OUT = {
    "triangles": "derived from the quads (checked equal)",
    "triangle_uvs": "derived from the quad corners (checked equal)",
    "pose_correctives_regressor": "not carried: every value is zero in v4.0, and applying learned pose-dependent blend shapes before skinning is claimed by live patents (frg-gnm's HASHOUT log)",
}
ACTIVATIONS = {"linear": 0, "relu": 1}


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

    def read(self) -> array.array:
        code, width = NPY_TYPES[self.descr]
        raw = self.stream.read(self.count() * width)
        if len(raw) != self.count() * width:
            raise SystemExit(f"{self.name}: truncated")
        values = array.array(code)
        values.frombytes(raw)
        if sys.byteorder == "big":
            values.byteswap()
        return values

    def strings(self) -> list[str]:
        if not self.descr.startswith("<U"):
            raise SystemExit(f"{self.name}: not a string array")
        width = int(self.descr[2:])
        raw = self.stream.read(self.count() * width * 4)
        return [raw[i * width * 4:(i + 1) * width * 4].decode("utf-32-le").rstrip("\0") for i in range(self.count())]


class Npz:
    def __init__(self, path: Path):
        self.zip, self.name = zipfile.ZipFile(path), path.name
        self.keys = {n[:-4] for n in self.zip.namelist() if n.endswith(".npy")}

    def array(self, key: str) -> Npy:
        if key not in self.keys:
            raise SystemExit(f"{self.name}: no array {key}")
        return Npy(self.zip.open(f"{key}.npy"), f"{self.name}:{key}")

    def shape(self, key: str) -> tuple:
        return self.array(key).shape

    def values(self, key: str, shape: tuple | None = None) -> array.array:
        npy = self.array(key)
        if shape is not None and npy.shape != shape:
            raise SystemExit(f"{self.name}:{key}: shape {npy.shape}, expected {shape}")
        return npy.read()

    def strings(self, key: str) -> list[str]:
        return self.array(key).strings()


def le(values: array.array) -> bytes:
    if sys.byteorder == "big" and values.itemsize > 1:
        values = array.array(values.typecode, values)
        values.byteswap()
    return values.tobytes()


def u32(values) -> bytes:
    return le(array.array("I", values))


def f32(values) -> bytes:
    return le(values if isinstance(values, array.array) and values.typecode == "f" else array.array("f", values))


def sparse_basis(npy: Npy, components: int, vertices: int) -> bytes:
    out = bytearray(u32([components]))
    for _ in range(components):
        raw = npy.stream.read(vertices * 12)
        if len(raw) != vertices * 12:
            raise SystemExit(f"{npy.name}: truncated")
        row = array.array("f")
        row.frombytes(raw)
        if sys.byteorder == "big":
            row.byteswap()
        words = array.array("I")
        words.frombytes(raw)
        if sys.byteorder == "big":
            words.byteswap()
        keep = [i for i in range(vertices) if (words[3 * i] | words[3 * i + 1] | words[3 * i + 2]) & 0x7FFFFFFF]
        runs: list[tuple[int, int]] = []
        for i in keep:
            if runs and runs[-1][0] + runs[-1][1] == i:
                runs[-1] = (runs[-1][0], runs[-1][1] + 1)
            else:
                runs.append((i, 1))
        values = array.array("f")
        for i in keep:
            values.extend(row[3 * i:3 * i + 3])
        out += u32([len(runs), len(keep)])
        out += u32([x for r in runs for x in r])
        out += f32(values)
    return bytes(out)


def sparse_rows(values: array.array, rows: int, cols: int) -> bytes:
    starts, index, weight = [0], [], array.array("f")
    for r in range(rows):
        for c in range(cols):
            v = values[r * cols + c]
            if v != 0.0:
                index.append(c)
                weight.append(v)
        starts.append(len(index))
    return u32(starts) + u32(index) + f32(weight)


def decoder(path: Path) -> tuple[bytes, dict]:
    npz = Npz(path)
    latent = npz.values("latent_dim", ())[0]
    condition = npz.values("condition_dim", ())[0]
    activations = npz.strings("activations")
    out = bytearray(u32([latent, condition, len(activations)]))
    width = latent + condition
    layers = []
    for k, act in enumerate(activations):
        if act not in ACTIVATIONS:
            raise SystemExit(f"{path.name}: activation {act} is not linear or relu")
        shape = npz.shape(f"kernel_{k}")
        if len(shape) != 2 or shape[0] != width or npz.shape(f"bias_{k}") != (shape[1],):
            raise SystemExit(f"{path.name}: layer {k} has shape {shape}, expected ({width}, n) and a matching bias")
        out += u32([shape[0], shape[1], ACTIVATIONS[act]])
        out += f32(npz.values(f"kernel_{k}"))
        out += f32(npz.values(f"bias_{k}"))
        layers.append([shape[0], shape[1], act])
        width = shape[1]
    return bytes(out), {"latent": latent, "condition": condition, "layers": layers, "outputs": width}


def landmarks(path: Path, vertices: int) -> tuple[bytes, int]:
    rows = [line.split() for line in path.read_text(encoding="ascii").splitlines() if line.strip()]
    index, weight = [], array.array("f")
    for r in rows:
        if len(r) != 6:
            raise SystemExit(f"{path.name}: a landmark row has {len(r)} fields, expected 6")
        for k in range(3):
            v = int(r[2 * k])
            if not 0 <= v < vertices:
                raise SystemExit(f"{path.name}: vertex {v} is outside the mesh")
            index.append(v)
            weight.append(float(r[2 * k + 1]))
    return u32(index) + f32(weight), len(rows)


def write(sections: list[tuple[bytes, bytes]]) -> bytes:
    head = len(MAGIC) + 2 + 4 + 12 * len(sections)
    head += -head % 4
    table = bytearray(MAGIC + struct.pack("<HI", FORMAT, len(sections)))
    body = bytearray()
    for tag, data in sections:
        table += tag + struct.pack("<II", head + len(body), len(data))
        body += data
        body.extend(b"\0" * (-len(body) % 4))
    table.extend(b"\0" * (head - len(table)))
    return bytes(table + body)


def meta(data: dict) -> bytes:
    return json.dumps(data, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def convert(weights: Path, landmark_file: Path, name: str, source: dict, identity_decoder: Path | None = None, expression_decoder: Path | None = None) -> bytes:
    npz = Npz(weights)
    v, _ = npz.shape("template_vertex_positions")
    j, _ = npz.shape("template_joint_positions")
    i = npz.shape("vertex_identity_basis")[0]
    e = npz.shape("expression_basis")[0]
    q = npz.shape("quads")[0]
    g = npz.shape("vertex_groups")[0]
    unknown = npz.keys - {
        "template_vertex_positions", "template_joint_positions", "vertex_identity_basis", "identity_names", "joint_identity_basis",
        "expression_names", "expression_basis", "joint_names", "joint_parent_indices", "skinning_weights", "quads", "quad_uvs",
        "triangles", "triangle_uvs", "vertex_group_names", "vertex_groups", "mirror_indices", "version", "joint_regressor",
        "variant", "mesh_component_names", "pose_correctives_regressor", "bone_aligned_template_joint_orientations",
    }
    if unknown:
        raise SystemExit(f"{weights.name}: arrays this converter does not know: {', '.join(sorted(unknown))}")
    if "rotation_frame" in npz.keys or any(k.startswith("deformation_rig") for k in npz.keys) or "skeletal_pca_mapping" in npz.keys:
        raise SystemExit(f"{weights.name}: a rotation frame, deformation rig or skeletal mapping needs a new F3GNM format")
    quads = npz.values("quads", (q, 4))
    tris = npz.values("triangles", (2 * q, 3))
    derived = [quads[4 * k + c] for k in range(q) for c in (0, 1, 2)] + [quads[4 * k + c] for k in range(q) for c in (2, 3, 0)]
    if list(tris) != derived:
        raise SystemExit(f"{weights.name}: the triangles are not the quads split (0, 1, 2) and (2, 3, 0)")
    quvs = npz.values("quad_uvs", (q, 4, 2))
    tuvs = npz.values("triangle_uvs", (2 * q, 3, 2))
    duv = [quvs[8 * k + 2 * c + a] for k in range(q) for c in (0, 1, 2) for a in (0, 1)] + [quvs[8 * k + 2 * c + a] for k in range(q) for c in (2, 3, 0) for a in (0, 1)]
    if list(tuvs) != duv:
        raise SystemExit(f"{weights.name}: the triangle texture coordinates do not follow the quad corners")
    nonzero = sum(1 for x in npz.values("pose_correctives_regressor") if x != 0.0)
    if nonzero:
        raise SystemExit(f"{weights.name}: {nonzero} pose corrective values are not zero; leaving them out would change the model and applying them is claimed by live patents (frg-gnm's HASHOUT log), so this needs the owner's decision")
    joint_names = npz.strings("joint_names")
    parents = list(npz.values("joint_parent_indices", (j,)))
    mirror = npz.values("mirror_indices", (v,))
    if any(not 0 <= m < v for m in mirror):
        raise SystemExit(f"{weights.name}: a mirror index is outside the mesh")
    lm, lm_count = landmarks(landmark_file, v)
    info = {
        "format": FORMAT,
        "name": name,
        "variant": npz.strings("variant")[0],
        "gnm_version": npz.strings("version")[0],
        "units": "m",
        "axes": "x to the head's left, y up, z forward",
        "vertices": v,
        "quads": q,
        "triangles": 2 * q,
        "joints": [{"name": n, "parent": p} for n, p in zip(joint_names, parents)],
        "identity_names": npz.strings("identity_names"),
        "expression_names": npz.strings("expression_names"),
        "components": npz.strings("mesh_component_names"),
        "groups": npz.strings("vertex_group_names"),
        "rotation_frame": "world_aligned",
        "landmarks": {"head_sparse_68": lm_count},
        "pose_correctives": {"published_nonzero": nonzero, "carried": False},
        "left_out": LEFT_OUT,
        "source": source,
    }
    sections: list[tuple[bytes, bytes]] = []
    sections.append((b"TMPL", f32(npz.values("template_vertex_positions", (v, 3)))))
    sections.append((b"JTMP", f32(npz.values("template_joint_positions", (j, 3)))))
    sections.append((b"JPAR", le(array.array("i", parents))))
    sections.append((b"BONE", f32(npz.values("bone_aligned_template_joint_orientations", (j, 3, 3)))))
    basis = npz.array("vertex_identity_basis")
    if basis.shape != (i, v, 3) or basis.descr != "<f4":
        raise SystemExit(f"{weights.name}: vertex_identity_basis shape {basis.shape}")
    sections.append((b"IDVB", sparse_basis(basis, i, v)))
    sections.append((b"IDJB", f32(npz.values("joint_identity_basis", (i, j, 3)))))
    basis = npz.array("expression_basis")
    if basis.shape != (e, v, 3) or basis.descr != "<f4":
        raise SystemExit(f"{weights.name}: expression_basis shape {basis.shape}")
    sections.append((b"EXPB", sparse_basis(basis, e, v)))
    sections.append((b"SKIN", f32(npz.values("skinning_weights", (j, v)))))
    sections.append((b"JREG", sparse_rows(npz.values("joint_regressor", (j, v)), j, v)))
    sections.append((b"QUAD", u32(quads)))
    sections.append((b"QUVS", f32(quvs)))
    sections.append((b"GRPS", sparse_rows(npz.values("vertex_groups", (g, v)), g, v)))
    sections.append((b"MIRR", u32(mirror)))
    sections.append((b"LM68", lm))
    if identity_decoder is not None:
        data, about = decoder(identity_decoder)
        if about["outputs"] != i:
            raise SystemExit(f"{identity_decoder.name}: {about['outputs']} outputs for {i} identity components")
        sections.append((b"DECI", data))
        info["identity_sampler"] = about | {"classes": {"gender": ["female", "male"], "ethnicity": ["middle_eastern", "asian", "white", "black"]}}
    if expression_decoder is not None:
        data, about = decoder(expression_decoder)
        if about["outputs"] != e:
            raise SystemExit(f"{expression_decoder.name}: {about['outputs']} outputs for {e} expression components")
        sections.append((b"DECE", data))
        info["expression_sampler"] = about | {"classes": [
            "surprise", "disgust", "suck", "compress_face", "stretch_face", "happy", "squint", "platysma", "blow", "funneler",
            "smile_wide", "corners_down", "pucker", "wink_left", "wink_right", "mouth_left", "mouth_right", "lips_roll_in", "snarl", "tongue_center",
        ]}
    return write([(b"META", meta(info))] + sections)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--weights", type=Path, required=True)
    parser.add_argument("--landmarks", type=Path, required=True)
    parser.add_argument("--identity-decoder", type=Path)
    parser.add_argument("--expression-decoder", type=Path)
    parser.add_argument("--name", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    data = convert(args.weights, args.landmarks, args.name, {"weights": args.weights.name}, args.identity_decoder, args.expression_decoder)
    args.out.write_bytes(data)
    print(f"  wrote {args.out} ({len(data)} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
