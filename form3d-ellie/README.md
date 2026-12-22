# form3d-ellie

Ellie, the character of Blender Studio's Sprite Fright, rigged, textured and animated, for the Form apps. It is data, not code; it does not go inside the form3d source archive or any app's installer: an app downloads it when the user wants it, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their own licences (`NOTICE.md`).

> Ellie from Sprite Fright, (c) Blender Foundation / Blender Studio, CC-BY; converted to glTF and given a bodysuit by NodeAgentc, Inc.

An app that offers her must show that line in its About panel.

| Tag | Assets |
| --- | --- |
| `form3d-ellie-<version>` | `form3d-ellie-<version>.tar`, `form3d-ellie-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-ellie-<version>/
  characters/ellie.glb              with her ponytail
  characters/ellie_short_hair.glb   with short hair
  index.json                        what an app reads: credit, garments, parts, clips, bone map, height
  thumbnail.png                     512 x 640
  ellie.json, NOTICE.md, LICENSE, licences/README.md, README.md
```

Both files are plain glTF 2.0 with no extension: metres, Y up, facing +Z, standing on the floor in a T-pose, 1.29 m to the top of her head. 504 bones, four influences a vertex, up to 24 morphs a part, 39 clips at 24 frames a second, textures of at most 2048 pixels.

## Her parts

Every garment is its own named mesh, listed under `garments` in `index.json` with the body regions it covers: jacket (with its buttons and pins), shorts, boots and socks, neckerchief, waist bag, watch, earrings. An app may hide, swap, edit or replace any of them, as with any character.

Under them is `Ellie_body`, one mesh with two surfaces: skin (arms, hands and legs) and a plain, opaque, closed grey bodysuit from the neck to the upper thigh with short sleeves. The original has nothing under the clothes; the bodysuit gives new garments a complete surface to sit on and collide with. It moves with the same bones and does not show while the jacket and shorts are on. Its hems sit just inside theirs, at 0.548 m and 0.183 m out along each arm.

`depicts: "minor"` and `shape_sliders: false` are information: she is written as a teenager, and she has no parametric body for the body sliders to drive.

## Clips

"Idle" loops (330 frames). The other 38 are the pose library's poses, each held as a short clip. "Idle" and the five full poses set every bone and morph that any clip moves, so they can follow any clip without a reset. A hand, face, eye, mouth or hair pose sets only what its own category moves, so it can be layered over a full one; to show it alone after a clip of another category, return to the default pose first. The hand poses are for the left hand, as in the library, and the hair pose does nothing visible with short hair.

## Retargeting motion onto her

`bone_map` names her bones by frg-motion's slots. `followers` lists bones the rig cuts in segments side by side: give each the rotation of the bone it names. Her corrective morphs are driven by her own clips, so a retargeted motion plays without them.

## Making it

```
python3.11 -I form3d-ellie/build.py ellie_GLB_glTF.zip form3d-ellie/dist/built
python3 form3d-ellie/pack.py
python3 form3d-ellie/pack.py --check --text-only
python3 form3d-ellie/pack.py --verify form3d-ellie/dist/form3d-ellie-<version>.tar
```

The first step is offline: Python 3.11 with the bpy 5.0.1 wheel and numpy in a scratch environment, and the owner's zip, whose SHA-256 `ellie.json` pins.

## Cutting a new version

Change the tools or `ellie.json`, bump `version`, add the `CHANGELOG.md` section, commit, build, look at her with and without garments, pack, and commit the record last. After the merge create a draft release named by the tag with the archive (`gh release create form3d-ellie-<version> --draft form3d-ellie/dist/form3d-ellie-<version>.tar`), then push the tag. The workflow checks the draft against the record and publishes it. A published tag is never replaced.

## Licence

The character files and the thumbnail: CC-BY, (c) Blender Foundation / Blender Studio, changed as `NOTICE.md` lists. Everything else: Apache-2.0, Copyright 2026 NodeAgentc, Inc.
