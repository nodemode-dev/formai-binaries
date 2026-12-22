# form3d-basemeshes changes

## v0.1.0 · 2026-12-21

- The first base mesh pack for form3d's `frg-basemesh` (form3d 0.17.0), F3BASE format 1: Blender Studio's Human Base Meshes 1.4.1 (CC0 1.0), all 25 assets.
- Bodies, all adult, at their authored heights: realistic female (1.64 m) and male (1.69 m) with three levels of multiresolution detail, stylized female (1.62 m) and male (1.80 m), and four bodies built from primitives.
- Whom an entry depicts is in the index: `adult` on bodies and heads, `child` on the two kid shape keys of the generic head, which stand as heads on their own.
- Heads (for sculpting, for animation, stylized, planar, primitive, and a generic topology with nine shape keys), hands, feet, eyes, teeth and gums, skulls, and a skeleton of 135 bones.
- Every entry as its authored quad cage with texture coordinates, face sets, creases and shape keys, and its finest level where it has one (3.4 million quads in all).
- Joints (the skeleton names FormRig uses, fingers included) and `frg-rig` marker positions for the realistic and stylized bodies, given by cage vertices, so they follow a sculpt.
- Skin weights for the same four bodies (`bake/`), so `frg-basemesh` gives them rigged and ready to pose at any level.
- `export/`: a GLB and an OBJ of every entry's cage. `thumbnails/`: the bundle's own.
- `convert.py` (Blender's Python module as an offline tool), `joints.json`, `pack.py` (checks the converted data against `basemeshes.json`, packs reproducibly, writes the record; `--check`, `--check --text-only`, `--verify`), `NOTICE.md`, the CC0 text, and the `form3d-basemeshes` workflow that checks pull requests and publishes the tag from a checked draft.
