# form3d-gnm changes

## v0.1.0 · 2026-12-21

- The first GNM data pack for form3d's `frg-gnm` (form3d 0.17.0), F3GNM format 1.
- `gnm/gnm-head.f3gnm`: Google's GNM Head v4.0 (Apache-2.0): 17,821 vertices, 17,662 quads with texture coordinates, 4 joints, 253 identity and 383 expression components, skinning weights, the joint regressor, 6 mesh components, 46 vertex groups, mirror indices, the head_sparse_68 landmarks and the identity and expression sampler decoders.
- `gnm/gnm-openxr-head.f3gnm`: the OpenXR variant: the same mesh and joints, 126 identity components and the 68 OpenXR-named expressions.
- Every float is the published float32 (no quantization); bases sparse by vertex runs; triangles derived from the quads; GNM's pose corrective regressor (all zero in v4.0) not carried.
- `convert.py` (standard-library Python, its own `.npy` reader that never unpickles), `pack.py` (fetches the weights from the pinned Hugging Face revision and the landmarks, decoders and licence from the pinned GNM commit, checks every SHA-256, converts, packs reproducibly, writes the record; `--check`), `NOTICE.md` with Google's attribution and the change list, the GNM licence file, and the `form3d-gnm` workflow that checks pull requests and publishes the tag.
