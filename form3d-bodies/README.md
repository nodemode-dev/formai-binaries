# form3d-bodies

The body data the Form apps' parametric body reads: the Momentum Human Rig v1.2.2 (Apache-2.0, Meta) and the MPFB2 (MakeHuman) base mesh with its rig, weights and shape targets (CC0), converted into F3BODY files for form3d's `frg-body`. It is data, not code, and it does not go inside the form3d source archive or inside any app's installer: an app downloads it when the user wants a body, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their own licences (`NOTICE.md`).

Git holds only text: the converter, the pack script, the list of upstream files with their SHA-256 (`bodies.json`), the licences and the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-bodies-<version>`. A published tag is never replaced.

| Tag | Assets |
| --- | --- |
| `form3d-bodies-<version>` | `form3d-bodies-<version>.tar`, `form3d-bodies-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-bodies-<version>/
  bodies/mhr-lod0.f3body    MHR at LOD 0 (since 0.3.0): 73,639 vertices, the same joints, shapes, parameters and correctives as LOD 1
  bodies/mhr-lod1.f3body    MHR at LOD 1: 18,439 vertices, 36,874 triangles, 127 joints, 45 identity and 72 expression shapes, 204 model parameters, the pose corrective network
  bodies/mpfb2.f3body       MPFB2 hm08: 13,380 vertices, 13,378 quads, the 53-joint game engine rig, 492 macro corners (gender, age, muscle, weight, height, proportions, cup size, firmness; adult ages only), 38 regional controls, 264 face targets, a rotation parameter per joint and axis
  sliders.json              the 30 body sliders and their mapping onto both bases (since 0.3.0), read by frg-body's SliderTable
  NOTICE.md                 the licences, the attributions and every change made to the upstream data
  LICENSE                   Apache-2.0, for the pack's own text
  licences/MHR-LICENSE.txt, licences/MPFB2-LICENSE.ASSETS.md   the upstream licence files, byte for byte
  bodies.json               the upstream files the data came from, with their SHA-256
  README.md
```

LOD 1 is the editing body; LOD 0 is the full-resolution mesh for final output (98 MB of the archive's 144 MB). Both take the same shapes, sliders and poses.

## The slider table

`sliders.json` holds the 30 semantic body sliders (Body: height, age, body form, frame, body fat, muscle; Torso: torso length, shoulder width, shoulder slope, chest depth, bust, waist, hips, belly; Legs: leg length, thighs, calves, glutes, leg alignment, foot length; Arms: arm length, upper arms, forearms, hand size, finger length; Head and neck: head size, neck length, neck girth, face length, jaw width) with their ids, groups, ranges, defaults and hints, the mapping rows that turn slider values into each base's shape values (piecewise-linear knots per target, a row per base or for both), the abduction hint rows and the narrow-shoulder limit. Age starts at 18 years; no slider value makes a younger body. An app passes its bytes to `frg_body::SliderTable::from_bytes` (form3d 0.5.0 or later) and translates names and hints in its own i18n, keyed by id.

## Layout

| Path | What it is |
| --- | --- |
| `convert.py` | standard-library Python: reads the upstream files (its own `.npy` reader refuses object arrays, so nothing is unpickled) and writes F3BODY; its docstring is the format |
| `pack.py` | fetches and checks the upstream files, runs the converter, packs the archive and writes the record |
| `bodies.json` | the version, the bodies to build, and every upstream file with its address and SHA-256 (since 0.3.0 the MPFB2 files added in 0.3.0 are pinned together by one digest, `mpfb2.pinned`) |
| `sliders.json` | the slider table, packed as it is |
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
| `sliders` | the slider table's format, version, slider ids, row and limit counts |
| `reader` | the frg-body format it needs, and the form3d version that reads the slider table |
| `sources` | the upstream repositories, release, commits and file hashes |
| `licences`, `source` | the licence of each part, and this repository, the folder and the commit |

## How an app uses it

1. Carry a copy of the record. When the user adds a body, download `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-bodies-<version>/form3d-bodies-<version>.tar`, check its SHA-256 against the record, and unpack the top folder into the app's data folder. If the hash differs, nothing is installed. `FORM3D_BODIES_ARCHIVE=/path/to/form3d-bodies-<version>.tar` makes the app use a local archive, still checked.
2. Read `bodies/<name>.f3body` and pass the bytes to `frg_body::BodyModel::from_bytes`, and `sliders.json` to `frg_body::SliderTable::from_bytes`. `frg-body` does no I/O, so the same calls work in a browser build with bytes fetched by the web page.
3. Show the user `NOTICE.md` (or a link to it) when the pack is installed, and carry its rows in the app's own notices for the bodies it offers.

## Checks

```
python3 form3d-bodies/pack.py --check
python3 form3d-bodies/pack.py --local-mhr <folder with the MHR bundles> --local-mpfb2 <MPFB2 checkout>
```

`--check` fetches the upstream files (into `form3d-bodies/dist/cache`, which git ignores; about 135 MB, and LOD 0 unpacks a 2.7 GB array to a temporary file while it converts), converts and packs them and compares the result with the committed record. The conversion is deterministic: the same upstream files give the same bytes on every machine.

## Cutting a new version

1. Change `convert.py`, `bodies.json` or the text on a branch of formai-binaries. Bump `version` in `bodies.json` (minor for new bodies or a format change, patch for fixes) and `format` with `FORMAT` in `convert.py` when the layout changes, which needs a form3d release whose `frg-body` reads it. Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry.
2. Commit, then run `python3 form3d-bodies/pack.py`. It packs from the committed text and the checked upstream files and writes the record; commit the record last.
3. Open a pull request. The `form3d-bodies` workflow runs `pack.py --check`.
4. After the merge, push the tag `form3d-bodies-<version>` on the merge commit. The workflow checks the tag against `bodies.json`, refuses a release that exists, packs again and publishes the archive, the record and `SHA256SUMS`.

## Licence

The pack's own text and the conversion tool: Apache-2.0, Copyright 2026 NodeAgentc, Inc. `bodies/mhr-lod0.f3body` and `bodies/mhr-lod1.f3body`: Apache-2.0, Copyright (c) Meta Platforms, Inc. and affiliates, modified as `NOTICE.md` lists. `bodies/mpfb2.f3body`: CC0 1.0. `sliders.json`: the pack's own text, Apache-2.0.
