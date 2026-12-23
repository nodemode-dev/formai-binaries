# form3d-poses notice

form3d-poses
Copyright 2026 NodeAgentc, Inc.

This archive holds poses for form3d's `frg-pose`, adapted from the Ellie Pose Library of Blender Studio. The text files of the pack (`README.md`, `NOTICE.md`, `library.json`, `licences/README.md`) and the tools that made the data (`convert.py`, `bake/` and `pack.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`). `poses.json` and `neutral.json` are under CC-BY, as the library they are adapted from. Installing this pack is optional: an app downloads it when the user wants the poses, and the files come to the user under that licence.

## The credit an app shows

Every app that offers these poses shows this line in its About panel (it is `credit.line` in `poses.json`, `PoseLibrary::credit` in frg-pose) and carries the section below in its own notices:

> Poses: Ellie Pose Library v2.0.0 by Blender Studio (https://studio.blender.org/projects/sprite-fright/ellie/), copyright Blender Foundation, CC-BY (the source names no version; licence: https://creativecommons.org/licenses/by/4.0/); retargeted onto our bodies by NodeAgentc, Inc.

## Ellie Pose Library

Ellie Pose Library v2.0.0 (`ellie-pose-library-v2.0.0.zip`), by Blender Studio, copyright Blender Foundation. https://studio.blender.org/projects/sprite-fright/ellie/. Licence: CC-BY. The files state the licence as "License: CC-BY" and give no version; `licences/README.md` quotes what they say. The Creative Commons Attribution licence in its current version, which we link because the source names none, is at https://creativecommons.org/licenses/by/4.0/. Neither Blender Studio nor the Blender Foundation endorses this pack or the apps that use it.

Changes made by NodeAgentc, Inc.:

- the 37 full-body, hand, face, eye and mouth pose assets were evaluated on the library's rig, and the resulting deform bones' rotations from rest and face landmark moves were read; the control values, keys, rig, constraints and scripts are not carried;
- the rotations were retargeted onto the adult MHR and MPFB2 bodies and the adult realistic and stylized base meshes of form3d-basemeshes: elbows and knees set on those bodies' own hinges, a foot's extreme turn-out shared with the hip, finger, neck, spine, clavicle and wrist turns brought within human joint limits, the neck and the thumb's base taking up part of the head's and the thumb's;
- the face, eye and mouth poses, and the faces of the full poses, were restated as values of form3d's face controls; sixteen of them were then changed by eye (`reviewed` in `library.json`), and the two eyes of a full pose look the same way;
- the poses were renamed, and "wissle" is spelled "Whistle".

Not carried: the character. Her mesh, hair, clothes, textures, shape keys, bone lengths and proportions, and the animation in the file, are not in this pack, and nothing here draws or measures her. The neutral skeleton in `neutral.json` holds the directions of a T-pose and no lengths. The asset "Ellie ponytail default" is left out because it poses only her hair.

## Not used

No Mixamo, AMASS, SMPL or other pose data, and no Epic MetaHuman data. Blender's Python module (bpy, GPL) read the file once, outside the build; no part of it is in this pack or in form3d.
