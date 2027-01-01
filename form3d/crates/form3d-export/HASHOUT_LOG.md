# HASHOUT_LOG · form3d-export

Context log for `crates/form3d-export`, form3d's exporter. In-code comments stay near zero; the reasons live here. Newest entry first within each section.

## Table of contents

- why a new crate, its name, version and dependencies
- src/glb.rs · the GLB container and the accessor builder
- src/character.rs · the character as a skeleton and parts
- src/rigged.rs · the rigged GLB: palettes, morph targets, the pose
- src/anim.rs · the animation GLB and clip sampling
- src/game.rs, data/game.json · the game skeleton and its names
- src/text.rs · OBJ and CSV
- src/curves.rs, src/alembic.rs · hair curves and the Alembic writer
- src/hair.rs · the groom join: curves from frg-groom, lock cards, brows and lashes
- src/surface.rs, src/png.rs · materials from look records, the eye texture, stored PNG
- src/mouth.rs · the mouth follows the face controls in a GLB (S-formrig-012); the mouth as rigid parts
- patents

## why a new crate, its name, version and dependencies
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.form3d-export
- kind: decision
- logged: v0.14.0 · 2026-12-20

The plan (full-scope 3, the exports row of spec 7.3) puts every export in a new form3d crate. It was first written as `frg-export`; the coordinator ruled before its first commit that FormRig already has an app crate of that name and builds form3d's crates as path dependencies in the same workspace, so it is `form3d-export` (Rust `form3d_export`), like `form3d-view`, the other crate written in form3d rather than extracted from FormRig. It starts at the pack version it first ships in, 0.14.0. Law 4: bytes out, no file, network or process I/O, no threads; the app writes the bytes where the user chose. Dependencies are workspace crates and glam, serde and serde_json only: no gltf, png or alembic crate, so nothing is added to `pack.py`'s registry or licence table and the crate builds for `wasm32-unknown-unknown`.

## src/glb.rs · the GLB container and the accessor builder
- refers-to: src/glb.rs :: Gltf, Gltf::floats, uints, sparse_vec3, finish, split
- kind: decision
- logged: v0.14.0 · 2026-12-20

glTF 2.0 written by hand with serde_json: one buffer, buffer views four-byte aligned, accessors with min and max where the specification requires them (positions, morph positions, animation inputs). Integer accessors take the narrowest type that holds their largest value (bytes only where allowed, never for indices, which some engines refuse as bytes); a three-component byte or short accessor would get a padded stride, which no export here uses. Every float goes through `finite`, since JSON has no NaN. A sparse morph accessor has no buffer view of its own (glTF reads zeros) and lists only the non-zero deltas; one with none at all keeps neither view nor sparse block, which the specification allows. `split` is the reader's half: it checks the header, the version, the length and the chunk order, and is what the checks re-read every export with.

## src/glb.rs · a sparse accessor whose every element is given
- refers-to: src/glb.rs :: sparse_vec3
- kind: fix
- logged: v0.19.0 · 2027-01-01

The declared bounds began at zero, which is right while some elements are left out and read as zero. A shape that moves every point of a small mesh (a tongue, teeth) has no such element, and the Khronos validator refused the file for bounds that no element reaches. They begin empty then.

## src/character.rs · the character as a skeleton and parts
- refers-to: src/character.rs :: Character, Part, Joint, from_document, rigid
- kind: decision
- logged: v0.14.0 · 2026-12-20

Every export starts from one neutral value: a skeleton (names, parents, local rest transforms, inverse binds) and parts, each a frg-core mesh in bind space with its skin sets, morphs, optional linear vertex colours, a surface and the reduced palette. `from_document` reads frg-body's `rigged` document (a node per joint plus the body's mesh node) by its skeleton, so frg-facesolve's `write_morphs` targets and any other frg-core document come along unchanged. Garments arrive as parts with their own skin sets (frg-weights' `transfer_garment`). `rigid` skins a mesh wholly to one joint instead of parenting it under the joint node: engines import a skinned mesh under one skin more reliably than a mesh hung on a bone, and the part then poses exactly like the joint.

## src/rigged.rs · the rigged GLB: palettes, morph targets, the pose
- refers-to: src/rigged.rs :: rigged, build, part, skeleton, influences, pack, largest_four, Palette, GlbOptions
- kind: decision
- logged: v0.14.0 · 2026-12-20

