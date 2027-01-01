# HASHOUT_LOG · frg-figure

Living context log for `crates/frg-figure`. The reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Newest entry first within each section.

## Table of contents

- why a new crate, and what it builds on
- clothes are never cut because clothes cover them
- rest pose, scale and turning
- what is refused, and how memory is held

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
