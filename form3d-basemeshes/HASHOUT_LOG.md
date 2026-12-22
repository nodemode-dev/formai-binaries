# HASHOUT_LOG · form3d-basemeshes

Living context log for `form3d-basemeshes/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-basemeshes/
├── basemeshes.json      the version, the format, the pinned bundle and converted data, the 20 entries
├── refused.py           the figures that could read as minors, refused by both scripts
├── convert.py           the bundle to F3BASE, GLB, OBJ and the index, inside Blender's Python module
├── bake/                the skin weights of the posable bodies (offline, form3d's crates)
├── joints.json          joints and markers of the two sculpting topologies, as cage vertices
├── pack.py              check, pack, record; --check, --check --text-only, --verify
├── records/             form3d-basemeshes-<version>.json
├── licences/            the CC0 1.0 text
├── LICENSE, NOTICE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · why a pack; the licence; no one under 18; why the release goes through a draft
- convert.py · Blender as a tool; matching the refinement; what is stored; shape keys at the finest level; UV maps; what is in export/
- joints.json · rings from face sets; the offsets; how it was checked
- bake/ · weights in the pack, not at load; the settings; what stays weak
- pack.py · pinned converted data

## the pack as a whole

### why a pack
- refers-to: README.md; ../form3d/crates/frg-basemesh
- kind: decision
- logged: v0.1.0 · 2026-12-21

As form3d-bodies and form3d-motion: 46 MB of meshes must not ride in the form3d source archive, and `frg-basemesh` takes bytes and does no I/O. The tag `form3d-basemeshes-*` matches neither form3d's `form3d-[0-9]*` nor any other pack's trigger.

### the licence
- refers-to: NOTICE.md; convert.py :: main
- kind: decision
- logged: v0.1.0 · 2026-12-21

The owner supplied the bundle. The evidence for CC0 is in the file itself: all 25 assets carry `license` CC0 in their asset metadata, with authors, and the embedded README text says that all provided assets are public domain under CC0. The converter checks each asset's licence and author against `basemeshes.json` and stops on a difference. The file also has a leftover text block naming the Rain rig as CC-BY 4.0; the rig is not in the file and the bodies based on Rain and Snow are not in the pack, but NOTICE.md repeats that credit.

### no one under 18
- refers-to: refused.py; convert.py :: main; pack.py :: text_problems
- kind: decision
- logged: v0.1.0 · 2026-12-21

The standing rule is that nothing may read as a person under 18, and a doubt is enough to leave a figure out: grown proportions below a young face do not settle it. Every face was looked at rendered. Left out: the stylized female body and the stylized head (their faces read as children's), the stylized male body and both stylized primitive bodies (the same large eyes, ears and head), and of the generic head's shape keys `Real_Kid` and `Toon_Anime_Kid` (children), `Toon_FEMALE` and `Toon_MALE` (large eyes, small jaw), `Toon Animal` and `Suzanne` (no people, but a quarter to a half of them on a human face gives large eyes and a small jaw). Kept: the two realistic keys and `Ork`, also looked at in blends. The stylized eye, hand, foot and teeth show no person.

`refused.py` holds the names in code, not in `basemeshes.json`, so adding an entry back is not enough: both scripts stop on them, on any stylized body or head, and the converter on a shape key nobody has judged. `frg-basemesh` clamps weights to 0 to 1 and scales their sum to at most 1, so the kept keys cannot be pushed past their authored shapes.

### why the release goes through a draft
- refers-to: ../.github/workflows/form3d-basemeshes.yml; pack.py :: verify
- kind: decision
- logged: v0.1.0 · 2026-12-21

The bundle is not fetched by any script (it came from the owner), and the conversion needs Blender's Python module, so a workflow cannot rebuild the archive. As form3d-motion: the workflow checks pull requests text-only and publishes a draft's archive only when it matches the committed record.

## convert.py

### Blender as a tool
- refers-to: convert.py :: main, finest
- kind: decision
- logged: v0.1.0 · 2026-12-21

A `.blend` with multiresolution data is only read faithfully by Blender. The script runs in a scratch environment with the `bpy` 5.0.1 wheel (the file was saved by 4.2; Ubuntu's 4.0 cannot open it), uses its public Python API only, and copies no Blender code. The output is meshes, which are not covered by Blender's licence. Nothing of `bpy` ships and no Form app depends on it. The bundle's masking drivers print warnings on load; they concern hidden modifiers this file does not have and change nothing.

### matching the refinement
- refers-to: convert.py :: refine, flood, matched
- kind: decision
- logged: v0.1.0 · 2026-12-21

The finest level's connectivity follows from the cage, so storing it would waste 16 bytes a quad. We define our own refinement (edges in ascending order, then faces, so vertex numbers do not depend on winding) and look up each of its vertices in Blender's evaluated mesh by walking one face's grid per face size and applying the same walk to every face of that size. Three checks then prove the match on every part: every shared vertex gets one number, the map is one to one with the cage first, and the set of quads is Blender's exactly. Two loose vertices in the realistic skull broke the first version, so vertices no face uses are left out.

### what is stored
- refers-to: convert.py :: quantized
- kind: decision
- logged: v0.1.0 · 2026-12-21

Quantizing 1.7 m into 16 bits would step 26 micrometres, visible as shading noise on 1 mm quads. The offset from the linear refinement of the cage is millimetres, so 16 bits step under a micrometre (largest rounding error measured 0.4 micrometres, on the primitives; 0.2 on the bodies). The cage stays float32.

### shape keys at the finest level
- refers-to: convert.py :: read, convert_part
- kind: fix
- logged: v0.1.0 · 2026-12-21

The generic head is saved with "show only the active key" on, so the evaluated finest level ignored every key: the first renders showed one head seven times. The switch is turned off, and the converter now stops when a key does not move the finest level.

### UV maps
- refers-to: convert.py; ../form3d/crates/frg-basemesh/src/mesh.rs :: uvs_at
- kind: decision
- logged: v0.1.0 · 2026-12-21

Blender smooths texture coordinates inside a subdivided face. We carry the cage's linearly instead, so one texture fits the cage and every level at the same place.

### what is in export/
- refers-to: convert.py :: glb, obj
- kind: decision
- logged: v0.1.0 · 2026-12-21

The owner asked for proper 3D files. Every entry's cage ships as GLB and OBJ (19 MB). The finest levels as GLB would be well over 100 MB for a default download, so `frg-basemesh` gives `form3d-export` what it needs to write them on demand.

## joints.json

### rings from face sets
- refers-to: joints.json
- kind: decision
- logged: v0.1.0 · 2026-12-21

The authors' face sets meet at edge loops around the elbows, wrists, knees, ankles, every finger joint and the base of the neck, on the same vertex numbers for the female and the male. The mean of such a loop is the centre of the limb there, and a table of vertices keeps working after a sculpt, which registering another skeleton once would not. Each joint is a weighted sum of loop means, the weights summing to one.

### the offsets
- refers-to: joints.json
- kind: decision
- logged: v0.1.0 · 2026-12-21

Where the loop is not at the joint: the finger's base loop is at the web, so the knuckle is half a segment further back (1.5 base, -0.5 next); the thumb's metacarpal is halfway from its knuckle to the wrist; the shoulder is a quarter of the way from the top of its loop (the acromion) to the armpit, about 4 cm under the acromion and as far inside the deltoid, which gives an upper arm of 0.28 m on the 1.64 m body (a first version put it on the arm's line above the loop's middle, 2 cm too near the neck); the hip is halfway between the groin loop and its side of the waist loop; the spine divides the way from the hips to the neck; the head joint is just under the ears. The eyes are the middles of the eye parts. The jaw sits between the ears.

### how it was checked
- refers-to: joints.json
- kind: decision
- logged: v0.1.0 · 2026-12-21

Rendered inside both bodies from the front and the side with close-ups of hands, feet and heads (`/home/claude/shots5/basemeshes/*-skeleton*.png`): every joint is inside its limb, the finger joints at their creases. Left and right mirror within 2 mm (scans, slightly uneven). `frg-rig` builds its humanoid from the 31 markers without a missing one. Its own `guess` on the same meshes lands up to 100 mm away from these at the arm and hand markers on the female and up to 220 mm on the male, so an app should set these markers instead.

## bake/

### weights in the pack, not at load
- refers-to: bake/src/main.rs; ../form3d/crates/frg-basemesh/src/rig.rs
- kind: decision
- logged: v0.1.0 · 2026-12-21

Measured here (optimisation level 2): the bind takes 2.7 s on the female and 3.5 s on the male on the cage alone, each time a body is opened; the baked cage weights are 92 KB a body and read with the file. Carrying them to a level is linear averaging: the finest body, 678,528 quads, is rigged in 0.6 s in all. Baked weights also stay with their vertices through a sculpt and could be corrected by hand. So they are baked.

### the settings
- refers-to: bake/src/main.rs :: INFLUENCES, RESOLUTION, SMOOTH, BROAD; bake/src/shape.rs
- kind: decision
- logged: v0.1.0 · 2026-12-21

frg-skin's voxel bind alone was right at fingers, elbows, knees and hips, and wrong at the shoulders: with the arms raised the inner deltoid stayed on the chest and the shoulder broke like a cut sleeve. The authors' face sets meet in a loop right around the shoulder, so the arm's share is set by the distance along the surface from that loop: over the top it fades from 75 mm on the torso to 55 mm on the arm. The same fade left a sharp crest in the armpit, because the fold itself followed the arm by half; on the side facing the torso it runs from 40 mm on the torso to 110 mm on the arm. Trunk, shoulder, upper arm and thigh weights then relax over the surface for 14 passes, hands and feet hardly, fingers not at all. Within 90 mm of the shoulder loop 12 more passes follow, which make the armpit's pocket smaller under a raised arm; 30 passes over 120 mm closed it further but left a lump and a bright line at the front of the male's armpit. All chosen on renders of both bodies in a T-pose, the five full poses, arms crossed, seated and kneeling.

Plain linear blend skinning with these weights: no pose correctives, no learned shapes, no solver, so neither the SMPL patents nor form3d law 9 is engaged.

### what stays weak
- refers-to: bake/src/shape.rs
- kind: todo
- logged: v0.1.0 · 2026-12-21

An arm raised past the head (Cheerful) leaves a crease at the front of the armpit and a small pocket at its back, on both bodies; smoothing the weights only makes them smaller. Forearms have no twist joints, so a strong turn of the hand narrows the wrist a little.

## pack.py

### pinned converted data
- refers-to: pack.py :: converted; basemeshes.json :: data
- kind: decision
- logged: v0.1.0 · 2026-12-21

`basemeshes.json` pins the SHA-256 of the converted data's SHA256SUMS, as form3d-motion pins its intermediate. Two conversions on the same machine gave the same bytes; another machine or `bpy` version may differ in the last bit of a float, which the pin then catches.