Spec 7.3 asks for several `JOINTS_n` and `WEIGHTS_n` sets with the full weights plus the four-weight reduced palette. A glTF renderer sums every `JOINTS_n` set, so both cannot be standard attributes of one primitive. `Palette::Full` writes the full sets as `JOINTS_n`, `WEIGHTS_n` and the reduced palette as the application attributes `_JOINTS_REDUCED` and `_WEIGHTS_REDUCED` (the specification reserves a leading underscore for those); `Palette::Reduced` writes only the reduced palette as set 0, for engines that read one set. A part with no reduced palette falls back to its four largest weights renormalised. Weights are cleaned per vertex over all sets before writing: duplicate joints merged, zero and negative weights dropped, sorted, normalised, unused slots joint 0 weight 0, so the validator's normalisation and duplicate checks pass whatever the source; a vertex with no weight goes wholly to joint 0. Morph targets: a delta under `morph_epsilon` (1e-6 m by default, the spec's sub-micrometre noise) is zero, the rest go into sparse accessors with the names in the mesh's `extras.targetNames`, the common convention, and the default weights from the document or the character. Inverse bind matrices have their last row written as exactly 0, 0, 0, 1: an inverted f32 matrix leaves 0.99999988 there, which the Khronos validator rejects as an invalid inverse bind. A pose is written as the joints' node transforms (the skinning data stays at bind), so the same file is a posed and a rigged character. Measured on form3d-bodies 0.3.0 at 1.75 m in contrapposto: the posed GLB, re-read with the gltf crate and skinned by its own data, matches frg-body's evaluation without correctives to 0.0005 mm (MPFB2) and 0.0007 mm (MHR LOD 1); the reduced palette alone is within 1.74 mm of the full skin on MPFB2 (638 vertices had more than four influences) and 0.001 mm on MHR, which has none. A reader must accept application attributes: the Khronos validator does, the Rust gltf crate refuses `_JOINTS_REDUCED` as an invalid semantic unless its `extras` feature is on (seen in scratch); an app that hands GLBs to a strict reader can write `Palette::Reduced`, which has none.

## src/anim.rs · the animation GLB and clip sampling
- refers-to: src/anim.rs :: animation, sample_clip, write_clips, ClipFrames
- kind: decision
- logged: v0.14.0 · 2026-12-20

Spec 7.3: a neutral bind with the selected clips. The bind is the body's own rest, the one its skin was made in (`rigged`), and any pose on the character is dropped, so a viewer that ignores the animations shows the neutral character. We did not re-bind to an A pose: re-binding a mixed-weight skin at another pose is not the same deformation (frg-body's log says so for its proportion channels), and the animations carry absolute local transforms, so the bind pose does not change what plays. A clip is handed over as `ClipFrames`, every joint's local matrix at each sample time, which is engine-neutral; `sample_clip` makes them from a frg-motion clip retargeted onto the body's frg-pose skeleton by evaluating each sample through `frg_pose::evaluate` (correctives off) and taking `Evaluated::locals`, the matrices that pose `rigged`'s document, root placement included. That costs one body evaluation per sample (1,596 samples of a walk and an idle at 30 per second in 1.8 s on this machine) and is exact by construction. Each joint gets a rotation channel (quaternions kept in one hemisphere from sample to sample so linear interpolation does not take the long way), translation and scale channels only where they leave the rest by more than 1e-6, all linear. Measured on both bases at 1.75 m with the Rocketbox walk `f_walk_cool_01` and idle `f_idle_waiting_02` retargeted by frg-motion: the GLB re-read with the gltf crate and skinned from its own animation data at three keyframes each matches frg-pose's evaluation to 0.0006 mm (MPFB2) and 0.0009 mm (MHR), the lowest vertex within 0.2 mm (MPFB2) and 3.8 mm (MHR) of the floor.

## src/game.rs, data/game.json · the game skeleton and its names
- refers-to: src/game.rs :: game, game_character, GameMap, GameTable; data/game.json
- kind: decision
- logged: v0.14.0 · 2026-12-20

