# form3d-ellie notice

form3d-ellie
Copyright 2026 NodeAgentc, Inc.

The text files of this pack (`README.md`, `NOTICE.md`, `ellie.json`, `index.json`, `licences/README.md`) and the tools that made it (`build.py`, `dress.py`, `glb.py` and `pack.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`). The character files and the thumbnail are under CC-BY, as the character they are adapted from. Installing this pack is optional: an app downloads it when the user wants it, and the files come to the user under that licence.

## The credit an app shows

Every app that offers her shows this line in its About panel (it is `credit.line` in `index.json`) and carries the section below in its own notices:

> Ellie from Sprite Fright, (c) Blender Foundation / Blender Studio, CC-BY; converted to glTF and given a bodysuit by NodeAgentc, Inc.

## Ellie from Sprite Fright

Ellie, by Blender Studio, (c) Blender Foundation / Blender Studio, https://studio.blender.org/projects/sprite-fright/ellie/, from `ellie_animation.blend` (Ellie Pose Library v2.0.0). Licence: CC-BY. The upstream files give no version of the licence; `licences/README.md` quotes what they say. Neither Blender Studio nor the Blender Foundation endorses this pack or the apps that use it.

Changes made for the owner, NodeAgentc, Inc.:

- converted from Blender to glTF: subdivision applied, materials baked to textures, the production rig reduced to 504 bones with at most four influences a vertex and corrective morphs, the idle animation and the 38 library poses written as clips;
- a plain grey bodysuit added to the body mesh as a surface of its own (neck to upper thigh, short sleeves), because the original has no body under the clothes; 260 triangles of arm and thigh skin under it removed;
- 59 of 61 materials (58 of 60 with short hair) marked solid instead of blended, as their textures are; one, a badge, is cut out;
- channels that hold the default pose added to the clips, so that none keeps what the clip before it left; the poses are the same;
- an index with parts, garments, clips and a bone name map, and a thumbnail, added.

Her look with all her clothes on is unchanged.

## Not used

Nothing of the film's other characters or assets. Blender's Python module (bpy, GPL) ran the conversion outside the build; no part of it is in this pack or in form3d.
