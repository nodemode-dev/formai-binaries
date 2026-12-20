# form3d-bodies changes

## v0.2.0 · 2026-12-20

- `bodies/mpfb2.f3body` gains the 264 MPFB2 face targets (CC0): cheek, chin, ears, eyebrows, eyes, forehead, head shape and scale (the four whole-head moves left out), mouth and nose, each its own shape component in the group `face` with its folder as `region`. form3d's `frg-facesolve` (form3d 0.4.0) solves marker sculpts over them; `frg-measure` uses the three head scale pairs for the head girth. The body, rig, weights and every earlier component are unchanged, so a 0.1.0 shape evaluates the same.
- F3BODY stays format 1: the face targets are ordinary components, which frg-body 0.3.0 already reads (it ignores the new `region` key).
- `bodies/mhr-lod1.f3body` is unchanged (the same bytes as 0.1.0).
- `bodies.json` lists the 264 target files with their SHA-256 at MPFB2 commit 2323214.

## v0.1.0 · 2026-12-20

- The first body data pack for form3d's `frg-body` (form3d 0.3.0), F3BODY format 1.
- `bodies/mhr-lod1.f3body`: the Momentum Human Rig v1.2.2 at LOD 1 (Apache-2.0, Meta): base mesh and texture coordinates, 127 joints with their rest frames, skin weights, 45 identity and 72 expression shapes, the parameter transform of the 204 model parameters, the pose corrective network, a joint regressor and the crown set.
- `bodies/mpfb2.f3body`: the MPFB2 hm08 base mesh (CC0) with the 53-joint game engine rig placed by its joint cubes, its skin weights, 8 gender and age corners (the three ancestry targets averaged), the 72 universal gender, age, muscle and weight corners, and 17 signed regional controls (shoulders, bust, underbust, waist, hips, V shape, belly, buttocks, upper arm and forearm length, upper arm girth, thigh and shin length, thigh and calf girth, neck length and girth).
- `convert.py` (standard-library Python, its own `.npy` reader that never unpickles), `pack.py` (fetches and checks every upstream file against `bodies.json`, converts, packs reproducibly, writes the record; `--check`), `NOTICE.md` with the MHR change list and the MPFB2 credit, the upstream licence files, and the `form3d-bodies` workflow that checks pull requests and publishes the tag.
