# form3d-motion

The motion library the Form apps' bodies play: the Microsoft Rocketbox animation clips (MIT, Copyright (c) 2020 Microsoft) converted into F3CLIP files for form3d's `frg-motion`, with the Rocketbox name map that retargets them onto the MHR and MPFB2 bodies and an index of every clip with its category and length. It is data, not code, and it does not go inside the form3d source archive or inside any app's installer: an app downloads it when the user wants motion, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their own licences (`NOTICE.md`).

Git holds only text: the converter, the pack script, the pinned sources (`motion.json`), the licences and the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-motion-<version>`. A published tag is never replaced.

| Tag | Assets |
| --- | --- |
| `form3d-motion-<version>` | `form3d-motion-<version>.tar`, `form3d-motion-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-motion-<version>/
  clips/static/<name>.f3clip   326 clips that stay on the spot (idles, talking, gestures, reactions, sitting, handling things)
  clips/xy/<name>.f3clip       71 clips with ground-plane root motion (every walk and run, cheering, crouching in and out)
  clips/xyz/<name>.f3clip      74 clips with full root motion (sitting down and standing up, turns, turns into a walk, talking on the move)
  maps/rocketbox.f3map         the Rocketbox skeleton's name map for frg-motion's slots
  index.f3midx                 every clip: name, file, root motion, category, performer, frame rate, frames, seconds
  NOTICE.md                    the Rocketbox MIT notice and every change made to the clips
  LICENSE                      Apache-2.0, for the pack's own text
  licences/ROCKETBOX-LICENSE.md  the upstream licence file, byte for byte
  motion.json                  the version and the pinned sources
  README.md
```

471 clips, 220,611 frames at 30 fps (about 2.04 hours), 82 MB. A clip's file name is its Rocketbox name with spaces written as underscores; the name inside the clip keeps the space. Categories (a guess from the clip name, made when the intermediate was prepared, not reviewed by eye): idle 98, sit 82, react 66, talk 45, walk 43, turn 28, run 27, pick 24 (handling an object), gesture 24, other 24, stand 10. Every clip was recorded on an adult performer; the Rocketbox child avatars and anything made for them are not used.

## Formats

All little-endian, each with an eight-byte magic and a format number that `frg-motion` checks (a newer format is refused). `convert.py`'s docstring has every field.

- F3CLIP (format 1): the clip's name, frame rate, frame count, root motion (in place, ground plane, full), a looping flag, the skeleton (names, parents, the bind as local translations in metres and rotations), a rotation track for each joint that moves (one rotation, or one per frame, 6 bytes each) and a translation track for the root and each joint whose translation moves (16-bit steps over the track's range). Y up, Z forward, X to the body's left, floor at y = 0.
- F3MAP (format 1): the skeleton's name and, per slot of `frg_motion::SLOTS`, its joint names in chain order.
- F3MIDX (format 1): a category table and a row per clip.

The bind of each clip is the Rocketbox avatar's bind pose (`Female_Adult_01` for `f_` clips, `Male_Adult_01` for `m_` clips) with the clip's own bone lengths, so `frg-motion` measures every frame relative to a real bind, not to the clip's first frame.

## Layout

| Path | What it is |
| --- | --- |
| `convert.py` | standard-library Python: reads the neutral JSON intermediate and writes the clips, the map and the index; its docstring is the formats |
| `pack.py` | checks the intermediate against `motion.json`, runs the converter, packs the archive and writes the record; checks a built archive for a release |
| `motion.json` | the version, the formats, and the pinned sources |
| `records/form3d-motion-<version>.json` | the record of each version |
| `NOTICE.md`, `LICENSE`, `licences/` | what travels with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

## The record

`records/form3d-motion-<version>.json`, written by `pack.py`: the version, tag, asset and address; the archive's SHA-256 and size; every file with its SHA-256 and size; the clip counts by variant and category and the total frames and seconds; the formats; the reader it needs; the sources and licences; and this repository, folder and commit.

## How an app uses it

1. Carry a copy of the record. When the user wants motion, download `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-motion-<version>/form3d-motion-<version>.tar`, check its SHA-256 against the record, and unpack the top folder into the app's data folder. If the hash differs, nothing is installed. `FORM3D_MOTION_ARCHIVE=/path/to/form3d-motion-<version>.tar` makes the app use a local archive, still checked.
2. Read `index.f3midx` with `frg_motion::Index::from_bytes` to list clips, a clip with `Clip::from_bytes`, and the entry's map with `NameMap::from_bytes`; retarget with `frg_motion::retarget` onto a `frg_pose::Skeleton` and the base's built-in map (`NameMap::builtin`). `frg-motion` does no I/O, so a browser build passes bytes it fetched.
3. Show the user `NOTICE.md` (or a link to it) when the pack is installed, and carry the Rocketbox MIT notice in the app's own notices.

## Checks

```
python3 form3d-motion/pack.py --check --text-only
python3 form3d-motion/pack.py --check --clips <intermediate folder>
python3 form3d-motion/pack.py --verify form3d-motion/dist/form3d-motion-<version>.tar
```

The intermediate is the one-off restatement of the Rocketbox FBX clips as JSON, made outside the repositories (form3d never links an FBX reader, and the FBX step is not shipped). It is not published, so the full check and the pack run where it is; `motion.json` pins the SHA-256 of its `SHA256SUMS`, and every file is checked against that before it is read. The conversion is deterministic: the same intermediate and commit give the same bytes on every machine.

## Cutting a new version

1. Change `convert.py`, `motion.json` or the text on a branch of formai-binaries. Bump `version` in `motion.json` (minor for new clips or a format change, patch for fixes) and `format` with `FORMAT` in `convert.py` when the clip layout changes, which needs a form3d release whose `frg-motion` reads it. Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry.
2. Commit, then run `python3 form3d-motion/pack.py --clips <intermediate>`. It packs from the committed text and the checked intermediate and writes the record; commit the record last.
3. Open a pull request. The `form3d-motion` workflow runs `pack.py --check --text-only`.
4. After the merge, create a draft release named by the tag with the archive (`gh release create form3d-motion-<version> --draft form3d-motion/dist/form3d-motion-<version>.tar`), then push the tag `form3d-motion-<version>` on the merge commit. The workflow checks the tag against `motion.json`, refuses a release already published, checks the draft's archive against the record with `pack.py --verify`, adds the record, `SHA256SUMS` and the notes, and publishes it.

## Licence

The pack's own text and the conversion tool: Apache-2.0, Copyright 2026 NodeAgentc, Inc. `clips/`, `maps/rocketbox.f3map` and `index.f3midx`: MIT, Copyright (c) 2020 Microsoft, modified as `NOTICE.md` lists.
