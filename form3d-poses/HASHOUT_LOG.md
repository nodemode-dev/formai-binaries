# HASHOUT_LOG · form3d-poses

Living context log for `form3d-poses/`. The reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-poses/
├── library.json         the version, the reader, the credit, the face values set by eye, the pinned source
├── convert.py           the .blend to neutral.json (offline, bpy)
├── neutral.json         turns from rest on a skeleton of directions, face landmark moves
├── bake/                neutral.json to poses.json (offline, form3d's crates)
├── poses.json           what frg-pose reads
├── pack.py              check, pack, record; --check
├── records/             form3d-poses-<version>.json
├── licences/README.md   what the upstream files say about their licence
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · poses only; why the converted text is in git; the licence and its missing version
- convert.py · deform bones, not controls; the rig must be in the view layer; no scripts; what is measured; no lengths
- bake/src/main.rs · the base meshes, one target each; which body, which feet, the leap
- bake/src/face.rs · the fit, its caps, what was set by eye and why
- library.json · names and what was left out

## the pack as a whole

### poses only
- refers-to: convert.py; neutral.json; NOTICE.md
- kind: decision
- logged: v0.1.0 · 2026-12-21

The source character is written as a teenager and no body, preset or asset of the family may depict or produce a person under 18. So the pack carries turns and fractions: no mesh, texture, bone length, height or face shape. The first plan was to ship the source skeleton's rest frames as a clip skeleton, which would have carried her proportions; `neutral.json` holds unit directions instead, and `frg_motion::bake_poses` gives them the target body's own lengths. The face landmark moves are divided by a rest distance of their own region, so a cartoon's eye size or mouth width does not come through either. No render of the character was made; every pose was judged on the adult MHR and MPFB2 bodies.

### why the converted text is in git
- refers-to: pack.py; ../.github/workflows/form3d-poses.yml
- kind: decision
- logged: v0.1.0 · 2026-12-21

A runner cannot rebuild this from upstream: the zip was supplied by the owner, with no address a workflow is known to be able to fetch, and the step needs bpy. form3d-motion answers that with an archive the owner uploads to a draft, because its data is 82 MB. This library is 110 KB of JSON, so both converted files are committed, as form3d-groom's recipes are, and `pack.py --check` rebuilds the archive byte for byte from the commit alone. `convert.py --check` and the bake's `--check` prove the two offline steps where their inputs are.

### the licence and its missing version
- refers-to: licences/README.md; library.json :: credit
- kind: decision
- logged: v0.1.0 · 2026-12-21

The .blend's two README text blocks say "License: CC-BY" and nothing more; the 38 pose assets have empty author, licence and copyright fields; Blender Studio's remixing page says CC-BY with copyright by the Blender Foundation, without a version. We record exactly that and do not write 4.0 as if it were stated. The licence asks for its text or a link where a person sees the credit, so the line links the current version's address and says beside it that the source names no version (`licence_url` holds the address alone). blender.org's demo files page was not read. The credit is one string in `library.json`; the bake copies it into `poses.json` and the converter into `neutral.json`, and `pack.py` refuses to pack unless `NOTICE.md` and `README.md` hold it too, so an app reads its About line from the data.

## convert.py

### deform bones, not controls
- refers-to: convert.py :: Rig.apply, rotations, aimed
- kind: decision
- logged: v0.1.0 · 2026-12-21

The rig is a production control rig (1,867 bones, 312 of them deforming, IK, stretch, action and shrinkwrap constraints, 3,216 drivers), and a full pose keys 463 controls. Each asset's keys are set on the controls and the evaluated deform bones are read as `W = R_pose R_rest^-1` in the world frame, which does not depend on any bone's own axes. Limbs are two stretchy deform bones each: the twist comes from the one nearer the joint that matters (the far half of the upper arm, forearm and thigh, the near half of the shin) and the swing is corrected to the joint-to-joint direction. Every keyed value is constant over its curve; the converter stops if one is not.

### the rig must be in the view layer
- refers-to: convert.py :: Rig
- kind: fix
- logged: v0.1.0 · 2026-12-21

The first pass read values that did not change between poses (a knee 41.7 degrees in every pose, hands included): the library's rig is in no visible collection, and Blender then evaluates only the bones something visible needs, leaving the rest as saved. Linking the rig into the scene collection evaluates all of it. At rest every body bone now reads 0.0 degrees.

### no scripts
- refers-to: convert.py :: Rig
- kind: decision
- logged: v0.1.0 · 2026-12-21

The file holds two scripts (the rig's interface and a hair helper). It is opened with scripts off. Every scripted driver is a simple expression that Blender evaluates by itself; the converter checks that and stops otherwise. Settings that no key of a pose sets (the IK and FK switches) keep the values saved in the file, which are the ones the hand poses were made with.

## bake/src/main.rs

### the base meshes, one target each
- refers-to: bake/src/main.rs :: main; ../form3d/crates/frg-basemesh/src/rig.rs
- kind: decision
- logged: v0.1.0 · 2026-12-21

The realistic form3d-basemeshes bodies are the default characters and the stylized ones a choice beside them, so their rotations ship here and an app does nothing for them. Rotations are from each joint's rest, and the bodies rest differently (the arms 21, 27 and 38 degrees from hanging), so each has its own target under its entry id. Looked at on all four, every full pose from the front, the side and the back and every hand pose: they read as their names. Held back by the limits: the hands of Relaxed, Scared, Cheerful and Waving by up to 38 degrees on the realistic bodies and 59 on the stylized ones (a wrist without a forearm twist joint), and the fingertips of the fists as on MHR. `convert.py`'s reading was checked against the owner's own conversion of the .blend with Blender 5.3.1: of the 365 joint rotations of the full and hand poses, 364 agree within 0.43 degrees and most within 0.02; the pelvis of Cheerful differs by 1.63, because the rig shears that bone by 3.6 degrees and glTF cannot hold a shear.

### which body, which feet, the leap
- refers-to: bake/src/main.rs :: pose_row; ../form3d/crates/frg-motion/src/poses.rs
- kind: decision
- logged: v0.1.0 · 2026-12-21

The rotations are baked on each base's default body at 1.75 m through `frg_motion::bake_poses` (its log has the method). A foot whose ankle is within 0.05 leg lengths of its rest height is planted; `PoseLibrary::full` puts planted feet on the floor of whatever body it is given. Cheerful has both feet well above the floor (0.30 and 0.64 leg lengths): it is a leap, stored as `lift`, not grounded. Measured with form3d-bodies 0.3.0 at 1.75 m and on heavy bodies at 1.55 m: both soles of Angry, Relaxed and Waving within 0.1 mm of the floor, Scared on one foot at 0.0 mm. Mirrored poses match the reflected original within 0.2 mm on MHR and MPFB2, and on the base meshes to the 2.3 and 2.7 mm by which the scans themselves are uneven. The first bake had Scared 18 mm off on MPFB2, wrongly put down to a wrist at its limit: the chest's limit frame leaned toward a clavicle (frg-pose's log), and every base was baked again after the fix, which moved MHR's joints by up to 5 mm, MPFB2's by 2 and the base meshes' by up to 43.

## bake/src/face.rs

### the fit
- refers-to: bake/src/face.rs :: Fit, FITTED, OPPOSED
- kind: decision
- logged: v0.1.0 · 2026-12-21

Bounded least squares by coordinate descent: 23 landmark moves (brows, lids, cheeks, nostrils, lips, mouth corners, chin) and the jaw's angle against each control's effect on the same landmarks of MHR's default head, each as a fraction of its own region, with a small pull toward fewer and smaller controls. On MHR the brow and lid landmarks are the vertices the brow and lid controls move most. A first fit over all 64 non-gaze controls gave a smaller residual by setting pairs against each other (mouth shifted left and right at once, lips pressed and funnelled), which the face rig nets out or which folds the skin. So the fit uses only controls the landmarks can tell apart, keeps the stronger of each opposed pair and solves again, and caps each control where the MHR mouth starts to fold. A lid 0.8 shut is shut.

### what was set by eye
- refers-to: library.json :: reviewed
- kind: decision
- logged: v0.1.0 · 2026-12-21

Looking at every face on MHR, sixteen did not read as their names or folded at a mouth corner: the open mouths (Excited, Smile open, Cheerful, Waving, Scared) where the source mouth slides far to one side of the face, the vowels, whose mouth corners the fit pulled down with the jaw, Whistle, Squint, Suspicious, Smile closed 2 and Squeeze, and the scared eyes, too weak on an adult lid. Their eye or mouth values were set by hand and looked at again; `reviewed` in `library.json` holds them and the bake applies them after the fit. Their residuals are measured the same way and are larger, since the point was not to copy the landmarks. The gaze of a full pose is the mean of the two eyes: the source's eyes diverge by up to 11 degrees, which an adult's do not. The other categories never turn the eyes.

## library.json

### names and what was left out
- refers-to: convert.py :: POSES, SKIPPED
- kind: decision
- logged: v0.1.0 · 2026-12-21

Ids are category and name (`hand_fist`, `eyes_closed`), names drop the character's, "wissle" and "eymask" are corrected, and `neutral.json` keeps each asset's upstream name. "Ellie ponytail default" is left out: it moves only her hair. "Scared 2" has the same face as the full Scared pose and "Annoyed" as Angry; they are separate assets upstream and stay.