Spec 7.3 names a reduced skeleton with Mixamo's joint names. Law 6 rules out Mixamo's names and formats, and the brief asks for the common game-engine convention in a table of our own. The convention chosen is the anatomical humanoid one that game engines' humanoid importers map without help (hips, spine, chest, upper chest, neck, head, jaw, eyes, shoulders, upper and lower arms and legs, hands, feet, toes, three segments per finger named proximal, intermediate and distal, sides as a Left or Right prefix): plain anatomical words, written by us as `data/game.json` (55 joints), compiled in with `include_str!`. Each entry picks a body joint by a frg-motion name map slot and its place in the slot's chain (negative from the far end), so one table serves MHR's and MPFB2's built-in maps and any map an app brings; with a three-joint spine `Spine`, `Chest` and `UpperChest` are its three joints, with MHR's four the second is merged into `Spine`; a slot a base lacks (MPFB2's jaw and eyes) is skipped. Every other joint is merged: its weights are summed onto its nearest kept ancestor (the first game root when it has none, such as a root above the pelvis), the kept joints keep their bind world matrices exactly, so the inverse binds are unchanged, and their rest, pose and clip locals are their world matrices taken relative to their new parents. The merged weights are then reduced to four influences per vertex by frg-weights' exact reduction over 24 seeded sample poses (40 degrees, seed 7) on a document of the game skeleton, and written as one skin set. Measured at 1.75 m with the Rocketbox walk and idle: MPFB2 keeps 52 of 53 joints (only `Root`, which has no weights) and its game GLB, skinned from its own data at a keyframe, is within 0.010 to 0.014 mm on average (largest 3 to 4 mm, from the reduction) of the full rig; MHR keeps 55 of 127, merging its twist and foot detail joints, and the gap is 1.3 to 2.7 mm on average with 24 to 52 mm at worst in the forearms and thighs during the idle, where MHR's twist joints carried part of the turn. That is the cost of a skeleton without twist joints; an engine that wants them can take the rigged GLB instead.

## src/text.rs · OBJ and CSV
- refers-to: src/text.rs :: obj, mtl, csv, ObjMesh
- kind: decision
- logged: v0.14.0 · 2026-12-20

OBJ takes posed surfaces as they are (an evaluated body's `render_mesh`, with its correctives, and any placed part) rather than posing the character itself: posing is frg-body's and frg-drive's (law 9), and the evaluated body is the surface the user saw. One `o` per mesh, `v`, `vt`, `vn` and one-based indices counted on across meshes, six decimals (a micrometre in metres), names with spaces replaced so every reader splits them the same; `mtl` gives a plain library (diffuse from the linear colour, a Phong exponent from roughness by 2/r^4 - 2, our mapping). CSV follows RFC 4180 (CRLF, quoted fields where needed) with one header and a `section` column, so a spreadsheet sorts or filters it: measurements carry the pinned target (empty when not pinned), the fitted value and frg-measure's residual (target minus reached) in centimetres; sliders their minimum, maximum, default and value in the units the user sees (`SliderDef::to_display`), plus a row per side where a slider was set per side. Re-read in scratch with Python's csv module (14 tapes, 30 sliders, the four pins met within 0.0001 cm) and a plain OBJ parse (every face reference in range, 14,517 vertices, floor at 0).

## src/curves.rs, src/alembic.rs · hair curves and the Alembic writer

### the groom attribute convention (P-022)
- refers-to: src/alembic.rs :: alembic_groom, GroomUnits, GROOM_VERSION, Pod::I16
- kind: fix
- logged: v0.15.0 · 2026-12-21

Round 4's replay (unit exports) found our archive holds one curve object with our own attribute names in metres and Y up, so a game-engine groom importer sees no guides, groups or widths. The convention such importers read is public: Epic Games' page "Using Alembic for Grooms in Unreal Engine" (read 21 December 2026 EST) lists `groom_version_major` and `groom_version_minor` (int16, required, 1 and 5), `groom_guide` (0 or 1, per curve or constant), `groom_group_id`, `groom_id` (int32 per curve), `groom_root_uv` (float2 per curve), `groom_color` (float3 per point), `groom_width` (per point; 1 cm when missing) and lowercase `groom_` names; it states no up axis and no object names. The names come from that page, not from the reference; we chose the rest. `alembic_groom` writes them, per curve and per point as listed, the version pair as constant geometry parameters (a 16-bit integer type added to the writer for them), guides and strands as two curve objects (`<name>Guides`, `<name>Strands`, our names; the convention tells guides apart by `groom_guide`, which we also write), in centimetres with Z up by default (`GroomUnits`; the quarter turn about X maps our +Y to +Z), widths as diameters in the same units. `alembic` keeps form3d's own layout for tools that read it. Replay: 2 of 6 before, 6 of 6 after (every attribute the reference writes is present, both archives Ogawa, guides split from strands). Still not opened in an Alembic tool here (no abcls or Blender on this machine), as the entry below says for `alembic`.

### the writer
- refers-to: src/curves.rs :: Curve, Curves, Curve::tapered; src/alembic.rs :: alembic, Ogawa, Writer
- kind: decision
- logged: v0.14.0 · 2026-12-20

The groom lane (frg-groom) was still being built, so the writer takes a neutral curve type of ours: a polyline from root to tip in metres with a radius and a linear colour per point, the root's texture coordinate, a lock id and a guide flag; frg-groom's guides and strands map onto it in a small join. `Curve::tapered` is the spec's fibre taper, radius times 1 - k t^4 over arc length (k = 0.92 gives the spec's tip). Spec 5.4's export is Alembic, Ogawa, an `AbcGeom_Curve_v2` under an Xform, static. Our own writer: the reference app's TypeScript writer was not read, and no Alembic code is linked or copied. The layout was learned from two permissive sources read as documentation: ogawa-rs 0.4.0 (MIT or Apache-2.0, the reader FormShot links) and the Alembic library's own source (BSD-3-Clause, Lucasfilm and Sony), its Ogawa chunk layout and its AbcCoreOgawa property and object header encoding. What we write: the 16-byte Ogawa header (frozen, version 1), the archive group (file version 0, library version 10800, the top object, archive metadata, one time sampling, the indexed metadata table), objects as their property compound, their children and a headers chunk closing with 32 bytes of hashes, compounds as their properties and a headers chunk (info word, sample count, name, metadata index or inline text, sizes by the byte-size hint), scalar samples as a 16-byte key and the bytes, array samples as that and an empty dimensions chunk. Alembic's keys and hashes are its own hash functions; readers use them only to share and compare samples, so ours are FNV-1a based and documented as such. Properties: `P` (point), `nVertices`, `curveBasisAndType` (linear, non-periodic), `.selfBnds`, `width` per point (Alembic widths are diameters, so twice the radius), `uv` per curve (the root's), and in `.arbGeomParams` per point `radius` and `color` (rgb), per curve `offsets` (first point index, the spec's offsets), `lock_id`, `guide` (int32 0 or 1, read by more tools than a bool) and `root_uv`, each geometry parameter with the `isGeomParam`, `geoScope`, `podName`, `podExtent`, `arrayExtent` and `interpretation` metadata Alembic's readers check. One quirk handled on purpose: ogawa-rs reads the last entry of the indexed metadata table as empty, so the table ends with an entry no property uses (`form3d=end`); readers that index correctly never look at it. Re-read in scratch with ogawa-rs on a synthetic 293-curve groom on the MPFB2 scalp: the Xform and the curves object with their schemas, 7,032 points and 293 curves, linear type, widths, uv, bounds, the sum of every position equal to the written one to the last printed digit, and every arbitrary parameter with its count and values (18 guides, offsets counting by 24). Not run: the Alembic library's own tools (`abcls`, `abcecho`), which would read it the way Houdini, Maya and Blender do; building them in the sandbox was blocked, so the owner should open one file in one of those before relying on it.

