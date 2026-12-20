# form3d-bodies

The body data the Form apps' parametric body reads: the Momentum Human Rig v1.2.2 (Apache-2.0, Meta) and the MPFB2 (MakeHuman) base mesh with its rig, weights and shape targets (CC0), converted into F3BODY files for form3d's `frg-body`. It is data, not code, and it does not go inside the form3d source archive or inside any app's installer: an app downloads it when the user wants a body, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their own licences (`NOTICE.md`).

Git holds only text: the converter, the pack script, the list of upstream files with their SHA-256 (`bodies.json`), the licences and the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-bodies-<version>`. A published tag is never replaced.

| Tag | Assets |
| --- | --- |
| `form3d-bodies-<version>` | `form3d-bodies-<version>.tar`, `form3d-bodies-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-bodies-<version>/
  bodies/mhr-lod1.f3body    MHR at LOD 1: 18,439 vertices, 36,874 triangles, 127 joints, 45 identity and 72 expression shapes, 204 model parameters, the pose corrective network
  bodies/mpfb2.f3body       MPFB2 hm08: 13,380 vertices, 13,378 quads, the 53-joint game engine rig, 80 macro corners, 17 regional controls, 264 face targets
  NOTICE.md                 the licences, the attributions and every change made to the upstream data
  LICENSE                   Apache-2.0, for the pack's own text
  licences/MHR-LICENSE.txt, licences/MPFB2-LICENSE.ASSETS.md   the upstream licence files, byte for byte
  bodies.json               the upstream files the data came from, with their SHA-256
  README.md
```

LOD 1 is the editing body. LOD 0 (the full-resolution mesh, a 105 MB upstream bundle) is listed in `bodies.json` and `convert.py` reads it, but it is not in 0.1.0, to keep the archive small; a later version adds `"mhr-lod0": {"source": "mhr", "lod": 0}` to `bodies` when an app needs it.

## Layout

| Path | What it is |
| --- | --- |
| `convert.py` | standard-library Python: reads the upstream files (its own `.npy` reader refuses object arrays, so nothing is unpickled) and writes F3BODY; its docstring is the format |
| `pack.py` | fetches and checks the upstream files, runs the converter, packs the archive and writes the record |
| `bodies.json` | the version, the bodies to build, and every upstream file with its address and SHA-256 |
| `records/form3d-bodies-<version>.json` | the record of each version |
| `NOTICE.md`, `LICENSE`, `licences/` | what travels with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

## F3BODY

Little-endian: `F3BODY`, a format number (1), a section table, then 4-byte aligned sections: `META` (JSON: name, kind, units, counts, joints and parents, joint roles, foot joints, components with their groups and corners, controls, parameters, the macro axes, the source), `BASE` (rest positions), `TRIS`/`QUAD` and their texture coordinate corners `UVTR`/`UVQD` with `UVXY`, `SKIN` (up to eight influences per vertex), `JPOS`/`JROT`/`JPAR` (the joints' rest world frames and parents), `JREG` (the joint regressor that moves joints with the shape), `SHAP` (one sparse 16-bit block per shape component), and for MHR `PXFM` (the parameter transform), `CRW1`/`CRW2` (the pose corrective layers) and `CRWN` (the crown for the height pin, in both). `convert.py`'s docstring has every field. A change to the layout raises the format number; `frg-body` refuses a format it does not know.

## The record

`records/form3d-bodies-<version>.json`, written by `pack.py`:

| Field | What it holds |
| --- | --- |
| `version`, `tag`, `asset`, `url` | the version, the tag, the archive's name and its download address |
| `sha256`, `bytes` | the archive's SHA-256 and size |
| `files` | every file in the archive with its SHA-256 and size |
| `bodies` | each body's kind, format, counts and licence |
| `reader` | the frg-body format it needs |
| `sources` | the upstream repositories, release, commits and file hashes |
| `licences`, `source` | the licence of each part, and this repository, the folder and the commit |

## How an app uses it

1. Carry a copy of the record. When the user adds a body, download `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-bodies-<version>/form3d-bodies-<version>.tar`, check its SHA-256 against the record, and unpack the top folder into the app's data folder. If the hash differs, nothing is installed. `FORM3D_BODIES_ARCHIVE=/path/to/form3d-bodies-<version>.tar` makes the app use a local archive, still checked.
2. Read `bodies/<name>.f3body` and pass the bytes to `frg_body::BodyModel::from_bytes`. `frg-body` does no I/O, so the same call works in a browser build with bytes fetched by the web page.
3. Show the user `NOTICE.md` (or a link to it) when the pack is installed, and carry its rows in the app's own notices for the bodies it offers.

## Checks

```
python3 form3d-bodies/pack.py --check
python3 form3d-bodies/pack.py --local-mhr <folder with the MHR bundles> --local-mpfb2 <MPFB2 checkout>
```

`--check` fetches the upstream files (into `form3d-bodies/dist/cache`, which git ignores; about 25 MB), converts and packs them and compares the result with the committed record. The conversion is deterministic: the same upstream files give the same bytes on every machine.

## Cutting a new version

1. Change `convert.py`, `bodies.json` or the text on a branch of formai-binaries. Bump `version` in `bodies.json` (minor for new bodies or a format change, patch for fixes) and `format` with `FORMAT` in `convert.py` when the layout changes, which needs a form3d release whose `frg-body` reads it. Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry.
2. Commit, then run `python3 form3d-bodies/pack.py`. It packs from the committed text and the checked upstream files and writes the record; commit the record last.
3. Open a pull request. The `form3d-bodies` workflow runs `pack.py --check`.
4. After the merge, push the tag `form3d-bodies-<version>` on the merge commit. The workflow checks the tag against `bodies.json`, refuses a release that exists, packs again and publishes the archive, the record and `SHA256SUMS`.

## Licence

The pack's own text and the conversion tool: Apache-2.0, Copyright 2026 NodeAgentc, Inc. `bodies/mhr-lod1.f3body`: Apache-2.0, Copyright (c) Meta Platforms, Inc. and affiliates, modified as `NOTICE.md` lists. `bodies/mpfb2.f3body`: CC0 1.0.
