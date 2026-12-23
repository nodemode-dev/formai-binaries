# form3d-basemeshes notice

form3d-basemeshes
Copyright 2026 NodeAgentc, Inc.

This archive holds base meshes for form3d's `frg-basemesh`, converted from Blender Studio's Human Base Meshes. The text files of the pack (`README.md`, `NOTICE.md`, `basemeshes.json`) and the tools that made the data (`convert.py`, `joints.json` and `pack.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`).

## Blender Studio Human Base Meshes

`index.json`, `meshes/`, `export/` and `thumbnails/` come from the asset bundle "Human Base Meshes" version 1.4.1 by Blender Studio and the Blender community, dedicated to the public domain under CC0 1.0 Universal (`licences/CC0-1.0.md`). Every asset in the bundle carries the licence CC0 in its own metadata, and the bundle's README says that all provided assets are public domain under CC0. CC0 asks for no credit; the authors are named here and in each entry because their work deserves it:

- Dan Ulrich: the realistic bodies, heads, hand, foot, eye, and teeth and gums.
- Julien Kaspar: the stylized bodies, head, hand, foot, eye, and teeth and gums, and, with Paul Kotelevets, the realistic primitive bodies and the primitive head.
- Paul Kotelevets: the primitive bodies, the generic and planar heads, the skeleton and, with Tonatiuh de San Julián, the realistic skull.
- Tonatiuh de San Julián: the planar skull and, with Paul Kotelevets, the realistic skull.

The stylized bodies are based on the open source characters Rain (female) and Snow (male) of Blender Studio. The bundle also holds a leftover note about the Rain rig, which is published under Creative Commons Attribution 4.0 with the attribution "(c) Blender Foundation | cloud.blender.org". The rig is not in the bundle and not in this pack, and the meshes based on Rain are marked CC0 by Blender Studio; the credit is repeated here so that it is never missing.

Changes made by NodeAgentc, Inc.:

- the meshes were read once with Blender's Python module, outside this repository, and written in our own F3BASE format, with a GLB and an OBJ of each cage; no part of Blender is in this pack;
- axes turned from Z up to Y up, facing +Z, and the display offset of each asset removed; no scale was changed;
- mirror modifiers applied, mirrored parts given outward-facing polygons, and vertices no face uses left out;
- the finest multiresolution or subdivision level stored as 16-bit offsets from the linear refinement of the cage (the largest rounding error is under a micrometre);
- parts renamed, and entries given our own names and descriptions;
- the generic head's nine shape keys renamed, and the two that depict children marked as such; the stylized head marked as a child's and the stylized female bodies as young-looking;
- the two stylized female bodies given a plain fitted base layer from the neck base to mid thigh in place of the surface the bundle has there, with its own face set and material;
- added: joint and marker positions for the two realistic and the two stylized bodies, as means of cage vertices, and skin weights for their cages.

The thumbnails are the bundle's own files, unchanged, except those of the two stylized female bodies, which `convert.py` draws.

Blender is a registered trademark of the Blender Foundation. This pack is not made, endorsed or supported by the Blender Foundation or Blender Studio.

## Not used

No other Blender Studio asset, and no file of the Rain or Snow character rigs.
