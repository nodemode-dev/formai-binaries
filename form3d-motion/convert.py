#!/usr/bin/env python3
"""Convert the Rocketbox clips from the neutral JSON intermediate into form3d-motion files.

    python3 form3d-motion/convert.py <intermediate folder> <out folder>

Standard library only. Reads the intermediate (rocketbox-clip-v1 clips, rocketbox-rig-v1 rigs and
rocketbox-index-v1, as its README describes) and writes, all little-endian:

clips/<variant>/<file>.f3clip  (F3CLIP format 1, frg-motion's clip format)
    "F3CLIP\\0\\0", u32 format, str name, f32 fps, u32 frames, u8 root motion (0 in place, 1 ground plane,
    2 full), u8 looping, u16 joints; per joint str name, i16 parent (-1 for the root), f32x3 bind translation
    (metres), f32x4 bind rotation (x, y, z, w); u16 rotation tracks, each u16 joint, u8 kind (0 one rotation,
    1 one per frame) and the rotations packed in 6 bytes (the index of the largest component in bits 45 to 46,
    the other three in order in 15 bits each, scaled from [-1/sqrt 2, 1/sqrt 2], the largest made positive);
    u16 translation tracks, each u16 joint, f32x3 low, f32x3 step, then per frame three u16 steps above low.
    A str is a u16 byte count and UTF-8.
maps/rocketbox.f3map  (F3MAP format 1): "F3MAP\\0\\0\\0", u32 format, str skeleton, u16 slots, each str slot,
    u16 joints, str joint names.
index.f3midx  (F3MIDX format 1): "F3MIDX\\0\\0", u32 format, u16 categories and their strs, u32 clips, each
    str name, str path, str map, u8 root motion, u16 category, u8 performer (1 female, 2 male), f32 fps,
    u32 frames, f32 seconds.

The bind of a clip is the avatar's bind pose (rigs/Female_Adult_01 or Male_Adult_01, by the clip's prefix) for
rotations, the clip's own bone lengths for translations, and the rig's root height; the intermediate's rest
values are the clip's first frame, not a bind. Kept joints: the body, hands and feet with their end sites, and
of the head's children only the head end, the eyes and the jaw with their end sites; the Footsteps dummy and the
facial bones are left out. End sites hold their bind and carry no track.
"""

from __future__ import annotations

import json
import math
import struct
import sys
from pathlib import Path

FORMAT = 1
INDEX_FORMAT = 1
MAP_FORMAT = 1
HALF = 1.0 / math.sqrt(2.0)
STILL = 2e-5
MOVED = 5e-6
VARIANTS = {"static": 0, "xy": 1, "xyz": 2}
RIGS = {"f_": "Female_Adult_01", "m_": "Male_Adult_01"}
HEAD_KEEP = {"Bip01 HeadNub", "Bip01 REye", "Bip01 REyeNub", "Bip01 LEye", "Bip01 LEyeNub", "Bip01 MJaw", "Bip01 MJawNub"}
DROP = {"Bip01 Footsteps"}

MAP = [
    ("pelvis", ["Bip01 Pelvis"]),
    ("spine", ["Bip01 Spine", "Bip01 Spine1", "Bip01 Spine2"]),
    ("neck", ["Bip01 Neck"]),
    ("head", ["Bip01 Head"]),
    ("jaw", ["Bip01 MJaw"]),
    ("eye_l", ["Bip01 LEye"]),
    ("eye_r", ["Bip01 REye"]),
]
for side, s in (("l", "L"), ("r", "R")):
    MAP += [
        (f"clavicle_{side}", [f"Bip01 {s} Clavicle"]),
        (f"upperarm_{side}", [f"Bip01 {s} UpperArm"]),
        (f"lowerarm_{side}", [f"Bip01 {s} Forearm"]),
        (f"hand_{side}", [f"Bip01 {s} Hand"]),
    ]
    for k, finger in enumerate(("thumb", "index", "middle", "ring", "pinky")):
        MAP.append((f"{finger}_{side}", [f"Bip01 {s} Finger{k}", f"Bip01 {s} Finger{k}1", f"Bip01 {s} Finger{k}2"]))
for side, s in (("l", "L"), ("r", "R")):
    MAP += [
        (f"thigh_{side}", [f"Bip01 {s} Thigh"]),
        (f"shin_{side}", [f"Bip01 {s} Calf"]),
        (f"foot_{side}", [f"Bip01 {s} Foot"]),
        (f"toe_{side}", [f"Bip01 {s} Toe0"]),
    ]