## src/hair.rs · the groom join: curves from frg-groom, lock cards, brows and lashes
- refers-to: src/hair.rs :: curves_from_fibres, curves_from_guides, lock_cards, card_texture, add_hair; src/surface.rs :: Surface::alpha_cutoff
- kind: decision
- logged: v0.14.0 · 2026-12-20

When the groom lane landed, the neutral curve type stayed (the Alembic writer and any other groom source use it) and the join became constructors: `curves_from_fibres` carries frg-groom's `Fibres` over value for value (radius, colour, root texture coordinate, lock, the guide flag), `curves_from_guides` writes a groom's guide stations tapered from its fibre width and coloured by its pigment. frg-groom works in its head frame, whose origin is the head joint of the body it was grown on and whose axes are the body's, so a translation by `Head::origin` puts hair in the body's frame; checked against the rigged bind, the head joint and `Head::origin` agree to 3e-8 m. Spec 5.4's GLB lock cards for games: one card per lock, its spine the lock's mean fibre point by point (frg-groom gives every fibre the same number of points), lying across the head (side vector perpendicular to the spine and to the direction out from a head centre the caller gives), as wide as twice the lock fibres' spread across it (never under four fibre radii), the lock's mean colour per point as vertex colour; the card texture is ours, strands as alpha from a fixed xorshift seed with the fibre taper, white so the vertex colours tint it, written with an alpha cutoff (`alphaMode` MASK at 0.35), which game engines sort without trouble. Brows come over as frg-groom's tapered ribbons with their vertex alpha (blended), lashes as its cards with its coverage map (RGBA, colour in RGB) as their texture and white vertex colours. All hair parts are rigid on the head joint. Measured with form3d-groom 0.1.0 at 1.75 m: `long_waves` on MPFB2 (13,640 fibres, 440 guides, 32 points each) and `bob_a_line` on MHR (13,860 fibres, 420 guides) written as Alembic (14.4 and 14.6 MB) and re-read by ogawa-rs with the sum of every position, the curve count and the 440 and 420 guide flags matching; the rigged GLBs with lock cards (704 and 672 cards), the `bold` brows and the `long` lashes pass the Khronos validator with no error or warning.

