# form3d-gnm notice

form3d-gnm
Copyright 2026 NodeAgentc, Inc.

This archive holds Google's GNM Head v4.0 for form3d's `frg-gnm`, converted from Google's published files. The text files of the pack (`README.md`, `NOTICE.md`, `gnm.json`) and the conversion tool that made the data (`convert.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`). Installing this pack is optional: an app downloads it when the user asks for a GNM head, and the files come to the user under the licences below.

## GNM Head v4.0

`gnm/gnm-head.f3gnm` and `gnm/gnm-openxr-head.f3gnm` are derived from:

- the GNM Head v4.0 weights `v4_0/gnm_head.npz` and `v4_0/gnm_openxr_head.npz` at revision e79c193317f634d9d608118cd15035fe7ed69a03 of https://huggingface.co/google/gnm-v4 (its model card: "This project and model weights are licensed under the Apache License, Version 2.0");
- the landmark definitions `gnm/shape/data/landmarks/head_sparse_68.txt` and the semantic sampler decoders `gnm/shape/data/semantic_sampler/identity_decoder_model.npz` and `expression_decoder_model.npz` at commit 84f17b668ce1dc41722fe9ab3ee6a7be75dd7ff7 of https://github.com/google/GNM.

    GNM: Generative aNthropometric Model
    Copyright 2026 Google LLC
    Licensed under the Apache License, Version 2.0 (licences/GNM-LICENSE.txt, the LICENSE file of the GNM repository).

The tongue in both files (its mesh and the expression components that move it) was adapted by Google from tongue animation meshes by Salvador Medina, as the "Third-Party Component Licenses" part of the GNM repository's LICENSE file states:

    Tongue animation meshes
    Copyright (c) 2022 Salvador Medina
    Licensed under the MIT License (licences/Medina-tongue-MIT.txt, the full text; also at the end of licences/GNM-LICENSE.txt).

Neither upstream source carries a NOTICE file. Please cite the technical report when you use the model: S. Ploumpis et al., "GNM Head: A Generative aNthropometric Model of the human head", 2026, arXiv:2607.23687.

Changes made by NodeAgentc, Inc. (Apache-2.0, section 4(b)):

- converted from NumPy archives into the F3GNM format; no array was unpickled; every float value is copied bit for bit (no quantization);
- the identity and expression bases are stored sparse: per component, only the vertices whose delta is not zero (a delta of zero of either sign is left out, which changes no evaluation);
- the vertex groups and the joint regressor are stored sparse (zero values left out);
- not carried: the triangle and triangle texture coordinate arrays (they are the quads split into corners (0, 1, 2) and (2, 3, 0), checked equal before conversion, and frg-gnm derives them), and the pose corrective regressor (every value is zero in v4.0; frg-gnm does not apply pose correctives);
- the landmark text and the two decoders (kernels, biases, activations, latent and condition sizes) are stored in binary sections of the files; the decoders only in `gnm-head.f3gnm`, the variant they were trained for;
- added by NodeAgentc, Inc.: the META section (names, counts, the source with its hashes, and what was left out).

The model was learned from Google's database of 3D scans. Its model card notes that the training data uses binary gender categories and four broad demographic groups that do not represent every gender identity or the full diversity of the world's population. GNM publishes no youngest age for its scans, and its predictors' evaluation cards group subjects from 13 years up, so its identity space can reach faces that do not read as adult. form3d makes no person under 18: `frg-gnm` keeps every identity it evaluates within a stated range of adult facial proportions and offers no age control (its README, "Adults only"). A program that reads these files itself must hold its own limit.

## Not used

No GNM prediction model, LiteRT mapper, texture or demo asset is inside this archive, and no GNM code: frg-gnm's Rust code, which ports parts of GNM's Python code, carries its own notice in form3d.
