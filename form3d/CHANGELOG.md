# form3d changes

## v0.3.0 · 2026-12-20

- Browser builds: `frg_skin::bind` (auto weights) and `frg-facefit`'s fits no longer panic on `wasm32-unknown-unknown`. Time and worker threads go through a new seam, `frg_core::host` (`Clock`, `workers`, `run`); on native targets these are the same calls as before, so results, thread counts and reports are unchanged; in a browser build the clock reads 0.0 seconds and the work runs on the calling thread. No deformer code changed.
- New crate `frg-body` (0.3.0), the parametric body: reads the MHR and MPFB2 bodies from the bytes of a form3d-bodies F3BODY file (format 1) and evaluates a body from shape parameters and a pose: shape blend, skeleton from shape, MHR's parameter transform and pose corrective network, seven named presets (a, t, relaxed, contrapposto, stride, squat, reach) with width-driven arm and leg abduction, linear blend skinning through `frg-drive`, normals, the exact height pin, grounding and two-sole planting. It also gives a seam-split render mesh and a rigged frg-core document. No new dependency, and no data inside the crate.
- The body data is the new form3d-bodies pack (`formai-binaries/form3d-bodies`, tag `form3d-bodies-0.1.0`), outside this archive.
- `form3d-view`'s `studio` example stands an MPFB2 and an MHR body at two shapes each in the contrapposto preset when given the form3d-bodies folder (`frg-body` is a dev-dependency only).
- CLAUDE.md law 4 names the time and thread seam and the body data exception; NOTICE.md and THIRD-PARTY-NOTICES.txt point to the body data's own notices. `pack.py` is unchanged.
- The FormRig `frg-*` crates keep crate version 0.17.1; `form3d-view` stays 0.2.0.

## v0.2.0 · 2026-12-20

- New crate `form3d-view` (0.2.0), the family's real-time 3D viewport on wgpu 30.0.1 (Vulkan, Metal, Direct3D 12, GL): a device and a window surface from raw-window-handle or offscreen RGBA frames for a shell that hands frames to its web view; meshes with positions, normals, UVs and indices; skinned meshes posed by `frg-drive`'s own evaluation; a physically based material under a key, fill and rim studio rig with a sky and ground environment term; a ground grid with its axes; selection and hover outlines; orbit, pan, zoom, frame, turntable and fly cameras; hair-guide strands; depth picking that returns the object and the triangle. Colours come from the app's tokens; the defaults are dark. The example `studio` renders a built-in scene to a PNG.
- The crate's README and HASHOUT say which presentation path each platform takes: a native child surface under a transparent web view on macOS and Windows, frames handed to the web view on Linux (WebKitGTK has no WebGPU) and as the fallback everywhere. No WebGL or WebGPU path.
- wgpu and the 114 packages it locks (111 new crates and second versions of hashbrown, jni-sys and syn) are MIT, Apache-2.0, Zlib, ISC or BSD-2-Clause; each has its row in `pack.py`, `NOTICE.md` and `THIRD-PARTY-NOTICES.txt`. FormRig's twelve crates.io pins are unchanged.
- `pack.py` names `wgpu` as a registry dependency and records a second locked version of a package under `"<name> <version>"` instead of dropping it.
- form3d is now the single source of truth for its crates: changes are made here through their own pull request, and each app takes a new pack version by updating its carried record and pinned version. The deformer patent guardrails are unchanged.
- The `frg-*` crates are unchanged (crate version 0.17.1).

## v0.1.0 · 2026-12-20

- FormRig's `frg-core`, `frg-drive`, `frg-skin`, `frg-weights`, `frg-control`, `frg-face`, `frg-facefit` and `frg-morph`, with `frg-anim`, `frg-analyze` and `frg-rig`, which they need, copied unchanged from FormRig ed87c64 (crate version 0.17.1) as one Cargo workspace. No behaviour change: the sources, the face template and the crates.io versions are FormRig's.
- The workspace builds on its own with FormRig's toolchain (Rust 1.99.1), for the host and for `wasm32-unknown-unknown`.
- `pack.py` packs the committed tree into `form3d-<version>.tar` with its record and `SHA256SUMS`, refusing a build script, C or C++ source, an include or path that leaves the folder and a dependency with no licence row; `--check` compares a fresh pack with the committed record.
- The `form3d` workflow checks the workspace and the record on pull requests and publishes the tag `form3d-<version>`.
- `NOTICE.md` and `THIRD-PARTY-NOTICES.txt` carry the ICT-FaceKit Light notice and change list for `ict_face.bin` and the licences of the crates.io dependencies; `CLAUDE.md` carries FormRig's deformer patent guardrails.
