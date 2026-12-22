# HASHOUT_LOG · frg-basemesh

Living context log for `crates/frg-basemesh/`. In-code comments stay near zero; the reasons, the choices and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
crates/frg-basemesh/
├── src/lib.rs      the public surface
├── src/index.rs    the pack's index, filters
├── src/pack.rs     the F3BASE reader
├── src/refine.rs   the linear refinement and its vertex numbering
├── src/mesh.rs     a part at a level, shape keys, triangles, documents
├── src/joints.rs   joints and markers from cage vertices
├── src/rig.rs      a body rigged, skinned and ready to pose
```

## Table of contents

- src/refine.rs · our own numbering; levels are prefixes
- src/mesh.rs · levels between; shape key weights; texture seams
- src/joints.rs · follows the sculpt; names; patents
- src/rig.rs · one call to a posable body; weights to a level; Ground::Lowest
- src/pack.rs · what is refused
- what is not there yet

## src/refine.rs

### our own numbering; levels are prefixes
- refers-to: src/refine.rs :: Refined
- kind: decision
- logged: v0.17.0 · 2026-12-21

Vertices keep their numbers, then edge middles in ascending order of the edge, then face centres. The order does not depend on winding, and the vertices of a level are the first ones of the next, so a sculpt at a fine level has the cage's vertices at its start. The refinement is only linear averaging: the shape of the finest level comes from the pack's offsets, made by the authors' subdivision and multiresolution sculpting. The creases are handed over for an app that subdivides the cage itself.

## src/mesh.rs

### levels between
- refers-to: src/mesh.rs :: Part::at_level
- kind: decision
- logged: v0.17.0 · 2026-12-21

A level between the cage and the finest is the finest surface at that level's vertices, not Blender's smoothed middle level, which would need its own data. On the multiresolution parts the cage lies on the finest surface too (0.00 mm apart; up to 2.8 mm on the realistic skull); on subdivided parts it is the control cage, up to 30 mm outside. A 678,528-quad body reads in 80 ms and refines in 0.2 s in a debug build with optimisation level 1.

### shape key weights
- refers-to: src/mesh.rs :: Part::at_level
- kind: decision
- logged: v0.17.0 · 2026-12-21

Weights are clamped to 0 to 1 and scaled down together when they sum past 1. Every key is a whole face, so more than one whole face in sum has no meaning, and extrapolating would leave what the authors made. A key with `depicts` set to `child` (the generic head's two kid keys) is a head on its own: the reader refuses a file that has both such a key and joints, and an app does not join that head to a body.

### texture seams
- refers-to: src/mesh.rs :: PolyMesh::to_mesh
- kind: decision
- logged: v0.17.0 · 2026-12-21

A vertex splits per texture coordinate for the renderers, with one shared smooth normal, so seams do not show. The pack has v up as OBJ does; `to_mesh` turns it down as frg-core and glTF have it.

## src/joints.rs

### follows the sculpt
- refers-to: src/joints.rs :: BaseMesh::joints, BaseMesh::markers
- kind: decision
- logged: v0.17.0 · 2026-12-21

Joints are weighted means of cage vertices of the first part, given in the pack; passing the sculpted positions moves them with the body. Any level can be passed, since the cage's vertices come first. The eyes stay with the eye parts, which the app moves itself. The table and how it was made are in form3d-basemeshes' log.

### names
- refers-to: src/joints.rs
- kind: decision
- logged: v0.17.0 · 2026-12-21

The joint names are the ones frg-rig builds, and the markers carry frg-rig's humanoid marker ids, so FormRig fills its markers, builds, and moves the joints frg-rig interpolates (fingers, clavicles, head, toes) to ours. No dependency on frg-rig: the ids are data.

### patents
- refers-to: src/joints.rs
- kind: decision
- logged: v0.17.0 · 2026-12-21

A mean of fixed vertices per joint is the plain joint regressor of open body models such as MakeHuman's joint cubes. This crate has no blend shape learned from poses and no pose correctives, and its one use of skinning is the linear blend that finds the lowest vertex, so form3d law 9 and the SMPL patents are not engaged.

## src/rig.rs

### one call to a posable body
- refers-to: src/rig.rs :: BaseMesh::rigged, skeleton_document, Rigged
- kind: decision
- logged: v0.17.0 · 2026-12-21

`rigged(level, sculpted)` builds frg-rig's humanoid from the pack's markers (never its `guess`), sets every joint on the pack's position, rolls the joints anew, carries the pack's cage weights to the level and returns the document with a frg-pose skeleton measured on the same mesh (`Skeleton::measure`). The skeleton's base is the entry id, which picks the name map, joint limits and pose library rows. Measured here: 4 ms on the cage, 0.1 s at level 1, 0.2 s at level 2, 0.6 s at the finest. An app with its own weights uses `rigged_with`; FormRig, which binds itself, `skeleton_document`.

### weights to a level
- refers-to: src/refine.rs :: Row, spread_rows
- kind: decision
- logged: v0.17.0 · 2026-12-21

Weights average over edges and faces as positions do, up to eight joints a vertex, then four are kept because engines and frg-core's sets hold four. Dropping the fifth outright would step where its rank changes, so its weight is taken off the four first: the fourth is at zero where it leaves.

### Ground::Lowest
- refers-to: src/rig.rs :: Rigged::locals
- kind: decision
- logged: v0.17.0 · 2026-12-21

Kneeling and floor stances stand on their lowest vertex, which only the mesh knows (`frg_pose::evaluate` does it for a frg-body model): the first render had the kneeling body 0.39 m in the air. `locals` finds it by linear blend skinning.

## src/pack.rs

### what is refused
- refers-to: src/pack.rs :: BaseMesh::from_bytes
- kind: decision
- logged: v0.17.0 · 2026-12-21

Another magic or a newer format, an array past the end, a count that does not fit, an index past its table, a value that is not finite, levels without detail, a joint naming a missing vertex or part. Always an error, never a panic.

## what is not there yet

- refers-to: crates/frg-basemesh
- kind: todo
- logged: v0.17.0 · 2026-12-21

Forearm twist joints, a face rig or expressions (the bodies have no shape keys; frg-facesolve needs a base with expressions), sliders, and separate teeth inside the heads (the jaw entries are not placed in them).
