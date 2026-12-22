# form3d-basemeshes changes

## v0.1.1 · 2026-12-22

Replaces 0.1.0, which was never released and is not to be tagged. The format is the same (F3BASE 1), and form3d 0.17.0 or later reads it.

- The stylized female ships only dressed. `body-female-stylized` and `body-female-primitive-stylized` have a plain fitted base layer from the neck base to mid thigh, with short sleeves, as the body's own surface at every level: the same faces and vertex numbers, the same joints and skin weights, its own face set. The shape the bundle has there is in no file of the pack.
- In the GLB the layer is a second material, an opaque neutral grey; in the OBJ a group with its own material and an `.mtl`. The thumbnails of both bodies are drawn by `convert.py`.
- The primitive body's two breast volumes are small balls inside the chest, named `chest_front_l` and `chest_front_r`.
- `index.json`: `base_layer`, `base_layer_parts` and `base_layer_color`; `depicts` is `young-looking` on these two bodies and `child` on `head-stylized`.
- Fixed: mirrored parts with two levels (the right limbs, shoulders and digits of the primitive bodies, and the primitive head's right side) had vertices of their finest level swapped inside each cage face, so the surface looked pitted. Left and right are now mirror images. The cages were right.
- `pack.py` refuses a body that is not marked adult without a base layer, and the stylized female without her mark; the record says whom each entry depicts.
- `convert.py` takes less memory: it switches off the modifiers of the objects it is not reading.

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
