# form3d-bodies notice

form3d-bodies
Copyright 2026 NodeAgentc, Inc.

This archive holds body data for form3d's `frg-body`, converted from two upstream sources, each under its own licence. The text files of the pack (`README.md`, `NOTICE.md`, `bodies.json`, and `sliders.json`, the slider table NodeAgentc, Inc. authored, which holds no upstream data) and the conversion tool that made the data (`convert.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`). Installing this pack is optional: an app downloads it when the user asks for a body, and the files come to the user under the licences below.

## Momentum Human Rig v1.2.2

`bodies/mhr-lod1.f3body` and, since 0.3.0, `bodies/mhr-lod0.f3body` are derived from the Momentum Human Rig (MHR) v1.2.2 release bundles `mhr-assets-v1-common.zip` (`rig.npz`), `mhr-assets-v1-lod1.zip` (`lod1.npz`) and `mhr-assets-v1-lod0.zip` (`lod0.npz`), https://github.com/facebookresearch/MHR, and the expression names in `mhr/face_expression.py` at commit eaa6b64.

    Momentum Human Rig
    Copyright (c) Meta Platforms, Inc. and affiliates.
    Licensed under the Apache License, Version 2.0 (licences/MHR-LICENSE.txt, the LICENSE.txt the bundles carry).

The bundles carry no NOTICE file. Changes made by NodeAgentc, Inc. (Apache-2.0, section 4(b)):

- converted from NumPy archives into the F3BODY format; no array was unpickled;
- the 45 identity and 72 expression blend shapes and the 3000 pose corrective blend shapes are stored sparse (only vertices that move) with a 16-bit integer per coordinate and one scale per shape, so each value differs from the published float by at most half a step (the largest step of any shape is about 0.001 mm);
- skin weights are stored as 16-bit fractions and renormalized on reading;
- the joints' rest positions and rotations are computed from the published offsets and prerotations (checked against the published inverse bind pose);
- the parameter transform keeps the 204 model parameter columns that hold values;
- added by NodeAgentc, Inc.: a joint regressor (the 24 nearest rest vertices of each joint, weighted by inverse squared distance) so the skeleton follows the identity shape, the crown vertex set for the height pin, and the joint roles and foot joints the pose presets and planting use;
- not carried: the parameter limits, the FK schedule (frg-body orders joints by parent), the FBX and TorchScript files, and the LOD bundles other than LOD 0 and LOD 1;
- LOD 0 (since 0.3.0) is converted the same way as LOD 1, with 32-bit vertex indices in its sparse shapes because it has more than 65,536 vertices.

The units stay MHR's centimetres; frg-body converts to metres.

## MPFB2 (MakeHuman) assets

`bodies/mpfb2.f3body` is derived from the MPFB2 assets at commit 2323214 of https://github.com/makehumancommunity/mpfb2 (`src/mpfb/data`): the hm08 base mesh `3dobjs/base.obj`, the game engine rig `rigs/standard/rig.game_engine.json` and its weights, `targets/macrodetails/macro.json`, the macro targets, 17 pairs of regional targets and, since 0.2.0, 264 face targets from `targets/cheek`, `chin`, `ears`, `eyebrows`, `eyes`, `forehead`, `head` (all but the four `head-trans-*` moves), `mouth` and `nose`.

    MakeHuman and MPFB2 assets
    Released under CC0 1.0 Universal (licences/MPFB2-LICENSE.ASSETS.md) in September 2020 by the copyright holders
    at that point: Data Collection AB, Joel Palmius and Jonas Hauquier. http://www.makehumancommunity.org

Since 0.3.0 the file also holds the macro targets of `targets/macrodetails/height` and `targets/macrodetails/proportions` (each by gender, age, muscle and weight), the breast cup size and firmness corners of `targets/breast` (female, by age, muscle and weight), and the regional pairs `torso-scale-depth`, `torso-scale-horiz`, `measure-napetowaist-dist`, `torso-muscle-pectoral`, `hip-scale-horiz`, `breast-dist`, `breast-point`, `breast-trans`, `breast-volume-vert`, the left and right `lowerarm-fat`, `hand-scale`, `hand-fingers-length`, `leg-valgus` and `foot-scale-depth`, `measure-wrist-circ` and `measure-ankle-circ`; the baby corners are no longer converted, so no shape in the file builds a body younger than MakeHuman's child corner, and frg-body never evaluates an age below 18 years; and a parameter transform added by NodeAgentc, Inc. gives every joint a rotation channel per axis.

CC0 asks for nothing; the credit is given anyway. What the conversion did: kept the body vertices and the joint cube vertices that place the rig's joints, averaged the three ancestry targets of each gender and age corner with equal weights, kept the 72 universal gender, age, muscle and weight corners, the 17 regional pairs and the 264 face targets (each its own shape in the group `face`, which form3d's `frg-facesolve` uses as the face basis), stored every target sparse with 16-bit quantization, and stored the skin weights as 16-bit fractions. MPFB2's add-on code is GPL-3.0 and was never read, run or taken; only its CC0 data files were read, as data.

## Not used

No SMPL, SMPL-X, FLAME, Basel Face Model, Epic MetaHuman data, Anny's SMPL-X topology, scans under noncommercial terms, or any file the form family's provenance record excludes. MHR's and MPFB2's code is not inside this archive.
