# form3d-vision notice

form3d-vision
Copyright 2026 NodeAgentc, Inc.

This archive holds the face models form3d's `frg-photofit` runs for photo fitting. The text files of the pack (`README.md`, `NOTICE.md`, `vision.json`) and the pack tool (`pack.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`). The models are MediaPipe's, under their own Apache-2.0 licence, as below. Installing this pack is optional: an app downloads it when the user starts photo fitting.

## MediaPipe face models

`models/face_detection_short_range.tflite` (the short-range BlazeFace face detector) and `models/face_landmark.tflite` (the Face Mesh landmark model, 468 points) are MediaPipe 0.10.21's, https://github.com/google-ai-edge/mediapipe, tag v0.10.21 (commit cad7f3a). They are byte for byte the files that release's `third_party/external_files.bzl` pins by SHA-256 (served from `storage.googleapis.com/mediapipe-assets`) and that its Python wheel on PyPI carries under `mediapipe/modules/`.

    MediaPipe
    Copyright Google LLC
    Licensed under the Apache License, Version 2.0 (licences/MediaPipe-LICENSE, the LICENSE file of the repository at that tag).

The repository carries no NOTICE file. NodeAgentc, Inc. made no change to either model: they are shipped unchanged and run by `frg-photofit`'s own TensorFlow Lite reader, which is NodeAgentc, Inc.'s code and contains no MediaPipe or TensorFlow code. MediaPipe publishes a model card for each (BlazeFace short range, and MediaPipe Face Mesh) in its documentation, with each model's intended use, training data and measured performance across groups; apps that offer photo fitting link to them.

## Not used

No other MediaPipe model (no face blendshape model, no iris or attention model), no MediaPipe or TensorFlow code, and no face parser or portrait model under noncommercial terms.
