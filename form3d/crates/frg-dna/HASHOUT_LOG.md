# HASHOUT_LOG · frg-dna

Living context log for `crates/frg-dna/`. In-code comments stay near zero; the reasons, the choices and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
crates/frg-dna/
├── src/lib.rs       the public surface
├── src/archive.rs   one layout description for both directions: big-endian reader and writer, bounded lists
├── src/layers.rs    the descriptor, its extension, definition, behaviour and mesh layouts
├── src/dna.rs       the container (signature, version, layer index or the 2.1 section table), the warning and its
│                    acceptance, the frame, mesh and joint helpers, the neutral export into a user's template
```

## Table of contents

- the source licence check · what describes the format, under which licence; what was not used
- the warning · bring-your-own only, accepted every time
- src/archive.rs, src/layers.rs · one description, two directions; bounds
- src/dna.rs · versions; kept layers; the frame; the neutral export
- how it was checked
- what is not there yet

## the source licence check

### what describes the format, under which licence; what was not used
- refers-to: crates/frg-dna
- kind: decision
- logged: v0.12.0 · 2026-12-20

The lane brief allows this crate only from a public, permissively licensed description of the format, and says to stop if only Epic-licensed sources exist. Checked on 20 December 2026 (EST):
- `EpicGames/MetaHuman-DNA-Calibration` (DNACalib, DNAViewer and the format overview `docs/dna.md`) is under the "MetaHuman DNA Calibration License Agreement", Epic's own licence: internal production use only, no distribution, characters usable only as Unreal Engine content. Not permissive; nothing from it was read beyond its LICENSE and README headings, and nothing is used.
- `EpicGames/OpenRigLogic` (GitHub, HEAD 994deb4 of 6 November 2026) is under the MIT licence, Copyright (c) 2026 Epic Games, Inc. It contains the `dna` library that reads and writes the binary format (`src/dna/DNA.h` and the `terse` serialisation it uses, `include/dna/layers/*.h`). That is a public, permissive description of the format, so the crate was written, as our own Rust, from the layout it describes: the signature and version, the layer index of file versions 2.2 to 2.8 (id, version, offset, size per layer) and the section table of 2.1, big-endian numbers, u32 counts before every list, and the field order of the descriptor, descriptor extension, definition, behaviour and geometry layers. The spec (SPEC_clean.md section 8) also lists OpenRigLogic as MIT.
- Nothing of the C++ is copied, and no Epic data is used: the repository's test fixtures and MetaHuman DNA files were never fetched (the clone was made without blobs, and only the library's source and headers were checked out), and the crate includes, fetches and names no DNA file. No NOTICE row is needed because no OpenRigLogic code or data is in the crate; the format's facts are not copyrightable, and the MIT grant covers reading the source in any case. If the owner wants the source's MIT notice carried anyway, it is one row in NOTICE.md (Joins in the lane notes).

## the warning

### the export's wording
- refers-to: src/dna.rs :: EXPORT_WARNING, Accepted::warning, Accepted::from_warning
- kind: fix
- logged: v0.15.0 · 2026-12-21

The plan puts DNA export "behind the same warning", and `Accepted` accepted only `WARNING`, whose first words are "You are importing files made with", so an app exporting showed a pop-out that described an import. `EXPORT_WARNING` is the same text with only that verb phrase read as "exporting to files made with"; `Accepted::from_warning` accepts either text word for word (an app that shows `WARNING` before an export still works, law 7), and `Accepted::warning(export)` gives the right one. One acceptance still allows one operation. The owner may want to confirm the export sentence; it changes nothing else of decision 6.

### bring-your-own only, accepted every time
- refers-to: src/dna.rs :: WARNING, Accepted, Dna::from_bytes, Dna::to_bytes, export_neutral
- kind: decision
- logged: v0.12.0 · 2026-12-20

The owner's decision 6 and PLAN_full_scope.md 4.4: MetaHuman import and DNA export work only on files the user chooses, behind a pop-out warning the user accepts each time. `WARNING` is the plan's text word for word. `Accepted` can be made only from that exact text (the app passes the text it showed), cannot be cloned or copied, and every public read, write and export takes one by value, so each operation needs a fresh acceptance and an app cannot read or write DNA without showing the warning. Export writes only into a template the user supplied (`export_neutral`): it replaces a mesh's neutral positions and, optionally, the neutral joint translations, and leaves everything else of the template as it was.

## src/archive.rs, src/layers.rs

### one description, two directions; bounds
- refers-to: src/archive.rs :: Archive, Reader, Writer; src/layers.rs
- kind: decision
- logged: v0.12.0 · 2026-12-20

Each structure's layout is written once against the `Archive` trait; the reader fills the value and the writer emits it, so reading and writing cannot drift apart. The reader refuses any list whose count times its smallest element would pass the end of the file (no huge allocation from a bad count), any seek past the end, x, y and z lists of different lengths, non-UTF-8 strings, and a layer or mesh that runs past its recorded size. Errors, never panics. The layer types carry no serde derives: their serialisation is the DNA wire format.

## src/dna.rs

### versions
- refers-to: src/dna.rs :: Dna::read, Dna::write
- kind: decision
- logged: v0.12.0 · 2026-12-20

Generation 2, file versions 2.1 to 2.8 are read: 2.1 by its section table (absolute offsets for the descriptor, definition, the four behaviour parts and the geometry, each mesh ending at a stored absolute offset); 2.2 and later by the layer index (each mesh preceded by its size). Versions 2.2 to 2.8 are written; a 2.1 template is written as 2.2. The descriptor extension (rotation order and signs) exists from 2.7 and gains the face winding at 2.8. A version a layer does not exist in drops it on writing (machine-learned behaviour from 2.3, RBF, joint behaviour metadata and twist-swing from 2.4, the RBF extension from 2.5, the machine-learned extension from 2.6).

### kept layers
- refers-to: src/dna.rs :: RawLayer, Dna::order
- kind: decision
- logged: v0.12.0 · 2026-12-20

Only what bring-your-own needs is decoded: the descriptor and its extension, the definition (names, hierarchy, neutral joints), the behaviour and the meshes. Every other layer (machine-learned behaviour, RBF, joint behaviour metadata, twist and swing, and any layer this reader does not know) is kept as its bytes and written back unchanged, in the order the file listed it, so a file read and written at its own version is the same bytes. That is safe because those layers hold no absolute offsets (their nested sizes are relative), so their bytes move freely.

### the frame
- refers-to: src/dna.rs :: Frame, Dna::frame
- kind: decision
- logged: v0.12.0 · 2026-12-20

The descriptor names the direction of each DNA axis (left, right, up, down, front, back) and the translation unit (centimetres or metres). We read right as the viewer's right looking at the character's front, which is the character's left, our plus x; up is plus y and front plus z, so the common right, up, front system maps to the form3d frame with no flip. Triangles fan each face from its first corner and are flipped when the file says clockwise or when its axes are mirrored, so they wind counter clockwise outside in our frame. This reading of the direction names is an assumption from the format's own enumeration and the usual character convention; if a real file shows a mirrored result, `Frame` is the one place to change.

## how it was checked

- refers-to: crates/frg-dna
- kind: decision
- logged: v0.12.0 · 2026-12-20

In scratch, never committed: a synthetic rig made by our writer (a 20 cm cube mesh with texture coordinates, normals, layouts, quad faces, one- and two-joint skin weights and a sparse blend shape target; three joints with hierarchy and neutral transforms; LOD mappings, names, a conditional table, a joint group, blend shape and animated map rows; an unknown layer) written at 2.8, 2.4 and 2.2. Our reader reads each back equal, and writing it again gives the same bytes. OpenRigLogic's own reader (its MIT C++ library built in scratch, not shipped) reads all three and reports the same names, counts, positions, joints and settings; its writer's output (which adds empty machine-learned, RBF, joint metadata and twist-swing layers and keeps our unknown layer) is read by ours with every decoded layer equal, and our rewrite of its files is byte for byte its files at all three versions. The cube's triangles in our frame enclose +0.008 m^3, the 20 cm cube's volume with outward winding. A wrong warning text is refused. Not checked: a 2.1 file (neither writer produces one) and any real MetaHuman file (none may be fetched).

## what is not there yet

- refers-to: crates/frg-dna
- kind: todo
- logged: v0.12.0 · 2026-12-20

Decoding the kept layers (RBF poses, machine-learned behaviour) if an app needs them; building the rig's control evaluation (RigLogic's job; out of scope); a correspondence from a MetaHuman head to our bases for import (the app takes positions and topology from `mesh_positions` and `mesh_triangles` and fits with frg-facefit or frg-facesolve).