class Out:
    def __init__(self, magic: bytes, fmt: int):
        self.parts = [magic, struct.pack("<I", fmt)]

    def raw(self, fmt: str, *v) -> None:
        self.parts.append(struct.pack("<" + fmt, *v))

    def str(self, s: str) -> None:
        b = s.encode("utf-8")
        self.raw("H", len(b))
        self.parts.append(b)

    def bytes(self) -> bytes:
        return b"".join(self.parts)


def f32(x: float) -> float:
    return struct.unpack("<f", struct.pack("<f", x))[0]


def normalised(q: list[float]) -> list[float]:
    n = math.sqrt(sum(c * c for c in q))
    return [c / n for c in q]


def angle(a: list[float], b: list[float]) -> float:
    d = abs(sum(x * y for x, y in zip(a, b)))
    return 2.0 * math.acos(min(1.0, d))


def pack_quat(q: list[float]) -> bytes:
    q = normalised(q)
    big = max(range(4), key=lambda i: (abs(q[i]), -i))
    sign = -1.0 if q[big] < 0.0 else 1.0
    bits = big << 45
    shift = 30
    for i, c in enumerate(q):
        if i == big:
            continue
        x = max(-1.0, min(1.0, c * sign / HALF))
        bits |= int(math.floor((x * 0.5 + 0.5) * 32767.0 + 0.5)) << shift
        shift -= 15
    return bits.to_bytes(8, "little")[:6]


def kept(names: list[str], parents: list[int]) -> list[int]:
    head = names.index("Bip01 Head")
    out = []
    for j, name in enumerate(names):
        if name in DROP:
            continue
        k, under = j, False
        while parents[k] >= 0:
            if parents[k] == head:
                under = True
                break
            k = parents[k]
        if under:
            top = k
            if names[top] not in HEAD_KEEP or (name not in HEAD_KEEP):
                continue
        out.append(j)
    return out


def clip_bytes(clip: dict, rig: dict) -> tuple[bytes, dict]:
    sk = clip["skeleton"]
    names, parents = sk["joint_names"], sk["parents"]
    keep = kept(names, parents)
    new = {old: i for i, old in enumerate(keep)}
    rig_sk = rig["skeleton"]
    rig_rot = dict(zip(rig_sk["joint_names"], rig_sk["rest_rotation_xyzw"]))
    rig_t = dict(zip(rig_sk["joint_names"], rig_sk["rest_translation_m"]))
    frames = clip["frame_count"]
    rotations = clip["rotations"]
    moved = {j: k for k, j in enumerate(clip["translated_joints"])}
    o = Out(b"F3CLIP\0\0", FORMAT)
    o.str(clip["name"])
    o.raw("f", float(clip["fps"]))
    o.raw("I", frames)
    o.raw("B", VARIANTS[clip["variant"]])
    o.raw("B", 0)
    o.raw("H", len(keep))
    bind_r = {}
    bind_t = {}
    for old in keep:
        name = names[old]
        p = parents[old]
        o.str(name)
        o.raw("h", new[p] if p >= 0 else -1)
        t = rig_t[name] if p < 0 else sk["rest_translation_m"][old]
        r = normalised(rig_rot.get(name, sk["rest_rotation_xyzw"][old]))
        bind_t[old], bind_r[old] = t, r
        o.raw("3f", *t)
        o.raw("4f", *r)
    tracks = []
    for old in keep:
        if names[old].endswith("Nub"):
            continue
        q = [rotations[f][old] for f in range(frames)]
        if all(angle(x, bind_r[old]) <= STILL for x in q):
            continue
        if all(angle(x, q[0]) <= STILL for x in q):
            tracks.append((new[old], 0, [q[0]]))
        else:
            tracks.append((new[old], 1, q))
    o.raw("H", len(tracks))
    for j, kind, qs in tracks:
        o.raw("H", j)
        o.raw("B", kind)
        o.parts.extend(pack_quat(x) for x in qs)
    moves = []
    for old in keep:
        if old not in moved:
            continue
        ts = [clip["translations"][f][moved[old]] for f in range(frames)]
        if parents[old] >= 0 and all(max(abs(a - b) for a, b in zip(t, bind_t[old])) <= MOVED for t in ts):
            continue
        moves.append((new[old], ts))
    o.raw("H", len(moves))
    for j, ts in moves:
        lo = [f32(min(t[a] for t in ts)) for a in range(3)]
        hi = [max(t[a] for t in ts) for a in range(3)]
        step = [f32(max((hi[a] - lo[a]) / 65535.0, 1e-9)) for a in range(3)]
        o.raw("H", j)
        o.raw("3f", *lo)
        o.raw("3f", *step)
        for t in ts:
            o.raw("3H", *(max(0, min(65535, int(math.floor((t[a] - lo[a]) / step[a] + 0.5)))) for a in range(3)))
    return o.bytes(), {"joints": len(keep), "rotation_tracks": len(tracks), "translation_tracks": len(moves)}


