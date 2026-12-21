# HASHOUT_LOG · form3d-basemeshes

Living context log for `form3d-basemeshes/`. Code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
form3d-basemeshes/
├── basemeshes.json      the version, the format, the pinned bundle and converted data, the 25 entries
├── convert.py           the bundle to F3BASE, GLB, OBJ and the index, inside Blender's Python module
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
- pack.py · pinned converted data

## the pack as a whole

### why a pack
- refers-to: README.md; ../form3d/crates/frg-basemesh
- kind: decision
- logged: v0.1.0 · 2026-12-21

As form3d-bodies and form3d-motion: 56 MB of meshes must not ride in the form3d source archive, and `frg-basemesh` takes bytes and does no I/O. The tag `form3d-basemeshes-*` matches neither form3d's `form3d-[0-9]*` nor any other pack's trigger.

### the licence
- refers-to: NOTICE.md; convert.py :: main
- kind: decision
- logged: v0.1.0 · 2026-12-21

The owner supplied the bundle. The evidence for CC0 is in the file itself: all 25 assets carry `license` CC0 in their asset metadata, with authors, and the embedded README text says that all provided assets are public domain under CC0. The converter checks each asset's licence and author against `basemeshes.json` and stops on a difference. The file also has a leftover text block naming the Rain rig as CC-BY 4.0; the rig is not in the file, but the stylized female is described as based on Rain, so NOTICE.md repeats that credit as well. The stylized male is described as based on Snow, credited too.

### no one under 18
- refers-to: basemeshes.json :: head-generic
- kind: decision
- logged: v0.1.0 · 2026-12-21

The generic head's shape keys `Real_Kid` and `Toon_Anime_Kid` depict children and are dropped. `Toon_FEMALE` was looked at rendered: large eyes, a small jaw and a round skull read as a child on a head with no body, so it is dropped as well. The converter stops on a shape key that `basemeshes.json` neither keeps nor drops. `frg-basemesh` clamps weights to 0 to 1 and scales their sum to at most 1, so the kept keys cannot be pushed past their authored shapes. The stylized female body and the stylized head have large eyes and heads by style; the body's proportions are a grown woman's. They stay, with the owner told.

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

The owner asked for proper 3D files. Every entry's cage ships as GLB and OBJ (26 MB). The finest levels as GLB would be well over 100 MB for a default download, so `frg-basemesh` gives `form3d-export` what it needs to write them on demand.

## joints.json

### rings from face sets
- refers-to: joints.json
- kind: decision
- logged: v0.1.0 · 2026-12-21

The authors' face sets meet at edge loops around the elbows, wrists, knees, ankles, every finger joint and the base of the neck, on the same vertex numbers for the female and the male of each style. The mean of such a loop is the centre of the limb there, and a table of vertices keeps working after a sculpt, which registering another skeleton once would not. Each joint is a weighted sum of loop means, the weights summing to one.

### the offsets
- refers-to: joints.json
- kind: decision
- logged: v0.1.0 · 2026-12-21

Where the loop is not at the joint: the finger's base loop is at the web, so the knuckle is half a segment further back (1.5 base, -0.5 next); the thumb's metacarpal is halfway from its knuckle to the wrist; the realistic shoulder is 12 percent further from the elbow than its loop, which gives an upper arm of 0.28 m on the 1.64 m body; the stylized shoulder lies between the two loops around the deltoid; the hip is halfway between the groin loop and its side of the waist loop; the spine divides the way from the hips to the neck; the head joint is just under the ears. The eyes are the middles of the eye parts. The jaw sits between the ears.

### how it was checked
- refers-to: joints.json
- kind: decision
- logged: v0.1.0 · 2026-12-21

Rendered inside all four bodies from the front and the side with close-ups of hands, feet and heads (`/home/claude/shots5/basemeshes/*-skeleton*.png`): every joint is inside its limb, the finger joints at their creases. Left and right mirror within 2 mm on the realistic bodies (scans, slightly uneven) and exactly on the stylized ones. `frg-rig` builds its humanoid from the 31 markers without a missing one. Its own `guess` on the same meshes lands 60 to 300 mm away from these at the arm and hand markers on three of the four bodies, so an app should set these markers instead.

## pack.py

### pinned converted data
- refers-to: pack.py :: converted; basemeshes.json :: data
- kind: decision
- logged: v0.1.0 · 2026-12-21

`basemeshes.json` pins the SHA-256 of the converted data's SHA256SUMS, as form3d-motion pins its intermediate. Two conversions on the same machine gave the same bytes; another machine or `bpy` version may differ in the last bit of a float, which the pin then catches.
