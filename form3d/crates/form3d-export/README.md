# form3d-export

Exports of a form3d character as bytes. Library code only: every writer returns the file's bytes and the app writes them where the user chose, so the crate does no I/O and builds for `wasm32-unknown-unknown`. Dependencies: form3d's own crates, glam, serde and serde_json. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## The character

`Character` is a skeleton (`Joint`: name, parent, local rest transform, inverse bind) and `Part`s, each a frg-core mesh in bind space (metres, Y up) with its skin sets, morph targets, optional linear vertex colours, a `Surface` and the four-influence palette from frg-weights. `Character::from_document` reads a rigged frg-core document, for instance `frg_body::BodyModel::rigged` with frg-facesolve's `write_morphs` targets in it; `pose` takes each joint's local matrix (`Evaluated::locals`); `rigid` skins a mesh wholly to one joint.

## Rigged GLB

`rigged(&character, &GlbOptions)` writes glTF 2.0 binary: the joints as nodes with one skin, each part a skinned mesh with its full skin sets as `JOINTS_n` and `WEIGHTS_n` and its reduced palette as `_JOINTS_REDUCED` and `_WEIGHTS_REDUCED` (`Palette::Full`), or the reduced palette alone as set 0 (`Palette::Reduced`); morph targets as sparse accessors with deltas under `morph_epsilon` (1 micrometre) zeroed and their names in `extras.targetNames`; vertex colours; materials. With a pose the joints' nodes carry it, so the file shows the posed character and stays rigged.

## Animation GLB

`animation(&character, &clips, &GlbOptions)` writes the character at its neutral bind with each `ClipFrames` (every joint's local matrix at sample times) as a glTF animation of the joint nodes, linear, rotation on every joint and translation and scale where they move. `sample_clip(model, shape, skeleton, clip, fps, playback)` samples a frg-motion clip retargeted onto the body's frg-pose skeleton into those frames through frg-pose and frg-body, so they pose the `rigged` document exactly.

## Game GLB

`game(&character, &name_map, &GameTable::builtin(), &clips, &GlbOptions)` writes the character on a reduced skeleton whose joints carry the anatomical humanoid names game engines map automatically, from our own table `data/game.json` (55 joints picked through a frg-motion name map, `NameMap::builtin(&skeleton.base)` for the form3d bodies). Joints not in the table are merged into their nearest kept ancestor with their weights summed, the result reduced to four influences per vertex by frg-weights and written as one skin set; pose and clips follow joint by joint. `game_character` gives the converted character, clips and `GameMap` without writing.

## OBJ and CSV

`obj(&[ObjMesh], mtllib)` writes posed surfaces (an evaluated body's `render_mesh`, placed parts) as Wavefront OBJ text, `mtl` a plain material library. `csv(&readings, &pins, Some((&slider_table, &values)))` writes frg-measure's tapes (pinned target, fitted value, residual, centimetres) and the body sliders (minimum, maximum, default and value as shown) as one RFC 4180 table.

## Alembic hair

`Curves` holds `Curve`s, each a polyline from root to tip with a radius and colour per point, the root's texture coordinate, a lock id and a guide flag (`Curve::tapered` builds the fibre taper). `alembic(&curves)` writes an Ogawa Alembic archive with an Xform holding one `AbcGeom_Curve_v2` of linear curves: `P`, `nVertices`, `width` (diameters), `uv` per curve, bounds, and `radius`, `color`, `offsets`, `lock_id`, `guide` and `root_uv` as arbitrary geometry parameters. Static groom, one sample.

`alembic_groom(&curves, GroomUnits::default())` (0.15.0) writes the same groom in the public groom attribute convention that game-engine groom importers read: guide curves and strands as two curve objects (`<name>Guides`, `<name>Strands`), the constant `groom_version_major` and `groom_version_minor` (1 and 5), per curve `groom_guide`, `groom_group_id` (the lock id), `groom_id` and `groom_root_uv`, per point `groom_color` and `groom_width` (the diameter), in centimetres with Z up by default (`GroomUnits { units_per_metre, z_up }`).

## Hair from frg-groom

`curves_from_fibres(name, &fibres, head.origin)` and `curves_from_guides(&groom, head.origin)` turn frg-groom's fibres and guides (head frame) into `Curves` in the body's frame for `alembic`. `add_hair(&mut character, head_joint, head.origin, head_centre, Some(&fibres), Some(&brows.ribbons), Some(&lashes))` adds game-ready hair as rigid parts on the head joint: one card per lock (`lock_cards`, with our strand alpha texture `card_texture`), the brow ribbons with vertex alpha, the lash cards with their coverage map.

## Surfaces

`Surface::skin(&LookRecord)` maps frg-look's skin onto glTF PBR with `KHR_materials_ior`, `KHR_materials_clearcoat` (the oil lobe) and `KHR_materials_sheen` (fuzz), the subsurface colour and radii in the material's extras; `Surface::eye` carries frg-look's eye texture as a PNG; `Surface::tinted` takes its colour from vertex colours; `Surface::plain` is a colour and a roughness.

## The mouth

`mouth_surfaces` and `add_mouth` add frg-mouth's teeth, gums and tongue as rigid parts placed by its `Placement` at bind: the upper arch on the head joint, the lower arch and tongue on MHR's `c_jaw` (on MPFB2 the head), the tints as vertex colours.