def file_name(name: str) -> str:
    return name.replace(" ", "_")


def map_bytes() -> bytes:
    o = Out(b"F3MAP\0\0\0", MAP_FORMAT)
    o.str("rocketbox")
    o.raw("H", len(MAP))
    for slot, joints in MAP:
        o.str(slot)
        o.raw("H", len(joints))
        for j in joints:
            o.str(j)
    return o.bytes()


def index_bytes(rows: list[dict]) -> bytes:
    cats: list[str] = []
    for r in rows:
        if r["category"] not in cats:
            cats.append(r["category"])
    o = Out(b"F3MIDX\0\0", INDEX_FORMAT)
    o.raw("H", len(cats))
    for c in cats:
        o.str(c)
    o.raw("I", len(rows))
    for r in rows:
        o.str(r["name"])
        o.str(r["path"])
        o.str("maps/rocketbox.f3map")
        o.raw("B", VARIANTS[r["variant"]])
        o.raw("H", cats.index(r["category"]))
        o.raw("B", 1 if r["sex"] == "female" else 2)
        o.raw("f", float(r["fps"]))
        o.raw("I", r["frames"])
        o.raw("f", float(r["duration_s"]))
    return o.bytes()


def convert(src: Path) -> tuple[dict[str, bytes], dict]:
    index = json.loads((src / "INDEX.json").read_text(encoding="utf-8"))
    if index.get("format") != "rocketbox-index-v1":
        raise SystemExit("INDEX.json is not rocketbox-index-v1")
    rigs = {}
    for prefix, rig in RIGS.items():
        data = json.loads((src / "rigs" / f"{rig}.json").read_text(encoding="utf-8"))
        if data.get("format") != "rocketbox-rig-v1":
            raise SystemExit(f"{rig} is not rocketbox-rig-v1")
        rigs[prefix] = data
    files: dict[str, bytes] = {}
    rows = []
    stats = {"clips": 0, "frames": 0, "variants": {}, "categories": {}, "seconds": 0.0}
    for row in index["clips"]:
        clip = json.loads((src / row["path"]).read_text(encoding="utf-8"))
        if clip.get("format") != "rocketbox-clip-v1" or clip["name"] != row["name"] or clip["variant"] != row["variant"]:
            raise SystemExit(f"{row['path']} does not match its INDEX row")
        if row["prefix"] not in RIGS:
            raise SystemExit(f"{row['name']}: no adult rig for prefix {row['prefix']}")
        data, _ = clip_bytes(clip, rigs[row["prefix"]])
        path = f"clips/{row['variant']}/{file_name(row['name'])}.f3clip"
        if path in files:
            raise SystemExit(f"two clips would be written to {path}")
        files[path] = data
        rows.append({**row, "path": path})
        stats["clips"] += 1
        stats["frames"] += row["frames"]
        stats["seconds"] += row["duration_s"]
        stats["variants"][row["variant"]] = stats["variants"].get(row["variant"], 0) + 1
        stats["categories"][row["category"]] = stats["categories"].get(row["category"], 0) + 1
    files["maps/rocketbox.f3map"] = map_bytes()
    files["index.f3midx"] = index_bytes(rows)
    stats["seconds"] = round(stats["seconds"], 3)
    stats["categories"] = dict(sorted(stats["categories"].items()))
    stats["variants"] = dict(sorted(stats["variants"].items()))
    return files, stats


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__.splitlines()[0])
        return 2
    files, stats = convert(Path(sys.argv[1]))
    out = Path(sys.argv[2])
    for name, data in files.items():
        path = out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    print(json.dumps(stats))
    return 0


if __name__ == "__main__":
    sys.exit(main())
