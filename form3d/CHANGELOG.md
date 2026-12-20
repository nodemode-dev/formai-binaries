# form3d changes

## v0.1.0 · 2026-12-20

- FormRig's `frg-core`, `frg-drive`, `frg-skin`, `frg-weights`, `frg-control`, `frg-face`, `frg-facefit` and `frg-morph`, with `frg-anim`, `frg-analyze` and `frg-rig`, which they need, copied unchanged from FormRig ed87c64 (crate version 0.17.1) as one Cargo workspace. No behaviour change: the sources, the face template and the crates.io versions are FormRig's.
- The workspace builds on its own with FormRig's toolchain (Rust 1.99.1), for the host and for `wasm32-unknown-unknown`.
- `pack.py` packs the committed tree into `form3d-<version>.tar` with its record and `SHA256SUMS`, refusing a build script, C or C++ source, an include or path that leaves the folder and a dependency with no licence row; `--check` compares a fresh pack with the committed record.
- The `form3d` workflow checks the workspace and the record on pull requests and publishes the tag `form3d-<version>`.
- `NOTICE.md` and `THIRD-PARTY-NOTICES.txt` carry the ICT-FaceKit Light notice and change list for `ict_face.bin` and the licences of the crates.io dependencies; `CLAUDE.md` carries FormRig's deformer patent guardrails.
