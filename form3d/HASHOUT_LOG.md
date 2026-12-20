# HASHOUT_LOG · form3d

Living context log for `form3d/`. In-code comments stay near zero; the reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Read this before editing. Newest entry first within each file.

## Org-navi-map

```text
form3d/
├── Cargo.toml            the workspace, [workspace.metadata.form3d] version, FormRig's package fields, deps and profiles
├── Cargo.lock            crates.io versions pinned to FormRig's native/Cargo.lock
├── rust-toolchain.toml   Rust 1.99.1, FormRig's
├── crates/               FormRig's crates, unchanged, without their tests
├── pack.py               the archive, the record, SHA256SUMS, release notes
├── records/              form3d-<version>.json
├── LICENSE, NOTICE.md, THIRD-PARTY-NOTICES.txt, CLAUDE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · where it comes from; which crates; why the crates keep version 0.17.1; why the tests stay in FormRig
- Cargo.toml · the pack's version in workspace metadata
- Cargo.lock · versions pinned to FormRig's
- pack.py · what it refuses; a reproducible archive from a commit
- NOTICE.md, THIRD-PARTY-NOTICES.txt · what travels
- .github/workflows/form3d.yml · the toolchain from rust-toolchain.toml, no secrets

## the pack as a whole

### where it comes from
- refers-to: crates/**
- kind: rationale
- logged: v0.1.0 · 2026-12-20

The owner's decision (clean-room pack README, decisions 1 and 5, and its FormRig addendum) is that rig, skin, weights, controls and face come from FormRig's crates for every 3D app, with FormRig's law 13 binding wherever skinning is touched. form3d publishes them from here the way formvector publishes FormPath's engine, so an app pins a version and a SHA-256 instead of a FormRig commit. The base is FormRig's `native/crates/` at main ed87c64, copied file by file with cp and compared by git blob hash with that commit: every one of the 117 files is identical. It was extracted, not redesigned: FormRig must behave the same after it switches.

### which crates
- refers-to: crates/frg-anim, crates/frg-analyze, crates/frg-rig
- kind: decision
- logged: v0.1.0 · 2026-12-20

The eight named crates need three more FormRig crates: `frg-drive` and `frg-control` use `frg-anim`, `frg-skin` uses `frg-analyze`, `frg-control` uses `frg-rig`. Those three need only `frg-core` and glam, so the closure is eleven crates with no C code, no build script and no I/O. `frg-io` (ufbx, a C library, and the gltf crate) and `frg-ai` are not reachable from any of them and stay out, as the owner ruled. crates.io dependencies are glam, serde and serde_json and what they pull in, all permissive.

### why the crates keep version 0.17.1
- refers-to: Cargo.toml :: workspace.package.version, crates/frg-core/src/lib.rs :: ENGINE_VERSION
- kind: decision
- logged: v0.1.0 · 2026-12-20

`frg-core` exports `ENGINE_VERSION = env!("CARGO_PKG_VERSION")`, and FormRig writes it into saved projects, FBX, glTF and VRM exports and its catalogue. Giving the crates the pack's version 0.1.0 would change what FormRig writes the moment it switches, which is a behaviour change. So `[workspace.package] version` stays FormRig's 0.17.1 and the pack's own version lives in `[workspace.metadata.form3d] version`, which cargo ignores and `pack.py` reads. The crate version moves only when the crates take a new FormRig engine version.

### why the tests stay in FormRig
- refers-to: crates/*/tests (not copied)
- kind: decision
- logged: v0.1.0 · 2026-12-20

Each FormRig crate has a `tests/` folder, and seven of them reach `frg-core/tests/support/humanoid.rs` through `#[path]`. They are FormRig's tests and keep running there (the FormRig addendum: units FormRig already has keep FormRig's own tests); the family rule is that no test is added to a repository unless the owner asks. `cargo check --workspace` does not need them, and no crate has dev-dependencies. If the owner wants them here, they copy over unchanged with the support folder and still resolve.

