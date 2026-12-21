# HASHOUT_LOG · form3d-vision

Living context log for `form3d-vision/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-vision/
├── vision.json          the version, the MediaPipe release, the wheel and the two models with their SHA-256
├── pack.py              take, check, pack, record
├── records/             form3d-vision-<version>.json
├── licences/            MediaPipe-LICENSE, byte for byte
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · which models; why these and not the face landmarker task bundle
- pack.py · three ways in, one set of bytes; why the PyPI wheel

## the pack as a whole

### which models
- refers-to: vision.json :: mediapipe.models
- kind: decision
- logged: v0.1.0 · 2026-12-20

The owner's decision 7 (PLAN_full_scope.md) is yes to MediaPipe's face models for photo fitting, shipped as this pack with the Apache-2.0 notice. Two models do the work: the short-range BlazeFace detector finds the face and six keypoints, and the Face Mesh landmark model gives 468 points on the face's region. Licence check (PLAN section 8): the repository's LICENSE at tag v0.10.21 is Apache-2.0 (copied here byte for byte), the PyPI package metadata says Apache 2.0, there is no NOTICE file to carry, and the models are shipped unchanged. Model cards for both are in MediaPipe's documentation (Google-hosted documents the build sandbox could not open); apps link them.

### why these and not the face landmarker task bundle
- refers-to: vision.json; ../form3d/crates/frg-photofit/src/tflite.rs
- kind: decision
- logged: v0.1.0 · 2026-12-20

The newer `face_landmarker.task` bundle (478 points with irises, blendshapes) is served only from Google's storage, which the build sandbox cannot reach (its network is package registries and GitHub), so it could neither be checked against its pin nor run against `frg-photofit`. The two models here are byte for byte the ones MediaPipe 0.10.21 pins in `third_party/external_files.bzl` and ships inside its PyPI wheel, so they could be fetched, hashed and run here: `frg-photofit`'s own reader matches the reference TensorFlow Lite runtime on them to 1e-4 and finds the face and its landmarks on a test photograph. Irises and blendshapes are not needed for identity fitting. A later version can add the task bundle's models once they run here.

## pack.py

### three ways in, one set of bytes; why the PyPI wheel
- refers-to: pack.py :: models
- kind: decision
- logged: v0.1.0 · 2026-12-20

The models come from the cache, a local folder (for an owner who downloads them from the `asset` addresses in `vision.json`) or out of MediaPipe's 0.10.21 wheel on PyPI (36 MB, pinned by its SHA-256), and each is checked against its own SHA-256 whichever way it came, so the archive is the same bytes every time. The wheel is the default source because PyPI is reachable from CI and from the build sandbox, where `pack.py` produced the 0.1.0 record; the `asset` addresses are MediaPipe's own pins, kept for the record.
