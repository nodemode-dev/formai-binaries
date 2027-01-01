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
├── src/follow.rs   the eyes and other separate parts after a sculpt of the skin
├── src/rig.rs      a body rigged, skinned and ready to pose
```

## Table of contents

- src/refine.rs · our own numbering; levels are prefixes
- src/mesh.rs · levels between; shape key weights; texture seams
- src/joints.rs · follows the sculpt; names; patents
- src/follow.rs · the eyes follow the skin around them
- src/rig.rs · one call to a posable body; weights to a level; four influences and patents; Ground::Lowest
- src/pack.rs · what is refused
- what is not there yet

## src/refine.rs

### our own numbering; levels are prefixes
- refers-to: src/refine.rs :: Refined
- kind: decision
- logged: v0.17.0 · 2026-12-21

Vertices keep their numbers, then edge middles in ascending order of the edge, then face centres. The order does not depend on winding, and the vertices of a level are the first ones of the next, so a sculpt at a fine level has the cage's vertices at its start. The refinement is only linear averaging: the shape of the finest level comes from the pack's offsets, made by the authors' subdivision and multiresolution sculpting. The creases are handed over for an app that subdivides the cage itself.

Since 0.19.0 the edges are put in that order by a count over their lower vertex and a sort of the few that share one, and not by one sort of them all: the same list, in a fraction of the time. It was a third of opening a base mesh.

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

Joints are weighted means of cage vertices of the first part, given in the pack; passing the sculpted positions moves them with the body. Any level can be passed, since the cage's vertices come first. The eye joints are the middles of the eye parts, which follow too (src/follow.rs). The table and how it was made are in form3d-basemeshes' log.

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

## src/follow.rs

### the eyes follow the skin around them
- refers-to: src/follow.rs :: carry, BaseMesh::followed; src/mesh.rs :: document_of; src/joints.rs :: Joints::place
- kind: fix
- logged: v0.17.0 · 2026-12-21

From an independent review: after a sculpt every joint followed but the eyes, so a body made 1.2 times as tall kept its eyes in its neck. Each separate part now moves with the mean move of the cage vertices within twice its radius and grows by how much they spread, uniformly, so an eye stays a ball. An eye, its iris and its lids share a side and go as one, so they cannot come apart. `rigged`, `skeleton_document`, `joints` and `markers` do it by themselves; `followed` gives every part's positions for a sculpting app that draws the parts itself, on the heads as well. Twice the radius takes in the socket and not only the lids, so shaping a lid hardly moves the ball. Checked on the four bodies and three heads at the cage and level 2: grown 1.2 times, the head 1.15 times or lifted 20 mm, the eyes' middles are where a sculpt of the eye itself would put them within 0.7 mm; made taller only, within 0.2 mm on the realistic bodies, 0.5 on the realistic heads and 1.9 on the stylized ones, whose large eyes lie off the middle of the skin around them; the eye joint is in the middle of the eye within 0.001 mm. An unsculpted body is unchanged. A turned head carries the eyes' place, not their direction.

## src/rig.rs

### four influences and patents
- refers-to: src/refine.rs :: Row::four, spread_rows
- kind: rationale
- logged: v0.17.0 · 2026-12-21

The plan's section 6 asks for a search on four-influence reduction, and frg-weights has one for its own method. This one is another: keep the four largest weights, take the fifth's value off each, and scale back to one, which is thresholding by the first weight left out. One web search on 21 December 2026 for claims on limiting the influences of a vertex this way returned papers (Landreneau and Schaefer 2010 on weight reduction, which fits weights to example poses and is not what this does) and no patent; no claim was read. This is an engineering record and no clearance. It belongs on counsel's list with the correctives.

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

Another magic or a newer format, an array past the end, a count that does not fit, an index past its table, a value that is not finite, levels without detail, a joint naming a missing vertex or part, painted weights with an empty row, a value that is not a number of zero or more or a joint past the list. The finest level's size is counted with checked arithmetic and compared with the data before anything is built: a changed `levels` used to build gigabytes first and could end the program. Always an error, never a panic.

## what is not there yet

- refers-to: crates/frg-basemesh
- kind: todo
- logged: v0.17.0 · 2026-12-21

Forearm twist joints, a face rig or expressions (the bodies have no shape keys; frg-facesolve needs a base with expressions), sliders, and separate teeth inside the heads (the jaw entries are not placed in them).
