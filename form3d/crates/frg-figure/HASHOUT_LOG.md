# HASHOUT_LOG · frg-figure

Living context log for `crates/frg-figure`. The reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Newest entry first within each section.

## Table of contents

- why a new crate, and what it builds on
- clothes are never cut because clothes cover them
- finding parts and joints
- health: what counts as a fault
- lightening a mesh
- rest pose, scale and turning
- what is refused, and how memory is held
- what is not there yet

## why a new crate, and what it builds on
- refers-to: Cargo.toml; src/lib.rs :: read, guess_parts, match_joints, health, fix
- kind: decision
- logged: v0.19.0 · 2026-12-31

FormCharacter could open only files our own builds wrote. This crate reads GLB, glTF, VRM 0.x and 1.0 and OBJ from bytes, and says what the parts and joints are. It is form3d's own, written from the glTF 2.0, VRM 1.0 and VRM 0.x specifications and the OBJ and MTL layouts, and from published methods named below. `data/conventions.json` is FormRig's own name table (`frg-convert/assets/profiles.json`) without its source notes, with our own rows for Biped and MikuMikuDance names.

## clothes are never cut because clothes cover them
- refers-to: src/fix.rs :: trim_hidden, fix; src/health.rs :: Cover
- kind: decision, patents
- logged: v0.19.0 · 2026-12-31

For patent reasons no face of a garment is ever removed or hidden because another garment covers it. `hidden@` only reduces a far too dense garment and leaves it whole. `hidden-skin@` leaves out skin that clothes always cover, with a margin, and `trim_hidden` refuses any mesh that is not body or head.

## finding parts and joints
- refers-to: src/joints.rs :: by_names, match_joints; src/parts.rs :: read_name, by_shape
- kind: decision
- logged: v0.19.0 · 2026-12-31

Joints go by what the file states (VRM), then by the name table that fits most joints, then by plain words, then by place: the two feet meet at the hips, the two hands at the chest, the thumb starts nearest the wrist, the other fingers run from front to back. Names are read four ways (as they are, without a trailing number, without a shared first word, without both), because exporters add both. The plain words win over a table when they explain more joints.

Each mesh is one primitive, so a file with one body in many materials still splits. A part's score adds its name (the last telling word counts, as in "belt buckle"), the file's own mark, and its shape, place, joints and colour; `sure` falls when two parts score alike. Pictures are decoded by the app, so colour from a picture is used only through `guess_parts_with_pictures`.

## health: what counts as a fault
- refers-to: src/health.rs; src/flip.rs; src/topo.rs; src/colour.rs :: uv_gaps, colour_seams
- kind: decision
- logged: v0.19.0 · 2026-12-31

Points are joined by exact place before edges are counted. Open edges at the eyes are not a fault when there are separate eyes, nor at the neck when head and body are two meshes. Two triangles in the same place count as double only when they face the same way, because hair cards use the other kind on purpose. Edges that run the wrong way are not enough to call a face flipped (thick cloth that touches itself has many), so a patch is flipped only when it disagrees with the stored shading along most of its rim, or when a closed piece has a negative volume. The nearest point of the skin is not used when it lies on an open rim, since inside and outside mean nothing there.

## lightening a mesh
- refers-to: src/decimate.rs :: reduce; src/fix.rs :: lighten, lift, trim_hidden
- kind: decision
- logged: v0.19.0 · 2026-12-31

Quadric error edge joining (Garland and Heckbert, SIGGRAPH 1997) with area weights and added planes along rims and flat map seams. A point is always joined onto a neighbour and never moved to a new place, so joint weights, map places and shape deltas stay true on every point that is kept, and a seam point moves only along its seam. The cost also grows with the change of joint weights and of shape movement, which keeps elbows, lids and lips. The budget is shared by size and part, hidden clothes last, with a floor of one percent of the budget for the body and each garment.

## rest pose, scale and turning
- refers-to: src/build.rs :: scene; src/settle.rs; src/pose.rs :: Figure::turn_and_scale
- kind: decision
- logged: v0.19.0 · 2026-12-31

Every mesh is brought into one space, the rest pose, so a joint's inverse bind is simply the inverse of its rest matrix and no mesh carries its own. When all joints of a skin agree on where the skin stands, this is exact. When the file was saved in a pose, the skin's own bind pose becomes the rest, and clips get a still key for joints they did not move, so they play as before. Only when two skins disagree about the same joint is the mesh blended into place, with a note. Even joint scales are taken out (translations are in metres, scale is 1); uneven or mirrored ones stay, with a note.

Up and front come from the named joints (hips to head, left to right, heel to toe), else from the shape: two legs apart, a centred head, feet that point forward. A file that gives no clear sign keeps the format's own axes.

## what is refused, and how memory is held
- refers-to: src/gltf.rs :: refuse_packed, Doc::spend, neighbour
- kind: decision
- logged: v0.19.0 · 2026-12-31

Draco and meshopt files are refused with a sentence, unless the file also holds the plain numbers. Every list is checked against its view and every view against its buffer before it is read. `Doc::spend` counts what is unpacked against the file's size, so a small file cannot ask for all memory. A neighbour's name that leaves the folder is never asked for.

## what is not there yet
- refers-to: src/lib.rs
- kind: todo
- logged: v0.19.0 · 2026-12-31

FBX (FormRig reads it), Draco, meshopt and KTX2 pictures; instanced meshes (EXT_mesh_gpu_instancing); motion that targets materials (KHR_animation_pointer). One mesh that holds body and clothes together is called the body and is not cut apart. Holes in the skin and edges shared by three faces are found and named but not mended. No real VRM from another program has been opened yet, only ones built from the specification.
