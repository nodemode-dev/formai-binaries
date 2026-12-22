#!/usr/bin/env python3
"""Read the pose assets of Blender Studio's Ellie Pose Library into neutral.json.

    python -I form3d-poses/convert.py ellie-pose-library-v2.0.0.zip [--check]

A one-off, offline step: it needs Python 3.11 and the bpy 5.0.1 wheel in a scratch
environment. bpy is a conversion tool only; nothing of it, and nothing of the
upstream .blend, is in the pack. The zip must have the SHA-256 library.json pins.
Scripts inside the .blend are never run (every driver of the rig is a simple
expression Blender evaluates without them).

For each pose asset the rig is put at rest, the asset's keys are set on the
controls, and the rig is evaluated through its constraints and drivers; what is
read is the resulting deform bones, never the control values. Only turns and
fractions are kept:

  joints   the neutral skeleton: name, parent, slot, and the direction from the
           parent joint at rest as a unit vector (a T-pose). No lengths: the source
           character's proportions are not written, a body's own lengths are used.
  poses    id, name, category, tags, the upstream asset's name, the authored side,
           the joints covered, and per covered joint its rotation from rest in the
           world frame (x, y, z, w). A full pose adds the pelvis's offset from the
           midpoint of the ankles and each ankle's height, in leg lengths.
  face     per face landmark its move from rest in the head's frame as a fraction of
           a rest distance of the same region (SCALES), the jaw's turn and the gaze
           in degrees.

Axes: Y up, Z forward, X to the character's left.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import sys
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
FORMAT = 1
RIG = "RIG-Ellie"

POSES = [
    ("Ellie full angry", "full_angry", "Angry", "full"),
    ("Ellie full cheerful", "full_cheerful", "Cheerful", "full"),
    ("Ellie full relaxed", "full_relaxed", "Relaxed", "full"),
    ("Ellie full scared", "full_scared", "Scared", "full"),
    ("Ellie full waving", "full_waving", "Waving", "full"),
    ("Ellie hand fist", "hand_fist", "Fist", "hands"),
    ("Ellie hand fist2", "hand_fist_2", "Fist 2", "hands"),
    ("Ellie hand narrow", "hand_narrow", "Narrow", "hands"),
    ("Ellie hand relax", "hand_relaxed", "Relaxed", "hands"),
    ("Ellie hands relax2", "hand_relaxed_2", "Relaxed 2", "hands"),
    ("Ellie hand spread", "hand_spread", "Spread", "hands"),
    ("Ellie hands claw", "hand_claw", "Claw", "hands"),
    ("Ellie eyemask angry", "eyes_angry", "Angry", "eyes"),
    ("Ellie eyemask closed", "eyes_closed", "Closed", "eyes"),
    ("Ellie eyemask concerned", "eyes_concerned", "Concerned", "eyes"),
    ("Ellie eyemask content", "eyes_content", "Content", "eyes"),
    ("Ellie eyemask relaxed", "eyes_relaxed", "Relaxed", "eyes"),
    ("Ellie eymask scared", "eyes_scared", "Scared", "eyes"),
    ("Ellie eyemask squint", "eyes_squint", "Squint", "eyes"),
    ("Ellie face annoyed", "face_annoyed", "Annoyed", "face"),
    ("Ellie face awkward", "face_awkward", "Awkward", "face"),
    ("Ellie face default", "face_default", "Default", "face"),
    ("Ellie face excited", "face_excited", "Excited", "face"),
    ("Ellie face scared", "face_scared", "Scared", "face"),
    ("Ellie face scared2", "face_scared_2", "Scared 2", "face"),
    ("Ellie face squint", "face_squint", "Squint", "face"),
    ("Ellie face suspicious", "face_suspicious", "Suspicious", "face"),
    ("Ellie face wissle", "face_whistle", "Whistle", "face"),
    ("Ellie Mouth Aa", "mouth_aa", "Aa", "mouth"),
    ("Ellie mouth Ee", "mouth_ee", "Ee", "mouth"),
    ("Ellie mouth Eh", "mouth_eh", "Eh", "mouth"),
    ("Ellie mouth Oo", "mouth_oo", "Oo", "mouth"),
    ("Ellie mouth Uu", "mouth_uu", "Uu", "mouth"),
    ("Ellie mouth smileclosed", "mouth_smile_closed", "Smile, closed", "mouth"),
    ("Ellie mouth smileclosed2", "mouth_smile_closed_2", "Smile, closed 2", "mouth"),
    ("Ellie mouth smileopen", "mouth_smile_open", "Smile, open", "mouth"),
    ("Ellie mouth squeeze", "mouth_squeeze", "Squeeze", "mouth"),
]
SKIPPED = {"Ellie ponytail default": "hair of the source character, which the pack does not carry"}

BODY = [
    ("pelvis", None, "pelvis", "DEF-Hip_Center", None),
    ("spine_1", "pelvis", "spine", "DEF-Spine", "DEF-Belly"),
    ("spine_2", "spine_1", "spine", "DEF-Belly", "DEF-Chest"),
    ("spine_3", "spine_2", "spine", "DEF-Chest", "DEF-Neck"),
    ("neck", "spine_3", "neck", "DEF-Neck", "DEF-Head"),
    ("head", "neck", "head", "DEF-Head", None),
]
SIDE = [
    ("clavicle", "spine_3", "clavicle", "DEF-Shoulder", "DEF-Shoulder", "DEF-UpperArm1"),
    ("upperarm", "clavicle", "upperarm", "DEF-UpperArm1", "DEF-UpperArm2", "DEF-Forearm1"),
    ("lowerarm", "upperarm", "lowerarm", "DEF-Forearm1", "DEF-Forearm2", "DEF-Wrist"),
    ("hand", "lowerarm", "hand", "DEF-Wrist", "DEF-Wrist", None),
    ("thigh", "pelvis", "thigh", "DEF-Thigh1", "DEF-Thigh2", "DEF-Knee1"),
    ("shin", "thigh", "shin", "DEF-Knee1", "DEF-Knee1", "DEF-Foot"),
    ("foot", "shin", "foot", "DEF-Foot", "DEF-Foot", "DEF-Toes"),
    ("toe", "foot", "toe", "DEF-Toes", "DEF-Toes", None),
]
FINGERS = [("thumb", "Thumb"), ("index", "Index"), ("middle", "Middle"), ("ring", "Ring"), ("pinky", "Pinky")]

LANDMARKS = {
    "brow_inner": ("DEF-Eyebrow1", "head", "brow"),
    "brow_mid": ("DEF-Eyebrow3", "head", "brow"),
    "brow_outer": ("DEF-Eyebrow5", "head", "brow"),
    "lid_upper": ("DEF-Eyelid_Upper3", "head", "lid"),
    "lid_lower": ("DEF-Eyelid_Lower3", "head", "lid"),
    "cheek": ("DEF-Cheek2_2", "head", "mouth"),
    "nostril": ("DEF-Nostril", "head", "mouth"),
    "mouth_corner": ("DEF-Lip_Corner", "head", "mouth"),
    "lip_upper_side": ("DEF-Lip_Top2", "head", "mouth"),
    "lip_lower_side": ("DEF-Lip_Bottom1", "head", "mouth"),
}
CENTRE = {
    "lip_upper": ("DEF-Lip_Top1.L", "head", "mouth"),
    "lip_lower": ("DEF-Lip_Bottom1.L", "tail", "mouth"),
    "chin": ("DEF-Chin", "head", "mouth"),
}
SCALES = "brow: the rest gap between the middle of the brow and the upper lid; lid: the rest opening between the lids; mouth: half the rest width of the mouth"


def spec() -> dict:
    return json.loads((HERE / "library.json").read_text(encoding="utf-8"))


def blend_from(path: Path, folder: Path) -> Path:
    data = path.read_bytes()
    pins = spec()["source"]
    if hashlib.sha256(data).hexdigest() != pins["zip"]["sha256"]:
        raise SystemExit(f"{path}: its SHA-256 is not the one library.json pins")
    with zipfile.ZipFile(path) as z:
        blend = z.read(pins["blend"]["path"])
    if hashlib.sha256(blend).hexdigest() != pins["blend"]["sha256"]:
        raise SystemExit("the .blend inside the zip is not the one library.json pins")
    out = folder / "library.blend"
    out.write_bytes(blend)
    return out


class Rig:
    def __init__(self, bpy, blend: Path):
        from mathutils import Matrix, Quaternion, Vector

        self.bpy, self.Quaternion, self.Vector = bpy, Quaternion, Vector
        self.turn = Matrix(((1, 0, 0), (0, 0, 1), (0, -1, 0)))
        bpy.ops.wm.open_mainfile(filepath=str(blend), use_scripts=False)
        self.ob = bpy.data.objects[RIG]
        self.ob.animation_data.action = None
        for child in bpy.context.view_layer.layer_collection.children:
            child.exclude = True
        bpy.context.scene.collection.objects.link(self.ob)
        for blk in [*bpy.data.objects, *bpy.data.shape_keys]:
            for d in blk.animation_data.drivers if blk.animation_data else ():
                if d.driver.type == "SCRIPTED" and not d.driver.is_simple_expression:
                    raise SystemExit(f"{blk.name}: a driver needs a script; it would not be evaluated")
        self.driven = {d.data_path for d in self.ob.animation_data.drivers}
        self.saved = {(b.name, k): b[k] for b in self.ob.pose.bones for k in b.keys() if isinstance(b[k], (int, float))}

    def rest(self) -> None:
        for b in self.ob.pose.bones:
            b.location, b.rotation_euler, b.scale = (0, 0, 0), (0, 0, 0), (1, 1, 1)
            for name in ("curveinx", "curveinz", "curveoutx", "curveoutz", "rollin", "rollout", "easein", "easeout"):
                setattr(b, "bbone_" + name, 0.0)
            b.bbone_scalein = b.bbone_scaleout = (1, 1, 1)
        for (bone, key), v in self.saved.items():
            if f'pose.bones["{bone}"]["{key}"]' not in self.driven:
                self.ob.pose.bones[bone][key] = v

    def apply(self, action) -> None:
        bones = self.ob.pose.bones
        curves = [f for layer in action.layers for strip in layer.strips for bag in strip.channelbags for f in bag.fcurves]
        for f in curves:
            values = [k.co[1] for k in f.keyframe_points]
            if max(values) - min(values) > 1e-6:
                raise SystemExit(f"{action.name}: {f.data_path} moves; a pose asset holds one pose")
            m = re.fullmatch(r'pose\.bones\["([^"]+)"\](?:\["([^"]+)"\]|\.(\w+))', f.data_path)
            if not m or m[1] not in bones:
                raise SystemExit(f"{action.name}: {f.data_path} is not on the rig")
            if f.data_path in self.driven:
                continue
            bone = bones[m[1]]
            if m[2]:
                bone[m[2]] = round(values[0]) if isinstance(bone[m[2]], int) else values[0]
                continue
            cur = getattr(bone, m[3])
            if hasattr(cur, "__len__"):
                cur[f.array_index] = values[0]
            else:
                setattr(bone, m[3], values[0])

    def update(self) -> None:
        for _ in range(3):
            self.ob.update_tag()
            self.bpy.context.view_layer.update()

    def axes(self, v):
        return self.turn @ v

    def point(self, bone: str, end: str = "head"):
        return self.axes(getattr(self.ob.pose.bones[bone], end).copy())

    def rest_point(self, bone: str, end: str = "head"):
        return self.axes(getattr(self.ob.data.bones[bone], end + "_local").copy())

    def world(self, bone: str):
        """The bone's turn from its rest, in the pack's world axes."""
        q = self.ob.pose.bones[bone].matrix.to_quaternion() @ self.ob.data.bones[bone].matrix_local.to_quaternion().inverted()
        return (self.turn @ q.to_matrix() @ self.turn.transposed()).to_quaternion().normalized()


def aimed(rig: Rig, q, a: str, b: str):
    """`q` with its swing corrected so the rest direction from joint a to joint b lands on the posed one, which the
    stretch and bend helpers between them can leave a little off."""
    want = (rig.point(b) - rig.point(a)).normalized()
    have = q @ (rig.rest_point(b) - rig.rest_point(a)).normalized()
    return (have.rotation_difference(want) @ q).normalized()


def skeleton(rig: Rig) -> list[dict]:
    rows = []
    at = {}

    def add(name, parent, slot, point):
        d = None if parent is None else (point - at[parent]).normalized()
        at[name] = point
        rows.append({"name": name, "parent": parent, "slot": slot, "direction": None if d is None else [round(x, 4) + 0.0 for x in d]})

    hips = (rig.rest_point("DEF-Thigh1.L") + rig.rest_point("DEF-Thigh1.R")) * 0.5
    add("pelvis", None, "pelvis", hips)
    for name, parent, slot, bone, _ in BODY[1:]:
        add(name, parent, slot, rig.rest_point(bone))
    for s in ("L", "R"):
        side = "_" + s.lower()
        for name, parent, slot, bone, _, _ in SIDE:
            up = parent if parent in ("spine_3", "pelvis") else parent + side
            add(name + side, up, slot + side, rig.rest_point(f"{bone}.{s}"))
        for finger, bone in FINGERS:
            for k in (1, 2, 3):
                add(f"{finger}_{k}{side}", ("hand" if k == 1 else f"{finger}_{k - 1}") + side, finger + side, rig.rest_point(f"DEF-Finger_{bone}{k}.{s}"))
            add(f"{finger}_end{side}", f"{finger}_3{side}", None, rig.rest_point(f"DEF-Finger_{bone}3.{s}", "tail"))
        add(f"toe_end{side}", f"toe{side}", None, rig.rest_point(f"DEF-Toes.{s}", "tail"))
    add("head_end", "head", None, rig.rest_point("DEF-Head_Top", "tail"))
    return rows


def rotations(rig: Rig) -> dict:
    out = {}
    out["pelvis"] = rig.world("DEF-Hip_Center")
    for name, _, _, bone, end in BODY[1:]:
        q = rig.world(bone)
        out[name] = aimed(rig, q, bone, end) if end else q
    for s in ("L", "R"):
        side = "_" + s.lower()
        for name, _, _, a, twist, end in SIDE:
            q = rig.world(f"{twist}.{s}")
            out[name + side] = aimed(rig, q, f"{a}.{s}", f"{end}.{s}") if end else q
        for finger, bone in FINGERS:
            for k in (1, 2, 3):
                out[f"{finger}_{k}{side}"] = rig.world(f"DEF-Finger_{bone}{k}.{s}")
    return out


def quat(q) -> list[float]:
    if q.w < 0:
        q = -q
    return [round(x, 5) + 0.0 for x in (q.x, q.y, q.z, q.w)]


def root(rig: Rig) -> dict:
    ankles = [rig.point(f"DEF-Foot.{s}") for s in "LR"]
    rest = [rig.rest_point(f"DEF-Foot.{s}") for s in "LR"]
    hips = (rig.point("DEF-Thigh1.L") + rig.point("DEF-Thigh1.R")) * 0.5
    rest_hips = (rig.rest_point("DEF-Thigh1.L") + rig.rest_point("DEF-Thigh1.R")) * 0.5
    leg = rest_hips.y - (rest[0].y + rest[1].y) * 0.5
    mid = (ankles[0] + ankles[1]) * 0.5
    level = (rest[0].y + rest[1].y) * 0.5
    return {
        "pelvis": [round(x, 4) + 0.0 for x in ((hips.x - mid.x) / leg, (hips.y - level) / leg, (hips.z - mid.z) / leg)],
        "ankles": [round((a.y - r.y) / leg, 4) + 0.0 for a, r in zip(ankles, rest)],
    }


def face(rig: Rig, neutral: dict | None) -> tuple[dict, dict]:
    head = rig.world("DEF-Head_Top")
    origin = rig.point("DEF-Head_Top")
    local = lambda p: head.inverted() @ (p - origin)
    pts = {}
    for name, (bone, end, region) in LANDMARKS.items():
        for s in "LR":
            pts[f"{name}_{s.lower()}"] = (local(rig.point(f"{bone}.{s}", end)), region, s)
    for name, (bone, end, region) in CENTRE.items():
        pts[name] = (local(rig.point(bone, end)), region, "C")
    if neutral is None:
        p = {k: v[0] for k, v in pts.items()}
        scale = {
            "brow": sum(p[f"brow_mid_{s}"].y - p[f"lid_upper_{s}"].y for s in "lr") / 2,
            "lid": sum(p[f"lid_upper_{s}"].y - p[f"lid_lower_{s}"].y for s in "lr") / 2,
            "mouth": (p["mouth_corner_l"].x - p["mouth_corner_r"].x) / 2,
        }
        return {"points": p, "scale": scale}, {}
    moves = {k: [round(x / neutral["scale"][region], 4) + 0.0 for x in p - neutral["points"][k]] for k, (p, region, _) in pts.items()}
    jaw = (head.inverted() @ rig.world("DEF-Jaw")).to_euler("XYZ")
    gaze = []
    for s in "LR":
        d = (head.inverted() @ rig.world(f"DEF-Eye.{s}")) @ rig.Vector((0.0, 0.0, 1.0))
        gaze.append([round(math.degrees(math.atan2(d.x, d.z)), 2) + 0.0, round(math.degrees(math.asin(max(-1.0, min(1.0, d.y)))), 2) + 0.0])
    return neutral, {"moves": moves, "jaw": [round(math.degrees(x), 2) + 0.0 for x in jaw], "gaze": gaze}


def convert(blend: Path) -> dict:
    import bpy

    rig = Rig(bpy, blend)
    assets = {a.name: a for a in bpy.data.actions if a.asset_data}
    unknown = set(assets) - {p[0] for p in POSES} - set(SKIPPED)
    if unknown:
        raise SystemExit("pose assets this converter does not know: " + ", ".join(sorted(unknown)))
    rig.rest()
    rig.update()
    neutral, _ = face(rig, None)
    joints = skeleton(rig)
    turning = [j["name"] for j in joints if j["slot"]]
    fingers = [n for n in turning if n.split("_")[0] in {f[0] for f in FINGERS} and n.endswith("_l")]
    out = []
    for asset, ident, name, category in POSES:
        rig.rest()
        rig.apply(assets[asset])
        rig.update()
        row = {"id": ident, "name": name, "category": category, "tags": sorted(t.name for t in assets[asset].asset_data.tags), "asset": asset}
        if category == "full":
            covered = turning
            row["side"] = "both"
        elif category == "hands":
            covered = fingers
            row["side"] = "left"
        else:
            covered = []
            row["side"] = "both"
        if covered:
            q = rotations(rig)
            row["joints"] = {n: quat(q[n]) for n in covered}
        if category == "full":
            row["root"] = root(rig)
        if category != "hands":
            row["face"] = face(rig, neutral)[1]
        out.append(row)
    return {"format": FORMAT, "library": "ellie-pose-library", "credit": spec()["credit"]["line"], "axes": "Y up, Z forward, X to the character's left", "face_scales": SCALES, "skeleton": joints, "poses": out}


def text(data: dict) -> str:
    head = {k: v for k, v in data.items() if k not in ("skeleton", "poses")}
    lines = ["{"]
    lines += [f"  {json.dumps(k)}: {json.dumps(v)}," for k, v in head.items()]
    for key in ("skeleton", "poses"):
        rows = data[key]
        lines.append(f"  {json.dumps(key)}: [")
        lines += ["    " + json.dumps(r) + ("," if i + 1 < len(rows) else "") for i, r in enumerate(rows)]
        lines.append("  ]" + ("," if key == "skeleton" else ""))
    return "\n".join([*lines, "}"]) + "\n"


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("zip", type=Path)
    p.add_argument("--check", action="store_true")
    a = p.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        made = text(convert(blend_from(a.zip, Path(folder))))
    path = HERE / "neutral.json"
    if a.check:
        if path.read_text(encoding="utf-8") != made:
            raise SystemExit("neutral.json is not what this .blend converts to")
        print("neutral.json matches")
        return 0
    path.write_text(made, encoding="utf-8")
    print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
