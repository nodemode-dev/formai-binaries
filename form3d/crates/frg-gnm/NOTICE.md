# frg-gnm notice

frg-gnm
Copyright 2026 NodeAgentc, Inc.
Licensed under the Apache License, Version 2.0.

Parts of this crate are ported from the GNM code of Google LLC, https://github.com/google/GNM at commit 84f17b668ce1dc41722fe9ab3ee6a7be75dd7ff7, which carries this notice in each source file:

    Copyright 2026 Google LLC

    Licensed under the Apache License, Version 2.0 (the "License");
    you may not use this file except in compliance with the License.
    You may obtain a copy of the License at

        https://www.apache.org/licenses/LICENSE-2.0

    Unless required by applicable law or agreed to in writing, software
    distributed under the License is distributed on an "AS IS" BASIS,
    WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
    See the License for the specific language governing permissions and
    limitations under the License.

The GNM repository carries no NOTICE file. What was ported, rewritten in Rust by NodeAgentc, Inc. (Apache-2.0, section 4(b)):

- `src/eval.rs`: the bind pose, the bind-pose joints, Rodrigues' formula with its 1e-8 floor, forward kinematics and linear blend skinning of `gnm/shape/gnm_common.py` and `gnm/shape/gnm_xnp.py`, without the pose correctives (not applied) and without the bone-aligned rotation frame and deformation rig (the v4.0 weights use neither); the area-weighted normals of `gnm_numpy.py`; the landmark evaluation of `gnm_landmarks.py`.
- `src/mesh.rs`: the vertex group expressions of `gnm_xnp.py` and the UDIM tile table and assignment of `gnm/shape/gnm_udim.py`.
- `src/pack.rs` and `src/sampler.rs`: the dense ReLU decoder of `gnm/shape/semantic_sampler.py`, its class labels and the blend of class weights; the latent draw is our own seeded generator.
- `src/openxr.rs`: the regularised least-squares conversion of `gnm/shape/conversion/openxr/openxr_to_pca/expression_basis_conversion.py` and the group selection of `openxr_to_pca_converter.py`, computed in double precision from sparse bases.

The model data (GNM Head v4.0 weights, the head_sparse_68 landmarks and the sampler decoders, Apache-2.0, Google LLC) is not in this crate: it ships in the form3d-gnm data pack with its own notice. That model's tongue, which `src/mouth.rs` draws, was adapted by Google from tongue animation meshes by Salvador Medina, which the GNM repository's LICENSE file licenses under the MIT License:

    Copyright (c) 2022 Salvador Medina

The full MIT text travels with the data (`licences/Medina-tongue-MIT.txt` in form3d-gnm). An app that offers the GNM head names both in its About panel: "GNM Head, Copyright 2026 Google LLC, Apache-2.0; tongue adapted from meshes Copyright (c) 2022 Salvador Medina, MIT".
