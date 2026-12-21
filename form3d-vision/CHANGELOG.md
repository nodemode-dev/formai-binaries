# form3d-vision changes

## v0.1.0 · 2026-12-20

- The first vision pack, for form3d's `frg-photofit` (form3d 0.12.0).
- `models/face_detection_short_range.tflite` and `models/face_landmark.tflite`: MediaPipe 0.10.21's short-range face detector and face mesh landmark model (Apache-2.0, Google), unchanged, checked against the SHA-256 MediaPipe's own `external_files.bzl` pins.
- `pack.py` (takes the models from a local folder, the cache or MediaPipe's PyPI wheel, checks every file against `vision.json`, packs reproducibly, writes the record; `--check`, `--local-models`, `--local-wheel`), `NOTICE.md`, MediaPipe's licence byte for byte, and the `form3d-vision` workflow that checks pull requests and publishes the tag.
