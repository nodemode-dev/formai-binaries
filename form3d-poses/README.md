# form3d-poses

A pose library for the Form apps' bodies: Blender Studio's Ellie Pose Library (CC-BY) restated for form3d's `frg-pose` and retargeted onto the MHR and MPFB2 bodies and the realistic and stylized form3d-basemeshes bodies. 5 full-body poses, 7 hand poses, 9 faces, 7 eye poses and 9 mouth poses. It is data, not code; it does not go inside the form3d source archive or any app's installer: an app downloads it when the user wants it, checks it against the SHA-256 record it carries, and by installing it the user receives the files under their own licences (`NOTICE.md`).

> Poses: Ellie Pose Library v2.0.0 by Blender Studio (https://studio.blender.org/projects/sprite-fright/ellie/), copyright Blender Foundation, CC-BY (the source names no version; licence: https://creativecommons.org/licenses/by/4.0/); retargeted onto our bodies by NodeAgentc, Inc.

An app that offers these poses must show that line in its About panel.

It holds poses only. The character the library was made for, her mesh, textures and proportions, is not here in any form.

| Tag | Assets |
| --- | --- |
| `form3d-poses-<version>` | `form3d-poses-<version>.tar`, `form3d-poses-<version>.json` (the record), `SHA256SUMS` |

## What is inside

```
form3d-poses-<version>/
  poses.json            the library frg_pose::PoseLibrary reads
  neutral.json          the same poses on a skeleton of directions, for retargeting onto another skeleton
  library.json          the version, the credit, the pinned source, the face values set by eye
  NOTICE.md, LICENSE, licences/README.md, README.md
```

| Category | Poses |
| --- | --- |
| Full | Angry (leaning in, pointing), Cheerful (a leap), Relaxed (hand on hip), Scared (one heel off the floor), Waving |
| Hands (authored on the left, mirrored for the right) | Fist, Fist 2, Narrow, Relaxed, Relaxed 2, Spread, Claw |
| Face | Annoyed, Awkward, Default, Excited, Scared, Scared 2, Squint, Suspicious, Whistle |
| Eyes (brows and lids) | Angry, Closed, Concerned, Content, Relaxed, Scared, Squint |
| Mouth | Aa, Ee, Eh, Oo, Uu, Smile closed (teeth together, lips parted), Smile closed 2 (lips together), Smile open, Squeeze |

Left out: "Ellie ponytail default", which poses only the character's hair.

## What to expect of each

- Full and hand poses: every rotation is within form3d's joint limits for its base. Feet that stand are put on the floor of the body the pose is applied to; the leap keeps its height above it (0.303 leg lengths).
- Some fingers curl further on the source than a hand can (fists, the closed hands of Angry and Waving on MHR): they stop at the joint's limit. MHR's clavicles and upper spine turn less than the leap asks; the arms still point where they should.
- Faces are fitted to 72 controls from 23 landmarks and are an approximation of a cartoon face on an adult one. `residual` is the share of the landmark movement the controls leave, from 0.20 (Smile, closed) to about 1; poses marked `reviewed` were set by eye where the fit folded the skin or lost the expression, and read better than their residual says.
- MPFB2 and the base meshes have no expression controls in form3d, so face, eye and mouth poses (and the faces of the full poses) do nothing on them. They work on MHR, and on any head that takes frg-facesolve's controls.

## Formats

Both files are JSON, `format` 1; `frg-pose` refuses another.

`poses.json`: `name`, `credit` (`title`, `author`, `licence`, `licence_url`, `source`, `changes`, `line`), `scopes` (the face controls eye and mouth poses own), `poses`, and `targets`. A pose has `id`, `name`, `category`, `tags`, `side`, `covers`, for a full pose `planted` (left, right) and `lift`, and where it has a face `face` (`controls` 0 to 1, `gaze` in degrees per eye), `residual` and `reviewed`. `targets` holds, per base (`mhr`, `mpfb`, `body-female-realistic`, `body-male-realistic`, `body-female-stylized`, `body-male-stylized`), per pose and per joint, the rotation from the joint's rest in its rest local frame (x, y, z, w).

`neutral.json`: `credit` (the same line), `skeleton` (name, parent, slot in `frg_motion::SLOTS`, unit direction from the parent at rest; Y up, Z forward, X to the left; no lengths) and `poses` with each covered joint's rotation from rest in the world frame, a full pose's stance in leg lengths, and face landmark moves as fractions of a rest distance of the same region (`face_scales`).

## How an app uses it

1. Carry a copy of the record. When the user wants the poses, download `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-poses-<version>/form3d-poses-<version>.tar`, check its SHA-256 against the record, and unpack the top folder into the app's data folder. If the hash differs, nothing is installed. `FORM3D_POSES_ARCHIVE=/path/to/form3d-poses-<version>.tar` makes the app use a local archive, still checked.
2. Read `poses.json` with `frg_pose::PoseLibrary::from_bytes`; list with `categories` and `list`; apply with `full`, `hand` and `face`.
3. Show `credit.line` in the About panel, with `credit.licence_url` as a link where the panel can hold one.
4. For a skeleton `targets` does not have: `PoseSource::from_bytes` on `neutral.json`, `frg_motion::bake_poses(&source, &skeleton, &name_map)`, then `PoseLibrary::add_target`.

## Making it

| Path | What it is |
| --- | --- |
| `convert.py` | the .blend to `neutral.json`, with the bpy 5.0.1 wheel on Python 3.11 in a scratch environment; checks the zip's SHA-256; runs none of the file's scripts |
| `bake/` | `neutral.json` and `library.json` to `poses.json`, a small Rust program on form3d's own crates, given an unpacked form3d-bodies and form3d-basemeshes |
| `pack.py` | checks and packs the committed text, writes the record |

```
python3.11 -I form3d-poses/convert.py ellie-pose-library-v2.0.0.zip [--check]
cargo run --manifest-path form3d-poses/bake/Cargo.toml -- <form3d-bodies folder> <form3d-basemeshes folder> [--check]
python3 form3d-poses/pack.py --check
```

The first two are offline steps for whoever changes the library, and both are deterministic. Their output is text in git, so the third, which is what the workflow runs, needs nothing but the commit.

## Cutting a new version

Change the tools or `library.json`, run the two steps, look at every pose on every body, bump `version`, add the `CHANGELOG.md` section, commit, run `python3 form3d-poses/pack.py`, and commit the record last. After the merge push the tag `form3d-poses-<version>`; the workflow checks and publishes it. A published tag is never replaced.

## Licence

`poses.json` and `neutral.json`: CC-BY, Blender Studio, copyright Blender Foundation, changed as `NOTICE.md` lists. Everything else: Apache-2.0, Copyright 2026 NodeAgentc, Inc.