## src/surface.rs, src/png.rs · materials from look records, the eye texture, stored PNG
- refers-to: src/surface.rs :: Surface::skin, Surface::eye, Surface::tinted, write; src/png.rs :: encode
- kind: decision
- logged: v0.14.0 · 2026-12-20

Skin maps frg-look's OpenPBR skin onto glTF's ratified extensions: base colour from the pigment, the broad lobe as roughness, the shared IOR as `KHR_materials_ior`, the oil lobe as `KHR_materials_clearcoat` (its weight and roughness), fuzz as `KHR_materials_sheen`. glTF has no ratified subsurface radius, so the subsurface colour, per-channel radii in millimetres (frg-look's mean free path) and anisotropy go into the material's `extras` for FormShot and other renderers that read them, rather than into an unratified extension the validator would flag. The eye carries frg-look's whole eye texture (front-hemisphere projection, radius 0.5 at 90 degrees) as the base colour texture, the iris atlas built at half the texture's width; teeth, gums and tongue take their colour from the vertex tints. Images are PNG written by our own encoder with stored deflate blocks (CRC-32 and Adler-32 written out), so the bytes are the same on every platform and no compression crate is needed; the eye texture at 256 pixels costs 257 KB.

## src/mouth.rs · the mouth follows the face controls in a GLB (S-formrig-012)
- refers-to: src/mouth.rs :: add_mouth_morphs
- kind: fix
- logged: v0.16.0 · 2026-12-21

An exported MHR character drives its face by the skin's morph targets, and nothing told the teeth to move (see frg-mouth's log, src/follow.rs). `add_mouth_morphs` writes frg-mouth's `ArchMotion`s as morph targets on the parts `add_mouth` returned: each vertex's delta is the control's rigid motion of its arch applied to the bind position (the upper arch for parts named `upper`, the lower for the lower teeth, gum and tongue), normals likewise, under the control's name, so a viewer or app that sets `grin` or `jaw_open` on every mesh moves the mouth with the face. The writer already keeps targets sparse (`GlbOptions::morph_epsilon`). MHR at 1.75 m: 72 skin targets and 20 on each of the four mouth parts, 11.1 MB; Grin through the targets alone keeps every crown 1.00 mm inside the skin, as frg-mouth computed. An additive function; `add_mouth` is unchanged. After review (same day) it is all or nothing: every index and part name is checked before the first target is written, where a bad index used to return `Err` with the earlier parts already changed; and the arch comes from the exact names `add_mouth` writes (one set of constants for both), where any part without `upper` in its name used to take the lower arch's motion. The skin's `extras` (src/surface.rs) carry frg-look's `openpbr_skin().subsurface_color`, so since 0.16.0 that value is the skin's whole albedo in every exported GLB.

## src/mouth.rs · the mouth as rigid parts
- refers-to: src/mouth.rs :: add_mouth, mouth_surfaces
- kind: decision
- logged: v0.14.0 · 2026-12-20

frg-mouth's meshes are in millimetres in the mouth frame and its `Placement` carries them into the body by joint matrices. At export, `Placement::upper` and `lower` take the character's bind world matrices (the inverse of each inverse bind), so the arches sit where the app shows them at rest; the upper teeth and gum are skinned to the head joint, the lower teeth, gum and tongue to MHR's `c_jaw` or, on MPFB2, which has no jaw joint, to the head with the jaw closed. All upper crowns are one part and all lower crowns another, to keep the node count small. Tints are frg-mouth's sRGB bytes, decoded to linear `COLOR_0`, the crown shadow already in them; incisal translucency in their alpha is not written (glTF's vertex alpha would need a blended material). Our roughness and IOR constants: enamel 0.28 and 1.62, gums 0.42, tongue 0.55, both 1.4.

## patents
- refers-to: src/**
- kind: decision
- logged: v0.14.0 · 2026-12-20

Writing file formats is not one of the plan's patent areas (section 6). The reduced palette comes from frg-weights' four-influence reduction, whose patent check is in that crate's log; nothing here skins, blends or deforms a mesh (the checks skin re-read GLBs in scratch code only), so law 9 is not engaged.
