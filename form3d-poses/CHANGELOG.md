# form3d-poses changes

## v0.1.0 · 2026-12-21

- The first pose library for form3d's `frg-pose` (form3d 0.17.0), format 1, adapted from Blender Studio's Ellie Pose Library v2.0.0 (CC-BY): 5 full-body, 7 hand, 9 face, 7 eye and 9 mouth poses. Poses only: nothing of the character's mesh, textures or proportions.
- `poses.json`: rotations for the MHR and MPFB2 bodies and the realistic and stylized form3d-basemeshes bodies within their joint limits, face control values with their residuals, the feet each full pose plants, the credit line for About panels.
- `neutral.json`: the poses on a T-pose skeleton of directions without lengths, for `frg_motion::bake_poses` onto other skeletons.
- Left out: "Ellie ponytail default" (hair only). Sixteen faces were adjusted by eye after the fit (`reviewed` in `library.json`).
- `convert.py` (offline, bpy), `bake/` (offline, form3d's crates), `pack.py` (rebuilds the archive from the committed text), and the `form3d-poses` workflow.
