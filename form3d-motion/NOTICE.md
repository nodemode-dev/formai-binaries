# form3d-motion notice

form3d-motion
Copyright 2026 NodeAgentc, Inc.

This archive holds motion data for form3d's `frg-motion`, converted from the Microsoft Rocketbox Avatar library. The text files of the pack (`README.md`, `NOTICE.md`, `motion.json`) and the conversion tools that made the data (`convert.py` and `pack.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`). Installing this pack is optional: an app downloads it when the user wants motion, and the files come to the user under the licence below.

## Microsoft Rocketbox

`clips/`, `maps/rocketbox.f3map` and `index.f3midx` are derived from the animation clips of the Microsoft Rocketbox Avatar library (the folders `all_animations_max_motextr_static`, `..._xy` and `..._xyz`) and the bind poses of its `Female_Adult_01` and `Male_Adult_01` avatars, https://github.com/microsoft/Microsoft-Rocketbox.

```
MIT License

Copyright (c) 2020 Microsoft

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

The same text is `licences/ROCKETBOX-LICENSE.md`, the upstream `LICENSE.md` byte for byte.

Changes made by NodeAgentc, Inc.:

- the FBX clips were sampled once, outside this repository, at their own 30 fps into a neutral JSON restatement (local rotations and translations per frame, in metres); this pack converts that restatement, never the FBX files;
- each clip is written in our F3CLIP format: rotations packed into 48 bits (at most about 0.008 degrees from the sampled value), translations as 16-bit steps over each track's range (the step is at most 0.12 mm);
- the bind of each clip is set to its avatar's bind pose (the rotations and root height of `Female_Adult_01` or `Male_Adult_01`) with the clip's own bone lengths, in place of the clip's first frame;
- left out: the `Bip01 Footsteps` dummy, the facial bones (lips, tongue, cheeks, brows, lids, masseters, nose; the head end, eyes and jaw are kept), and the rotation of end sites; the six end sites with a scale of -1 keep no scale;
- added by NodeAgentc, Inc.: a name map of the Rocketbox skeleton onto frg-motion's slots, and an index with a category guessed from each clip's name;
- not carried: the avatars' meshes, textures and blend shapes, and every child avatar.

## Not used

No Mixamo, AMASS, SMPL, CMU or other motion data, no Epic MetaHuman data, and no clip, mesh or texture of the Rocketbox child avatars.
