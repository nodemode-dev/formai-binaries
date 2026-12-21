# HASHOUT_LOG · frg-attach

Living context log for `crates/frg-attach`. The reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Newest entry first within each section.

## Table of contents

- why a new crate, and what it builds on
- two bindings: a joint, or a triangle's barycentric frame
- what survives shape and pose
- the record
- patents and law 9
- what is not there yet

## why a new crate, and what it builds on
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-attach
- kind: decision
- logged: v0.7.0 · 2026-12-20

The full-scope plan puts accessories (glasses, jewellery, hats) in a new crate, `frg-attach`, for form3d 0.7.0, for FormFabric and FormCharacter. It is form3d's own and starts at 0.7.0. It depends on glam, serde and serde_json only, not on frg-body: the posed body comes in as a neutral `Context` (joint names, joint world matrices, welded positions, optional normals, triangle indices), which is exactly what frg-body's `Evaluated` holds and what any skinned mesh can give, so an app can attach to a garment or a FormRig character the same way.

## two bindings: a joint, or a triangle's barycentric frame
- refers-to: src/lib.rs :: Binding, Attachment::to_joint, to_surface, frame, surface_frame, nearest_triangle, closest_on_triangle
- kind: decision
- logged: v0.7.0 · 2026-12-20

A joint binding stores the object's transform in the joint's world frame; `keep_size` drops the joint's scale (frg-body's joint matrices carry the height pin's scale), so a hat can keep its size when the body's height changes, or follow it. A surface binding stores a triangle of the welded body mesh and barycentric coordinates of the point nearest to where the user placed it (closest point on a triangle by Voronoi regions, Ericson, Real-Time Collision Detection, 2005, section 5.1.5; a linear scan, which binding does once), and the object's transform in that point's frame: origin at the barycentric point, y along the interpolated vertex normal (the face normal when none is given or when they disagree), x along the triangle's first edge squared to the normal, z = x cross y. With `follow_scale` the frame is scaled by the triangle's size (square root of its area) over its size when bound, so a ring sits the same relative distance off a fuller finger. Normals of placed accessory points go through the inverse transpose, so a scaled binding keeps them right.

## what survives shape and pose
- refers-to: src/lib.rs :: Attachment::place
- kind: rationale
- logged: v0.7.0 · 2026-12-20

The stored offsets are in the binding's own frame, and that frame is rebuilt from the posed and shaped body each time, so a shape change moves and turns the frame and the accessory with it; nothing is stored in world space. Measured on the MPFB2 body at 1.70 m: glasses bound to the head at rest and then placed on the body posed in the thinking stance, at the default shape and at weight 1.0, muscle 0.9, stay where they were relative to the head to 1.2e-7 m; a ring bound 22.6 mm off a finger triangle stays 22.6 mm off it posed, and 22.9 mm on the heavier body, whose triangle grew by the same 1.5 %.

## the record
- refers-to: src/lib.rs :: Set, Set::to_bytes, from_bytes, FORMAT
- kind: decision
- logged: v0.7.0 · 2026-12-20

A character's accessories serialise as a `Set`: JSON with a `format` field (1), each attachment's name, binding and offset (translation, rotation as x, y, z, w, scale). A newer format is refused. The mesh of each accessory is the app's; only the binding lives here.

## patents and law 9
- refers-to: src/**
- kind: rationale
- logged: v0.7.0 · 2026-12-20

Rigid attachment to a joint or to a surface frame is not among the methods the full-scope plan's section 6 lists for a patent search, and it is not a deformer: the accessory is moved rigidly, nothing is skinned, so law 9 is not engaged.

## what is not there yet
- refers-to: src/**
- kind: todo
- logged: v0.7.0 · 2026-12-20

Bindings to several points at once (glasses resting on the nose bridge and both ears, so they stay fitted when the head's width changes), a spatial index for binding many points on a dense mesh, and re-binding when the body's topology changes (a different LOD): the triangle index belongs to one mesh.
