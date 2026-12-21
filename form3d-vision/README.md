# form3d-vision

The face models form3d's `frg-photofit` runs for photo fitting: MediaPipe's short-range face detector and face landmark model (Apache-2.0, Google), unchanged. It is data, not code, and it does not go inside the form3d source archive or inside any app's installer: an app downloads it when the user starts photo fitting, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their own licences (`NOTICE.md`).

Git holds only text: the pack script, the upstream files with their SHA-256 (`vision.json`), the licences and the notice. The archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-vision-<version>`. A published tag is never replaced.

| Tag | Assets |
| --- | --- |
| `form3d-vision-<version>` | `form3d-vision-<version>.tar`, `form3d-vision-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-vision-<version>/
  models/face_detection_short_range.tflite   the face detector: 128 by 128 RGB in, 896 anchored boxes with six keypoints and scores out
  models/face_landmark.tflite                the face mesh: 192 by 192 RGB in, 468 points and a presence score out
  NOTICE.md                                  where the models come from and under which licence
  LICENSE                                    Apache-2.0, for the pack's own text
  licences/MediaPipe-LICENSE                 MediaPipe's Apache-2.0 licence, byte for byte
  vision.json                                the upstream release, files and SHA-256
  README.md
```

## How an app uses it

1. Carry a copy of the record. When the user starts photo fitting, download `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-vision-<version>/form3d-vision-<version>.tar`, check its SHA-256 against the record, and unpack the top folder into the app's data folder. If the hash differs, nothing is installed.
2. Pass the bytes of the two models to `frg_photofit::Detector::from_bytes` and `frg_photofit::Landmarker::from_bytes`. `frg-photofit` reads and runs them with its own pure-Rust TensorFlow Lite reader (no native runtime, no I/O), so the same call works in a browser build.
3. Show `NOTICE.md` (or a link to it) and link the MediaPipe model cards from the photo fitting panel.

## Layout

| Path | What it is |
| --- | --- |
| `pack.py` | takes the models from a local folder, the cache or MediaPipe's PyPI wheel, checks each against `vision.json`, packs the archive and writes the record |
| `vision.json` | the version, the MediaPipe release (tag and commit), the wheel and the two models with their SHA-256 and their pinned addresses, the licence file |
| `records/form3d-vision-<version>.json` | the record of each version |
| `NOTICE.md`, `LICENSE`, `licences/` | what travels with the archive |
| `HASHOUT_LOG.md`, `CHANGELOG.md` | why things are the way they are, and what each version changed |

## Checks

```
python3 form3d-vision/pack.py --check
python3 form3d-vision/pack.py --check --local-models <folder holding the two .tflite files>
```

`--check` takes the models (from the cache, a local folder or the 36 MB MediaPipe wheel on PyPI), packs them and compares the result with the committed record. The archive is reproducible.

## Cutting a new version

1. Change `vision.json` or the text on a branch of formai-binaries and bump `version` (minor for other models, patch for text). Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry.
2. Commit, then run `python3 form3d-vision/pack.py`. Commit the record last.
3. Open a pull request. The `form3d-vision` workflow runs `pack.py --check`.
4. After the merge, push the tag `form3d-vision-<version>` on the merge commit. The workflow checks the tag against `vision.json`, refuses a release that exists, packs again and publishes the archive, the record and `SHA256SUMS`.

## Licence

The pack's own text and tool: Apache-2.0, Copyright 2026 NodeAgentc, Inc. The models: Apache-2.0, Copyright Google LLC, unchanged.