## Cargo.toml

### the pack's version in workspace metadata
- refers-to: Cargo.toml :: workspace.metadata.form3d
- kind: decision
- logged: v0.1.0 · 2026-12-20

`version` is the pack's version and the one version site besides `CHANGELOG.md` and the record; `origin` names the FormRig commit the crates came from and goes into the record. The dependency table holds exactly the eleven crates by path and glam, serde and serde_json with FormRig's features (serde `derive`, serde_json `float_roundtrip`). The profiles are FormRig's, so a build here matches FormRig's; an app that uses the crates as path dependencies builds with its own profiles. `members = ["crates/*"]` keeps every crate a member; `pack.py` checks it.

## Cargo.lock

### versions pinned to FormRig's
- refers-to: Cargo.lock
- kind: decision
- logged: v0.1.0 · 2026-12-20

`cargo generate-lockfile` picked itoa 1.0.19, memchr 2.8.4 and syn 3.0.10; `cargo update --precise` took them back to FormRig's 1.0.18, 2.8.3 and 3.0.9, so all twelve crates.io packages are the versions FormRig's `native/Cargo.lock` has at ed87c64 and the notices name exactly what FormRig ships. An app's own lock decides what it builds with.

## pack.py

### what it refuses
- refers-to: pack.py :: problems, locked
- kind: rationale
- logged: v0.1.0 · 2026-12-20

formvector's pack refuses an import that leaves the folder. The Rust equivalents are a path dependency, a `#[path]` module and an `include_bytes!` or `include_str!` whose target is not in the archive, and pack.py refuses each. It also refuses a build script and C, C++ or assembly source (the owner's rule that the pack carries no C code), a crate whose dependencies do not come from the workspace table, a registry dependency other than glam, serde and serde_json, a locked package with no licence row in `LOCKED`, and a `.bin` under an `assets/` folder with no row in `DATA`, so a new dependency or new bundled data cannot ship without its notice. tomllib needs Python 3.11; CI uses 3.12.

### a reproducible archive from a commit
- refers-to: pack.py :: build, tree
- kind: rationale
- logged: v0.1.0 · 2026-12-20

The same as formvector's: files from git at a ref, entries sorted, times, owners and groups 0, files 0644 and folders 0755, an uncompressed PAX tar. Packed: the workspace files, `README.md`, `CLAUDE.md` (so the patent guardrails travel with the code into each app's vendor folder), the notices and `crates/`. Not packed: `pack.py`, `records/`, `CHANGELOG.md` and every `HASHOUT_LOG.md`.

## NOTICE.md, THIRD-PARTY-NOTICES.txt

### what travels
- refers-to: NOTICE.md, THIRD-PARTY-NOTICES.txt
- kind: rationale
- logged: v0.1.0 · 2026-12-20

The only third-party material inside the archive is `ict_face.bin`, which `frg-facefit` compiles in, so its MIT notice and FormRig's change list (from FormRig's `NOTICE`, `LICENSES.md` and the crate's `CREDITS.md`) are carried whole, and the addendum's rule that every app linking `frg-facefit` carries them is stated in both files. The crates.io crates are not inside; they are listed with their licences and the MIT texts they publish (eleven share one text byte for byte, memchr has its own), the same way formvector lists paper.js. FormRig's other entries (the desktop shell, Python, fonts, motion clips, add-ons, `licenses/crates`) concern code these crates do not contain.

## .github/workflows/form3d.yml

### the toolchain from rust-toolchain.toml, no secrets
- refers-to: .github/workflows/form3d.yml
- kind: rationale
- logged: v0.1.0 · 2026-12-20

formvector's workflow with its pinned actions, and cargo in place of npm and tsc. The runner's rustup installs the channel `form3d/rust-toolchain.toml` names with `rustup toolchain install` (rustup 1.28 reads the override file when no name is given), so no toolchain action is added. The release job needs only `contents: write` and the run's own token; it does not build, since the archive is source and `pack.py --check` binds it to the record.
