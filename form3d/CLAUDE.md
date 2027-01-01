# form3d

The shared 3D Rust engine of the Form family, by NodeMode: FormRig's document, skinning, weights, controls, face and morph crates as one Cargo workspace, published from formai-binaries as a source archive that each 3D app downloads, checks against the record it carries and builds through Cargo path dependencies. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Layout

| Path | Role |
| --- | --- |
| `Cargo.toml` | the workspace: members `crates/*`, the package fields every crate inherits, the dependency table, `[workspace.metadata.form3d] version` (the pack's version) |
| `Cargo.lock` | the locked crates.io versions, the same as FormRig's at the extraction |
| `rust-toolchain.toml` | Rust 1.99.1, FormRig's |
| `crates/frg-*` | the crates: FormRig's under its names, and form3d's own, the newest of them `frg-cloth`, `frg-regroom`, `frg-figure` and `frg-transfer` (0.19.0) |
| `crates/form3d-view`, `crates/form3d-export` | the viewport and every export |
| `crates/<name>/HASHOUT_LOG.md` | why that crate is the way it is, with its patent record where it has one; read it before changing the crate |
| `pack.py`, `records/` | the archive, the record, `SHA256SUMS` and the release notes |
| `NOTICE.md`, `THIRD-PARTY-NOTICES.txt`, `LICENSE` | the notices that travel with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

## Laws

1. SEDO: an existing file changes only by single-region hand edits against a fresh read. New files are written whole or copied from a reference and then adapted by hand. Never sed, awk, a codemod, a script that rewrites contents, patch or `git apply`.
2. No emoji anywhere. No U+2014 em dash in any file; use the interpunct, a comma, a colon or a new sentence.
3. Near-zero comments, no commented-out code. Decisions and removed code go to `HASHOUT_LOG.md` in the same commit.
4. Library code only: no C or C++ code, no build script, no file, network or process I/O, no threads or rayon, so every crate builds for `wasm32-unknown-unknown`. Time and the worker threads `frg-skin` inherited from FormRig go through `frg_core::host` only, so they also run in a browser build; never call `std::time` or `std::thread` from a crate directly. Data a crate needs lives inside the crate and is read with `include_bytes!` or `include_str!`; the one exception is `frg-body`'s body data, which is too large and optional, so it ships as the separate form3d-bodies pack and the crate takes its bytes from the app; `frg-measure` and `frg-facesolve` read that data only through a `frg-body` model (`frg-measure`'s own tape definitions are inside it, in `data/tapes.json`). `pack.py` refuses a build script, C or C++ source, and any include or path that leaves the archive. `form3d-view` is the one crate that talks to a device: it drives the GPU through wgpu (registry crates that carry their own build scripts, none in this tree), keeps its WGSL inside the crate under `src/shaders/` read with `include_str!`, still builds for `wasm32-unknown-unknown` (with no wgpu backend there), and its example under `examples/` writes a PNG, which is not library code. Never a WebGL or three.js path; the webview draws UI only.
5. Licence policy: dependencies are MIT, Apache-2.0, BSD, ISC or zlib, pinned in `Cargo.lock`, each with its row in `NOTICE.md`, `THIRD-PARTY-NOTICES.txt` and `pack.py`'s licence table in the same commit. No GPL, AGPL, LGPL-only, noncommercial or unlicensed code, data or assets. A new dependency needs the owner's yes.
6. Clean room: never copy code, text, data, presets or file formats from Auto-Rig Pro, Rigify, Blender, Mixamo, AccuRIG or any other product. Never use Epic MetaHuman data, SMPL or SMPL-X, AMASS, Mixamo animations, or any asset the owner has not cleared. Behaviour is written from published methods and the owner's specs.
7. Compatibility: the crate names, their public functions and the formats they read and write are what FormRig and the other apps build against. A rename or a removed function is a breaking change and goes out only in a new minor version with a CHANGELOG line that says so.
8. Tests: FormRig's tests for these crates stay in FormRig and run there. Write no test here unless the owner asks; testing intent goes to the planning sidecar.
9. Deformer patent guardrails (FormRig's law 13; see FormRig's `.docs/wiki/Patents-and-Deformers.md`): delta mush is evaluated directly from smoothing matrices precomputed from the rest mesh and never by relaxing the posed mesh; dual quaternion keeps no per-joint scale-compensation classification and no parent compensation matrix, no support joint, LBS and DQS are mixed in parallel from the same rest vertex and never as sequential non-rigid then rigid phases, and no per-vertex centre of rotation from skin weight similarity. Any change near these needs the owner and counsel first. This binds every app that builds on these crates.

## Where the code comes from

The `frg-*` crates were extracted from FormRig at ed87c64; `form3d-view` was written here. form3d is the single source of truth for every crate in it: FormRig (since 0.18.0) has removed its copies and builds from the pack like every other app. A change to any pack crate is made here, in `formai-binaries/form3d`, through its own pull request, and goes out as a new pack version. Each app (FormRig, FormSculpt, FormFabric, FormShot, FormCharacter) takes it in its own release by updating the record it carries and the version it pins. No app keeps or edits a copy of a pack crate.

## Versions

The pack's version is `[workspace.metadata.form3d] version` in `Cargo.toml`, with its section in `CHANGELOG.md` and its record in `records/`. `[workspace.package] version` is the crates' own version, the FormRig engine version they came from; `frg-core` reports it as `ENGINE_VERSION`, so it changes only when the crates take a new FormRig version.

## Commits

Every commit has one author and one committer, `nodemode-ai <mackin@nodemode.ai>`, in Conventional Commits form with the scope `form3d`. No `Co-Authored-By:`, `Claude-Session:` or other attribution line, and no "Generated with" line in a pull request. A release ends with `chore(release): form3d <version>`, which commits the record.
