# HASHOUT_LOG · form3d-view

Context log for what form3d 0.14.0 and later add to `crates/form3d-view`. The reasons for 0.2.0 to 0.4.0 stay in `form3d/HASHOUT_LOG.md` (crates/form3d-view section). Newest entry first within each section.

## Table of contents

- src/scene.rs, src/render.rs · per-vertex colour and one viewport across scenes

## src/scene.rs, src/render.rs · per-vertex colour and one viewport across scenes
- refers-to: src/scene.rs :: Object::colors, Scene::set_colors, Scene::uid, Default, Clone; src/render.rs :: GpuMesh::colors, upload_mesh, sync; src/shaders/mesh.wgsl :: vs_mesh, fs_mesh
- kind: fix
- logged: v0.14.0 · 2026-12-20

The mouth lane's notes (joins 5 and 6). Colour: frg-mouth's tooth, gum and tongue tints and its crown shadow are per-vertex values, and the viewport could only draw a flat material per object. `Object::colors` (linear RGBA, set by `Scene::set_colors`, checked against the vertex count) is a fourth vertex buffer multiplying the material's base colour; objects without it upload white, so every existing scene draws as before. `MeshData` and `Material` keep their fields: both are plain structs apps build with literals, so a new field would have broken them (law 7); `Object` cannot be built outside the crate, so it takes the new field. Cache: `Viewport` keeps GPU meshes and strands by object id and revision, and both restart at 1 in every new `Scene`, so one viewport drawing a second scene reused the first scene's buffers wherever ids and revisions matched. Every scene now has a process-unique identity (an atomic counter; a clone gets a new one, since its revisions diverge from the original's), and `sync` drops the cached meshes and strands when the scene it is given is not the one it last drew. Checked in scratch on llvmpipe: one viewport rendering a vertex-coloured sphere scene and then a cube scene whose object has the same id and revision draws the cube.
