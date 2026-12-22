#!/usr/bin/env python3
"""Make form3d-ellie's files from the owner's conversion of Ellie.

    python -I form3d-ellie/build.py ellie_GLB_glTF.zip OUT [--no-thumbnail]

A one-off, offline step: Python 3.11 with the bpy 5.0.1 wheel and numpy in a scratch
environment (bpy gives the ray casts and the thumbnail render; nothing of it ships).
The zip must have the SHA-256 ellie.json pins. For each character it writes
OUT/characters/<id>.glb: the input file with the bodysuit added to the body mesh
(dress.py, bodysuit.py), the skin under it cut away and its materials drawn solid
where their texture is; every other buffer is carried byte for byte. Then
OUT/thumbnail.png and OUT/index.json, whose clips, parts, counts and height are read
back from the files written.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
CATEGORIES = {"full": "full", "hand": "hands", "hands": "hands", "eyemask": "eyes", "eymask": "eyes", "face": "face", "mouth": "mouth", "ponytail": "hair"}


def clip_row(anim, g) -> dict:
    ends = [float(g.acc(s["input"])[-1, 0]) for s in anim["samplers"]]
    name = anim["name"]
    if name == "Idle":
        return {"name": name, "category": "idle", "loop": True, "seconds": round(max(ends), 4), "frames": round(max(ends) * 24) + 1}
    return {"name": name, "category": CATEGORIES[name.split()[1].lower()], "loop": False, "seconds": round(max(ends), 4), "frames": round(max(ends) * 24) + 1}


def bone_map(spec: dict, names: set[str]) -> dict:
    out = {}
    for slot, bones in spec["bone_map"].items():
        for side in ("L", "R") if "*" in slot else ("",):
            out[slot.replace("*", side.lower())] = [b.replace("*", side) for b in bones]
    missing = [b for v in out.values() for b in v if b not in names]
    if missing:
        raise SystemExit("bones the rig lacks: " + ", ".join(missing))
    return out


def followers(slots: dict, names: set[str]) -> dict:
    """The rest of a bone the rig cuts in segments side by side: each turns with the first segment, which the map names."""
    out = {}
    for b in (b for v in slots.values() for b in v if b.endswith("_seg1")):
        out |= {n: b for n in sorted(names) if n != b and n.startswith(b[:-1])}
    return out


def index(spec: dict, out: Path) -> dict:
    from glb import G

    rows = []
    for c in spec["source"]["characters"]:
        g = G(out / "characters" / f"{c['id']}.glb")
        points = {}
        for name, _, p, _ in g.meshes(*g.state([], 0)):
            points.setdefault(name, []).append(p)
        low = min(p[:, 1].min() for v in points.values() for p in v)
        head = max(p[:, 1].max() for p in points["Ellie_head"])
        top = max(p[:, 1].max() for v in points.values() for p in v)
        skin = g.j["skins"][0]
        garment = {p: x for x in spec["garments"] for p in x["parts"]}
        parts = []
        for m in g.j["meshes"]:
            n = m["name"]
            kind = "garment" if n in garment else "body" if n == "Ellie_body" else "hair" if n in spec["hair"] else "head"
            row = {"name": n, "kind": kind, "triangles": sum(g.j["accessors"][p["indices"]]["count"] // 3 for p in m["primitives"]), "morphs": len(m["primitives"][0].get("targets", [])), "materials": [g.j["materials"][p["material"]]["name"] for p in m["primitives"]]}
            if kind == "garment":
                row["garment"] = garment[n]["id"]
            if kind == "body":
                row["surfaces"] = [{"name": "skin", "material": "ellie.skin.001"}, {"name": "bodysuit", "material": "ellie.bodysuit", "colour": [0.33, 0.33, 0.34], "covers": ["neck to upper thigh", "short sleeves"]}]
            parts.append(row)
        bones = {g.nodes[j]["name"] for j in skin["joints"]}
        rows.append({
            "id": c["id"], "name": c["name"], "file": f"characters/{c['id']}.glb",
            "height_m": {"to_top_of_head": round(float(head - low), 3), "with_hair_and_boots": round(float(top - low), 3)},
            "units": "metres, Y up, facing +Z, standing on y = 0 in a T-pose",
            "bones": len(skin["joints"]), "max_influences": 4, "bone_map": bone_map(spec, bones), "followers": followers(bone_map(spec, bones), bones),
            "parts": parts, "clips": [clip_row(a, g) for a in g.j["animations"]],
            "textures": len(g.j["images"]), "largest_texture": 2048,
        })
    return {
        "format": spec["format"], "version": spec["version"], "name": spec["name"], "credit": spec["credit"], "licence": spec["credit"]["licence"],
        "shape_sliders": False, "depicts": "minor", "thumbnail": "thumbnail.png",
        "clip_note": "24 frames a second; a pose clip holds one pose and touches only what it poses, so return to the default pose before playing one alone, or layer it",
        "garments": spec["garments"], "characters": rows,
    }


def thumbnail(glb: Path, out: Path) -> None:
    import math

    import bpy
    from mathutils import Vector

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(glb))
    scene = bpy.context.scene
    scene.render.fps = 24
    scene.render.engine, scene.cycles.samples, scene.cycles.seed = "CYCLES", 96, 0
    scene.cycles.use_denoising = False
    scene.view_settings.view_transform = "Standard"
    world = bpy.data.worlds.new("w")
    scene.world = world
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.75, 0.78, 0.82, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.6
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.data.angle, sun.rotation_euler = 2.5, 0.3, (0.8, 0.2, 0.6)
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    for o in (sun, camera):
        scene.collection.objects.link(o)
    scene.camera = camera
    for block in [*bpy.data.objects, *bpy.data.shape_keys]:
        if block.animation_data:
            block.animation_data.action = None
            for t in block.animation_data.nla_tracks:
                t.mute = t.name != "Ellie full relaxed"
    for o in bpy.data.objects:
        if o.type == "MESH":
            o.hide_render = not o.name.startswith("Ellie")
    scene.frame_set(11)
    target, yaw = Vector((-0.02, 0, 0.70)), math.radians(18)
    camera.location = target + Vector((math.sin(yaw), -math.cos(yaw), 0.05)) * 3.2
    camera.rotation_euler = (target - camera.location).to_track_quat("-Z", "Y").to_euler()
    camera.data.angle = math.radians(28)
    scene.render.resolution_x, scene.render.resolution_y = 512, 640
    scene.render.filepath = str(out)
    bpy.ops.render.render(write_still=True)


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("zip", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--no-thumbnail", action="store_true")
    a = p.parse_args()
    spec = json.loads((HERE / "ellie.json").read_text(encoding="utf-8"))
    if hashlib.sha256(a.zip.read_bytes()).hexdigest() != spec["source"]["zip"]["sha256"]:
        raise SystemExit(f"{a.zip}: its SHA-256 is not the one ellie.json pins")
    import dress

    (a.out / "characters").mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder, zipfile.ZipFile(a.zip) as z:
        for c in spec["source"]["characters"]:
            src = Path(folder) / f"{c['id']}.glb"
            src.write_bytes(z.read(c["file"]))
            dress.write(src, a.out / "characters" / src.name)
    (a.out / "index.json").write_text(json.dumps(index(spec, a.out), indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    if not a.no_thumbnail:
        thumbnail(a.out / "characters" / "ellie.glb", a.out / "thumbnail.png")
    print(f"wrote {a.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
