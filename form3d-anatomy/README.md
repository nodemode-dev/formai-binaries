# form3d-anatomy

The anatomy data form3d's `frg-tissue` reads for facial tissue: the BodyParts3D skull (CC BY 4.0, DBCLS), simplified and carried into the form3d body frame, with our bony landmarks and soft-tissue depths that register it to the MHR and MPFB2 heads, and our muscle path cables. It is data, not code, and it does not go inside the form3d source archive or inside any app's installer: an app downloads it when the user turns on facial tissue, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their own licences (`NOTICE.md`).

Git holds only text: the converter, the pack script, the upstream file with its SHA-256 (`anatomy.json`), our landmarks and cables, the licences and the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-anatomy-<version>`. A published tag is never replaced.

| Tag | Assets |
| --- | --- |
| `form3d-anatomy-<version>` | `form3d-anatomy-<version>.tar`, `form3d-anatomy-<version>.json` (the record), `SHA256SUMS` |

## Attribution

Wherever the skull is shown or shipped, the app shows this line in its About panel and carries it in its notices:

    BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International

## What is inside

```
form3d-anatomy-<version>/
  anatomy/skull.f3anat   the skull: 22 bones, 15,485 vertices and 31,790 triangles in millimetres, 16 landmarks, 27 cables
  landmarks.json         our bony landmarks, the face marker each lies under and the soft-tissue depth between them
  cables.json            our muscle path cables (brow and mouth groups)
  NOTICE.md              the licences, the attribution and every change made to the upstream data
  LICENSE                Apache-2.0, for the pack's own text, landmarks and cables
  licences/CC-BY-4.0.txt the BodyParts3D licence
  anatomy.json           the upstream file with its SHA-256 and the bones taken
  README.md
```

## F3ANAT

Little-endian: `F3ANAT`, a format number (1), the length of a JSON header, the header (format, units, frame, counts, the bones with their vertex and triangle runs, the landmarks, the cables, the source), then the positions (three `f32` per vertex, millimetres) and the triangles (three `u32` each). `convert.py`'s docstring has every field. A change to the layout raises the format number; `frg-tissue` refuses a format it does not know.

The frame is the form3d body frame: x to the subject's left, y up, z to the front. The atlas keeps BodyParts3D's own size and place (the skull sits about 1.5 m up); `frg_tissue::register` fits it to a head by a similarity and a thin-plate warp through the landmark pairs, so the pack needs no per-base copy.

## Landmarks and cables

Each landmark names the face marker of `frg-facesolve` it lies under (`head_top`, `forehead`, `nose_bridge`, `nose_base`, `lip_upper`, `lip_lower`, `chin`, `brow_l/r`, `cheek_l/r`, `jaw_l/r`), or one of ours for the parts of the head that carry no marker (`head_back`, `head_side_l/r`), and the soft-tissue depth in millimetres between bone and skin there. Each cable point is `[x, y, z, f]`: a place near the skull that picks the tissue column it lies in, and where in that column the cable runs (0 on the bone, 1 at the skin). The `brow` group drives `frg_tissue::BrowModel`; the `mouth` group goes through the full solve.

## Layout

| Path | What it is |
| --- | --- |
| `convert.py` | standard-library Python: reads the bones from the upstream archive and writes F3ANAT; its docstring is the format |
| `pack.py` | fetches and checks the upstream files, runs the converter, packs the archive and writes the record |
| `anatomy.json` | the version, the format, the grid size, the upstream archive with its address and SHA-256, the bones taken, the licence text's source |
| `landmarks.json`, `cables.json` | ours |
| `records/form3d-anatomy-<version>.json` | the record of each version |
| `NOTICE.md`, `LICENSE`, `licences/` | what travels with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

## Checks

```
python3 form3d-anatomy/pack.py --check
python3 form3d-anatomy/pack.py --check --local-bp3d <folder holding partof_BP3D_4.0_obj_99.zip>
```

`--check` fetches the upstream files (into `form3d-anatomy/dist/cache`, which git ignores; about 65 MB), converts and packs them and compares the result with the committed record. The conversion is deterministic.

## Cutting a new version

1. Change `convert.py`, `anatomy.json`, `landmarks.json`, `cables.json` or the text on a branch of formai-binaries. Bump `version` in `anatomy.json` (minor for new data or a format change, patch for fixes) and `format` with `FORMAT` in `convert.py` when the layout changes, which needs a form3d release whose `frg-tissue` reads it. Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry.
2. Commit, then run `python3 form3d-anatomy/pack.py`. It packs from the committed text and the checked upstream files and writes the record; commit the record last.
3. Open a pull request. The `form3d-anatomy` workflow runs `pack.py --check`.
4. After the merge, push the tag `form3d-anatomy-<version>` on the merge commit. The workflow checks the tag against `anatomy.json`, refuses a release that exists, packs again and publishes the archive, the record and `SHA256SUMS`.

## Licence

The pack's own text, landmarks, cables and the conversion tool: Apache-2.0, Copyright 2026 NodeAgentc, Inc. The skull geometry in `anatomy/skull.f3anat`: CC BY 4.0, BodyParts3D, © The Database Center for Life Science, changed as `NOTICE.md` lists.
