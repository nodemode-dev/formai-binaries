# form3d changes

## v0.4.0 · 2026-12-20

- New crate `frg-measure` (0.4.0): tape measures on a `frg-body` body and the fit to pinned measurements. Thirteen default tapes (height, shoulder width, inseam, neck, chest, waist, hip, arm length, upper arm, thigh, calf, wrist, head) are defined by anatomy in the crate's `data/tapes.json` and resolved onto MHR and MPFB2 as fixed surface samples: girths by plane sections walked across shared edges and measured round their convex hull, straight paths through anchors, drops to the floor, and the stature. `Measurer::solve` fits the shape to target tapes in centimetres by staged Gauss-Newton steps through the matrix inversion lemma with exact Jacobians (frame, torso, limbs, extremities, then polish), damped when a step does not help, with a `height` pin applied exactly through frg-body's height pin. `polylines` gives each tape's points for drawing.
- New crate `frg-facesolve` (0.4.0): 23 markers found on each base's head, a face basis from each base's own data (MHR's identity components on the head; MPFB2's CC0 face targets from form3d-bodies 0.2.0), marker sculpting with pinned markers held exactly, a whole-head displacement regulariser and the stabilising pass, `drag_delta` with depth-only dragging, the Wendland C2 precision layer (up to 256 handles, pivoted LU once per layout), and hinge-weighted fairing of a displacement layer.
- `frg-body` 0.4.0: `rest_standing`, `crown`, `influences_of`, `descends_from`, `add_component`, `coefficient_gradient` and `evaluate_with` (rest-space offsets, such as a sculpted face, posed with the body). `evaluate` and every 0.3.0 function behave as before; no breaking change.
- `form3d-view`'s `studio` example writes a second PNG with an MPFB2 body fitted to two tape sets side by side, its tapes drawn, beside a head before and after a marker sculpt and precision layer, and prints the fits' and sculpts' tables. `frg-measure` and `frg-facesolve` are dev-dependencies only; `form3d-view` stays 0.2.0.
- The body data pack moves to form3d-bodies 0.2.0 (MPFB2's face targets added; the MHR body unchanged, F3BODY still format 1).
- No new crates.io dependency; `pack.py` is unchanged. The FormRig `frg-*` crates keep crate version 0.17.1.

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
