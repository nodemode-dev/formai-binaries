# HASHOUT_LOG · form3d

Living context log for `form3d/`. In-code comments stay near zero; the reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Read this before editing. Newest entry first within each file.

## Org-navi-map

```text
form3d/
├── Cargo.toml            the workspace, [workspace.metadata.form3d] version, FormRig's package fields, deps and profiles
├── Cargo.lock            crates.io versions pinned to FormRig's native/Cargo.lock
├── rust-toolchain.toml   Rust 1.99.1, FormRig's
├── crates/               FormRig's crates, unchanged, without their tests
│   ├── frg-body/         form3d's own parametric body over the form3d-bodies data pack: src/, README.md, HASHOUT_LOG.md
│   ├── frg-measure/      form3d's own tape measures and pinned-measurement solve: src/, data/tapes.json, README.md, HASHOUT_LOG.md
│   ├── frg-facesolve/    form3d's own face solving and face rig (markers, marker sculpt, precision layer, fairing, controls, jaw): src/, data/, README.md, HASHOUT_LOG.md
│   ├── frg-layers/       form3d's own edit layers and crease clearance: src/, README.md, HASHOUT_LOG.md
│   ├── frg-pose/         form3d's own posing: src/, data/stances.json, data/mhr.json, data/mpfb.json, HASHOUT_LOG.md
│   ├── frg-attach/       form3d's own accessory bindings: src/, HASHOUT_LOG.md
│   ├── frg-motion/       form3d's own motion: clip format, retargeting, full-body IK, stance pass, idle: src/, HASHOUT_LOG.md
│   ├── frg-mouth/        form3d's own teeth, gums, tongue, lip strips and mouth placement: src/, data/crowns.json, README.md, HASHOUT_LOG.md
│   ├── frg-groom/        form3d's own hair grooming, brows, lashes and the .fgroom file: src/, HASHOUT_LOG.md
│   ├── frg-hairsim/      form3d's own hair guide dynamics: src/, HASHOUT_LOG.md
│   ├── frg-look/         form3d's own skin, makeup, eye and look records: src/, examples/bake.rs, README.md, HASHOUT_LOG.md
│   ├── frg-toon/         form3d's own stylised head and outlines: src/, README.md, HASHOUT_LOG.md
│   ├── frg-tissue/       form3d's own body and facial soft tissue: src/, HASHOUT_LOG.md
│   ├── frg-photofit/     form3d's own photo fitting and TensorFlow Lite reader: src/, HASHOUT_LOG.md
│   ├── frg-dna/          form3d's own DNA reader and writer, bring-your-own only: src/, HASHOUT_LOG.md
│   ├── frg-gnm/          Google's GNM Head read from form3d-gnm, evaluation ported from its reference: src/, data/controls.json, README.md, NOTICE.md, HASHOUT_LOG.md
│   ├── frg-basemesh/     form3d's own reader of the form3d-basemeshes pack, rigged and ready to pose: src/, HASHOUT_LOG.md
│   ├── frg-cloth/        form3d's own live cloth with a hand that grabs it: src/, examples/tube.rs, HASHOUT_LOG.md
│   ├── frg-regroom/      form3d's own hair from a mesh: src/, examples/mesh_hair.rs, HASHOUT_LOG.md
│   ├── frg-figure/       form3d's own reader of whole characters, with parts, joints, faults and fixes: src/, data/conventions.json, HASHOUT_LOG.md
│   ├── frg-transfer/     form3d's own transfer of sliders, parts, tapes, expressions and garments' moves to a body that keeps its own surface: src/, HASHOUT_LOG.md
│   ├── form3d-export/    form3d's own exports: GLB (rigged, animation, game), OBJ, CSV, Alembic: src/, data/game.json, README.md, HASHOUT_LOG.md
│   └── form3d-view/      form3d's own wgpu viewport: src/, src/shaders/*.wgsl, examples/studio.rs, README.md, HASHOUT_LOG.md
├── pack.py               the archive, the record, SHA256SUMS, release notes
├── records/              form3d-<version>.json
├── LICENSE, NOTICE.md, THIRD-PARTY-NOTICES.txt, CLAUDE.md, README.md, CHANGELOG.md, HASHOUT_LOG.md
```

## Table of contents

- the pack as a whole · where it comes from; which crates; why the crates keep version 0.17.1; why the tests stay in FormRig
- crates/frg-core/src/host.rs · the browser seam for time and threads
- crates/frg-body · the solver hooks; why a new crate, and its name and version; the data stays outside; the evaluation order; skeleton from shape; skinning only through frg-drive; the presets and their constants; the height pin and grounding; MHR bone proportions and the rigged document; what is not there yet
- crates/frg-body/HASHOUT_LOG.md · 0.5.0 on: the joins for frg-layers and frg-facesolve; the slider table as data; the MHR rows by tape transfer from MPFB2; the narrow-shoulder limit and the abduction hint; adults only; MPFB2 joint rotations through the parameter transform; the blend; patents (none engaged); what is not there yet
- crates/frg-measure · why a new crate, and what it builds on; tapes by anatomy, resolved into fixed samples; the solve; what is not there yet
- crates/frg-measure/HASHOUT_LOG.md · 0.5.0 on: the fat adjustment; the shoulder height tape; the macros the solve moves; what is not there yet
- crates/frg-layers · why a new crate; segments from roles and skin weights; bind space through evaluate_with and the fixed order; joint moves through evaluate_layered; millimetres at the pinned height; proportions with carry; contours; arm, shin, back and foot; patches in material coordinates; crease clearance with its patent check; the F3LAYR record (its own `crates/frg-layers/HASHOUT_LOG.md`)
- crates/frg-pose · posing: why a new crate; the pose model (stance, deltas, limits, followers, placement); stances by direction and the library; hinges; the floor, the seat and the soles; two-link IK and the view-plane clamp; hip, chest and head drags; mirroring; joint limits (MHR's own, ours for MPFB2); the abduction hint; the joins with frg-body 0.5.0; patents and law 9; what is not there yet (its own `HASHOUT_LOG.md`)
- crates/frg-attach · accessories: why a new crate; joint and surface bindings; what survives shape and pose; the record; patents and law 9; what is not there yet (its own `HASHOUT_LOG.md`)
- crates/frg-face/HASHOUT_LOG.md · eye motion: why in frg-face; determinism without a clock; the constants and their sources; the twelve channels; patent note (US 9,786,082 differs)
- crates/frg-facesolve/HASHOUT_LOG.md · the face rig: why here and its version; our control names and the capture lists as data; evaluation order, eyes and morph targets; morph targets through frg-body's seam map; jaw edits in the neutral frame; the lower jaw's rigid motion; the fairing operator and law 9; the patent check (US 10,740,968 B2) and why there is no delta-mush interpolation
- crates/frg-mouth · its own `HASHOUT_LOG.md`: our crown templates and the crown builder; the arch form, placement by contact width, tooth frames, default offsets and settle; the gingival cuff; the exact occlusion contact and the hinge closure; the dental CAD patent search; the tongue corridor and fit; the crown shadow; the tints; determinism; the lip strips, furrows and chapping; the lip contour model, strip coordinates and fit; placement in the MHR and MPFB2 heads, the jaw ride, the face rig's jaw driving the lower arch, and the first lip contour; what is not there yet
- crates/frg-groom · why a new crate; units and frames; determinism; the head (anchors, hairline, scalp skin, two fields from the closed body, capsules); root sampling and Horn's fit; the closest-point transform; recipes (regions, combing, holding hair off the body, fringe and hem, updos, texture); edit records and their units; followers, the curl and its GroomLab licence check; pigment; brows; lashes and lid lines; mesh-to-groom; the `.fgroom` format (its own `crates/frg-groom/HASHOUT_LOG.md`)
- crates/frg-hairsim · why a new crate; the patent record (US 11,270,041 B2, US 7,616,204 B2, US 9,785,729 B2, US 9,443,341 B2, US 9,449,417 B1, US 8,803,887 B2) and the method chosen; head frame and inertia; forces and constants; the implicit step; contact; hair-to-hair contact; hold, mass ramp, pin and balance; the shake test; what was checked (its own `crates/frg-hairsim/HASHOUT_LOG.md`)
- crates/frg-look · why a new crate, its name, version and dependencies; no patent area; the Wyman fits and the licence check; equal-energy white and the matrices; the licence check of the spectra; our hemoglobin bands; two layers by Kubelka-Munk; the gain and its chroma compression; the profile fitted by six Gaussians; the curvature lookup; mean free path; two GGX lobes; regional modifiers by anchors; skin detail on a torus; detail from a photo; makeup on a face chart; the eye schema, palette, atlas, vessels and texture; look records and the OpenPBR mapping; the bake example (its own `crates/frg-look/HASHOUT_LOG.md`)
- crates/frg-toon · why a new crate; sections in head heights; eye apertures cut and snapped; the eyeballs; the painted mouth; outlines from a welded topology; four kinds of edge; smooth silhouettes; lifting and the inverted hull (its own `crates/frg-toon/HASHOUT_LOG.md`)
- crates/frg-tissue · patents (XPBD and stable Neo-Hookean claims in force, how each method differs); implicit Euler, the energy, the regions and constants; skull registration; the facial cage, sliding layer, cable spread, solve, fade and fairing; the reduced brow model; the jaw: mandible nodes follow the face rig's lower jaw, counted once; what is not there yet (its own `crates/frg-tissue/HASHOUT_LOG.md`)
- crates/frg-photofit · the runtime licence choice (our own TensorFlow Lite reader, no new dependency); the interpreter and its check against the reference runtime; MediaPipe's pre- and post-processing; the marker table; camera, pose fit, marker moves; the lip model fit is frg-mouth's; the lip contour (its own `crates/frg-photofit/HASHOUT_LOG.md`)
- crates/frg-dna · the source licence check (OpenRigLogic MIT used, DNA Calibration not); the warning and acceptance; versions and kept layers; the frame; the cross-check with OpenRigLogic (its own `crates/frg-dna/HASHOUT_LOG.md`)
- crates/frg-motion · motion: why a new crate; the patent check (retargeting, full-body IK, stance, aim, loops, idle; NVIDIA US11270041B2, EA US11113860B2, Autodesk US9959655B2, Adobe US11170551B1, EA US12524943B2 and US12444115B2); F3CLIP and sampling; name maps and slots; calibration, transfer, chains by length fraction, root scaling; contacts and holds; the full-body IK; the stance pass and the swing-foot lift; aim goals; MHR's forearm twist; loop crossfade; the procedural idle; the index; measured; what is not there yet (its own `crates/frg-motion/HASHOUT_LOG.md`)
- crates/frg-weights · form3d's additions to FormRig's crate: the patent check for shape-dependent weights, the four-influence reduction and garment transfer; each method's design and measurements (its own `HASHOUT_LOG.md`, new in 0.7.0)
- crates/frg-facesolve · why a new crate; the face basis: each base's own targets, not ICT-FaceKit's identity modes; markers by profile and probes; the marker solve; the precision layer and fairing; what is not there yet
- crates/form3d-view · the example's measured body and sculpted face; the example's bodies; which presentation path and why; wgpu 30 and its features; skinning only through frg-drive; the shading; picking; uniforms and uploads; what is not there yet
- crates/form3d-view/HASHOUT_LOG.md (new, 0.14.0 on) · the version and dependencies; the rendering patent check (US 7,536,047 B2, US 8,515,157 B2, US 9,142,055 B1, US 12,033,274 B2); per-vertex colour and the scene-keyed cache; skin, eye and toon shading; fibres as strips; toon outlines; studio lights
- crates/form3d-export · why a new crate and its name; the GLB container; the character as skeleton and parts; the rigged GLB (palettes, morphs, the pose, inverse binds, readers of application attributes); the animation GLB; the game skeleton and its names; OBJ and CSV; hair curves and the Alembic writer; the groom join (curves, lock cards, brows, lashes); materials and PNG; the mouth; patents (its own `crates/form3d-export/HASHOUT_LOG.md`)
- crates/frg-facesolve/HASHOUT_LOG.md · 0.15.0: the mask factor, masked handles and the precision record (P-001 to P-004, P-025)
- crates/frg-weights/HASHOUT_LOG.md · 0.15.0: the fallback joint and coordinate checks (P-005, P-006); one-influence faces need no factorisation (P-007)
- crates/frg-pose/HASHOUT_LOG.md · 0.15.0: live mirrored edits and the near Euler branch (P-008, P-009); skinned sole points and the foot lock (P-010)
- crates/frg-layers/HASHOUT_LOG.md · 0.15.0: contact by skin overlap at sampled stations, capped moves (P-011), with a renewed patent search
- crates/frg-body/HASHOUT_LOG.md · 0.15.0: rest offsets close what the global values cannot (P-015)
- crates/frg-motion/HASHOUT_LOG.md · 0.15.0: ground checks and the planted variant (P-012, P-013)
- crates/frg-measure/HASHOUT_LOG.md · 0.15.0: variables at their limits during the solve (P-014)
- crates/frg-face/HASHOUT_LOG.md · 0.15.0: lid_relax fades out in a blink (P-017)
- crates/frg-tissue/HASHOUT_LOG.md · 0.15.0: sanity limits on a registration (P-027); an external load input, one way, and the garment-fit patent US 11,675,935 B2
- crates/frg-photofit/HASHOUT_LOG.md · 0.15.0: the pose fit refuses a head behind the camera (P-027)
- crates/frg-mouth/HASHOUT_LOG.md · 0.15.0: MHR's mouth opens (the band and the bag); teeth seated inside the skin of every expression; no lingual relief (P-026)
- crates/frg-dna/HASHOUT_LOG.md · 0.15.0: the export's wording
- crates/form3d-export/HASHOUT_LOG.md · 0.15.0: the groom attribute convention (P-022)
- crates/form3d-view/HASHOUT_LOG.md · 0.15.0: square corners and a lift in pixels (S-formshot-009)
- crates/frg-hairsim/HASHOUT_LOG.md · 0.15.0: porting settings (P-025)
- crates/frg-groom/HASHOUT_LOG.md · 0.16.0: hair rebuilt (followers, curl that keeps length, rope plies and plaits, whorl, the face, strand brows and lashes, rider, parity items P-018 to P-024, compatibility, checks)
- crates/frg-hairsim/HASHOUT_LOG.md · 0.16.0: stretch held in fast swings; colliders that move; the patent record for the changes; what was measured
- crates/form3d-view/HASHOUT_LOG.md · 0.16.0: the hair pass and its patent check
- crates/frg-anim/HASHOUT_LOG.md (new) · 0.16.0: MHR's joint names (the range of motion join)
- crates/frg-look/HASHOUT_LOG.md · 0.16.0: the epidermis reflects as a thin forward-scattering layer, and where that holds (P-023); the subsurface colour is the whole skin's albedo (S-formshot-011)
- crates/frg-toon/HASHOUT_LOG.md · 0.16.0: the eyeballs are a region of the mesh: split them, seat by the docs (S-formcharacter-013); `only` on a mesh put together by hand
- crates/frg-facesolve/HASHOUT_LOG.md · 0.16.0: MHR's eyes open and the balls sit on their joints (S-formrig-013); the ball's radius belongs to the band that is left
- crates/frg-mouth/HASHOUT_LOG.md · 0.16.0: the mouth follows the face controls (S-formrig-012); patents; a control or pose left short is an error; what the linear blend does
- crates/form3d-export/HASHOUT_LOG.md · 0.16.0: the mouth follows the face controls in a GLB (S-formrig-012)
- crates/frg-photofit/HASHOUT_LOG.md · 0.16.0: the per-base calibration (S-formcharacter-005), checked on renders it was not tuned on, and what binds it (J-M1)
- crates/frg-body/HASHOUT_LOG.md · 0.16.0: a digest of the body file
- crates/frg-body/HASHOUT_LOG.md · 0.17.0: MHR pose correctives are off by default (the owner's decision, US 10,395,411 B2 and US 11,017,577 B2, the opt-in, the warning), and why the saved name changed
- crates/frg-gnm (new) · the pose correctives regressor (patent check: not applied, not carried); exactly the reference and how it was checked; what v4.0 does not use; F3GNM without quantization; triangles, UDIM, groups; the OpenXR conversion; GNM's decoders, our latent draw; the markers, the face mask, the basis, the rig table; the GNM head on a body; adults only; inputs that do not fit are errors; GNM's own teeth, and why the mouth lives here (its own `crates/frg-gnm/HASHOUT_LOG.md`)
- crates/frg-basemesh (new) · refinement numbering, levels as prefixes; shape key weights and the children's heads; joints that follow the sculpt; the eyes follow the skin around them; one call to a posable body; weights to a level; four influences and patents; what is refused (its own `crates/frg-basemesh/HASHOUT_LOG.md`)
- crates/frg-facesolve/HASHOUT_LOG.md · 0.17.0: the opposed pairs and eye channels for other expression bases
- crates/frg-photofit/HASHOUT_LOG.md · 0.17.0: fitting GNM to landmarks; MediaPipe's landmarks measured on GNM; the adult range in the fit
- crates/frg-pose/HASHOUT_LOG.md · 0.17.0: a centre joint's frame lies in the mid-plane; the base meshes' limits and measuring any skinned mesh; pose libraries
- crates/frg-motion/HASHOUT_LOG.md · 0.17.0: the base meshes' map; a pose library onto a skeleton
- crates/frg-hairsim/HASHOUT_LOG.md · 0.17.1: hair held by its length lets go where the body comes to it; the guard tried inside the solve and dropped; patents
- crates/frg-measure/HASHOUT_LOG.md · 0.17.1: girths follow the fat (S-formsculpt-006)
- crates/frg-look/HASHOUT_LOG.md · 0.17.1: freckles gather on the face, not the scalp (S-formsculpt-020), and why the crate keeps 0.16.0
- crates/frg-motion/HASHOUT_LOG.md · 0.17.2: no joint under a head says where the head points (FF-J1)
- crates/frg-core/src/doc.rs · 0.17.2: a material keeps what the file said
- crates/frg-weights/HASHOUT_LOG.md · 0.17.3: a stack survives a file that rounds the weights
- crates/frg-analyze/src/fixes.rs · 0.17.3: what is placed in the world moves with the model
- crates/frg-core/src/doc.rs · 0.17.3: one place for each mesh before it is moved into the world
- crates/frg-anim/HASHOUT_LOG.md · 0.17.3: positions that already hold the offset
- 0.19.0: the reasons are in the crates' own logs: frg-cloth (new; patents, contact, the sheet, forces, the hand, measured), frg-regroom (new), frg-figure (new), frg-transfer (new), form3d-view (pictures, shadows, occlusion, reflections, the rig pass, patches, one tone curve), frg-groom (fields measured where they are asked, a head from any mesh, removing and lengthening hair), frg-body (one tree of boxes), frg-mouth, frg-look, frg-facesolve, frg-basemesh and form3d-export
- Cargo.toml · wgpu in the table; the pack's version in workspace metadata
- Cargo.lock · wgpu's packages added, FormRig's pins kept; versions pinned to FormRig's
- pack.py · widened for wgpu; what it refuses; a reproducible archive from a commit
- NOTICE.md, THIRD-PARTY-NOTICES.txt · the solvers bring no third-party material; the body data's notices live with the data; the viewport's crates; what travels
- .github/workflows/form3d.yml · the toolchain from rust-toolchain.toml, no secrets; only form3d-<version> tags start it

## the pack as a whole

### the single source of truth
- refers-to: CLAUDE.md :: Where the code comes from; README.md :: Cutting a new version
- kind: decision
- logged: v0.2.0 · 2026-12-20

The lead's decision for 0.2.0: form3d is the single source of truth for its crates. FormRig 0.18.0 removed its copies and builds from the pack, so the 0.1.0 guidance (change in FormRig first, copy here file by file) no longer holds. A change to any pack crate is made in `formai-binaries/form3d` through its own pull request, the pack takes a new version, and each app (FormRig, FormSculpt, FormFabric, FormShot, FormCharacter) takes it by updating its carried record and pinned version in its own release. Law 9 (FormRig's law 13) is unchanged. `origin` in the workspace metadata still names ed87c64, where the `frg-*` crates were extracted.

### where it comes from
- refers-to: crates/**
- kind: rationale
- logged: v0.1.0 · 2026-12-20

The owner's decision (clean-room pack README, decisions 1 and 5, and its FormRig addendum) is that rig, skin, weights, controls and face come from FormRig's crates for every 3D app, with FormRig's law 13 binding wherever skinning is touched. form3d publishes them from here the way formvector publishes FormPath's engine, so an app pins a version and a SHA-256 instead of a FormRig commit. The base is FormRig's `native/crates/` at main ed87c64, copied file by file with cp and compared by git blob hash with that commit: every one of the 117 files is identical. It was extracted, not redesigned: FormRig must behave the same after it switches.

### which crates
- refers-to: crates/frg-anim, crates/frg-analyze, crates/frg-rig
- kind: decision
- logged: v0.1.0 · 2026-12-20

The eight named crates need three more FormRig crates: `frg-drive` and `frg-control` use `frg-anim`, `frg-skin` uses `frg-analyze`, `frg-control` uses `frg-rig`. Those three need only `frg-core` and glam, so the closure is eleven crates with no C code, no build script and no I/O. `frg-io` (ufbx, a C library, and the gltf crate) and `frg-ai` are not reachable from any of them and stay out, as the owner ruled. crates.io dependencies are glam, serde and serde_json and what they pull in, all permissive.

### why the crates keep version 0.17.1
- refers-to: Cargo.toml :: workspace.package.version, crates/frg-core/src/lib.rs :: ENGINE_VERSION
- kind: decision
- logged: v0.1.0 · 2026-12-20

`frg-core` exports `ENGINE_VERSION = env!("CARGO_PKG_VERSION")`, and FormRig writes it into saved projects, FBX, glTF and VRM exports and its catalogue. Giving the crates the pack's version 0.1.0 would change what FormRig writes the moment it switches, which is a behaviour change. So `[workspace.package] version` stays FormRig's 0.17.1 and the pack's own version lives in `[workspace.metadata.form3d] version`, which cargo ignores and `pack.py` reads. The crate version moves only when the crates take a new FormRig engine version.

### why the tests stay in FormRig
- refers-to: crates/*/tests (not copied)
- kind: decision
- logged: v0.1.0 · 2026-12-20

Each FormRig crate has a `tests/` folder, and seven of them reach `frg-core/tests/support/humanoid.rs` through `#[path]`. They are FormRig's tests and keep running there (the FormRig addendum: units FormRig already has keep FormRig's own tests); the family rule is that no test is added to a repository unless the owner asks. `cargo check --workspace` does not need them, and no crate has dev-dependencies. If the owner wants them here, they copy over unchanged with the support folder and still resolve.

## crates/frg-analyze/src/fixes.rs

### what is placed in the world moves with the model
- refers-to: crates/frg-analyze/src/fixes.rs :: transformed
- kind: fix
- logged: v0.17.3 · 2026-12-25

Fix Scale, Facing, Up and Origin changed the scene roots and the meshes only. A clip's key replaces its joint's own rotation, position and scale, so on a skeleton whose first joint has no node above it (every skeleton `frg-rig` builds) playing a clip put the character back at the old size and direction: hips at 90 after a scale to metres. Every key of a track on such a joint now takes the same change as the node, turned, moved and scaled, so the clip is the old one seen after the fix, between the keys too. Tracks further down are relative to their parent and stay. Rig markers and face landmarks are positions in the world and move along; the landmarks are changed in place in `ext["face"]`, since this crate depends on `frg-core` alone.

The roots' own transform is now put together from its parts by the same rule as the keys and no longer taken apart from a matrix. The result is the same for every ordinary node; a mirrored root (a negative scale) kept its place but got its mirror axis swapped for another with a turn to match, and a key without that turn would have stood wrong.

Not moved, and lengths in the model's units too: the offsets and world pins of control rig controls (`ext["control"]`), a stored look-at point, and the radii of FormRig's springs and colliders. A fix belongs before those are set up; moving them needs a rule per kind.

## crates/frg-core/src/doc.rs

### one place for each mesh before it is moved into the world
- refers-to: crates/frg-core/src/doc.rs :: Document::separate_meshes, repeat_morph_links; crates/frg-rig/src/apply.rs :: flatten_meshes; crates/frg-skin/src/lib.rs :: flatten
- kind: fix
- logged: v0.17.3 · 2026-12-25

A glTF file can place one mesh with several nodes: two shoes, eyes or gloves are often one mesh used twice. Building a skeleton and binding move each unskinned mesh into world space and set its node to identity, and both loops did that once per mesh, for the first node that used it. The second shoe then showed the first one's vertices at the first one's place. `separate_meshes` runs first and gives every further node a copy of its own, so the two loops, unchanged, find one place for each mesh. A skinned mesh stays shared: its vertices are in the bind space and its node's transform says nothing. Copies are taken even when two nodes stand at the same place, because `frg-skin`'s loop leaves the node it did not move with its old transform.

What a caller sees: the document can have more meshes after a build or a bind than before. The first user keeps the mesh and its number and the copies come last, so component numbers taken before stay right. Names are the mesh's with `_2`, `_3` and so on, the first that is free, because FormRig's export check and engines want them unique. Morph tracks, expressions and joint to morph drivers name a mesh by number, so they are repeated for the copy and it goes on moving with the first; a driver's `id` gets the copy's number behind it. Other references are left to their first mesh: a corrective shape needs a skinned mesh, and a face part names one mesh for one role. A scene with one mesh placed a thousand times grows by a thousand copies; a skin needs every one of them.

Both loops also turn the triangles of a mesh whose matrix mirrors it (a negative scale, the usual way to make the other shoe). The normals were right before, the winding was inside out.

### a material keeps what the file said
- refers-to: crates/frg-core/src/doc.rs :: Material, AlphaMode
- kind: fix
- logged: v0.17.2 · 2026-12-22

FormRig drew and exported Ellie as dark metal. 27 of her 62 materials carry `metallicFactor` 0 beside a metallic-roughness texture; `Material` had no field for it, so FormRig's reader dropped it and both its writers put 1.0. The same place lost `roughnessFactor` (12 of hers), `doubleSided` (all 62), `alphaMode` (two blended, one cut out) with its cutoff, the normal texture's scale and the occlusion strength. All are fields now; `base_color` and `emissive` were there already.

The defaults are what FormRig's glTF writer put for a plain material (metallic 0, roughness 0.8, one-sided) and not glTF's own 1 and 1, so a material made in code looks as before. `AlphaMode::Auto` leaves the writer's old rule in place: blended where the colour's alpha is below 1. A reader of a file sets every field. The struct has no serde and gets none here: FormRig writes documents itself.

A material written with every field named stops compiling, which is one line in FormRig's `gltf_in.rs`; everything that ends in `..Material::default()` goes on. Reading and writing glTF is FormRig's `frg-io` and `frg-gameexport`, which are not part of form3d.

## crates/frg-core/src/host.rs

### the browser seam for time and threads
- refers-to: crates/frg-core/src/host.rs :: Clock, workers, run; crates/frg-skin/src/lib.rs :: bind; crates/frg-facefit/src/hybrid.rs :: fit_jaw; crates/frg-facefit/src/transfer.rs :: fit
- kind: decision
- logged: v0.3.0 · 2026-12-20

On `wasm32-unknown-unknown` `std::time::Instant::now()` panics and `std::thread::scope` cannot spawn, so `frg_skin::bind` (its timing and its worker threads) and the two `frg-facefit` timers panicked in a browser build; FormSculpt had to refuse auto weights there. The crates compiled for wasm32 all along, which is why law 4's check did not catch it: the panic is at run time. The fix is one seam in `frg-core` (every crate depends on it): `host::Clock` (start, seconds), `host::workers(jobs)` and `host::run(workers, work)`. On every target other than `wasm32-unknown-unknown` they are exactly the old calls: `Instant`, `available_parallelism().map_or(2, ..).min(jobs.max(1))`, and a scoped spawn of that many threads, each running the same work loop, so native results, thread counts and reports are unchanged (the `f32` timers now take `seconds() as f32` in place of `as_secs_f32()`, a difference in the last bit of a timing value). On `wasm32-unknown-unknown` the clock reads 0.0 seconds and the work runs once on the calling thread, which drains the same atomic queue, so the weights are the same as one native worker gives. `wasm32-wasip1` and Emscripten keep the native path, since they have a clock. No new dependency (no js-sys for `performance.now()`), so a browser report says 0.0 seconds; an app that wants a time measures around the call. Law 4 says no threads; frg-skin's worker threads came with FormRig and stay on native, now behind this seam. This touches no deformer code: `frg-drive`'s skinning, dual quaternion and delta mush are unchanged, and law 9 (FormRig's law 13) is not engaged.

## crates/frg-body

### the solver hooks
- refers-to: crates/frg-body/src/pack.rs :: crown, influences_of, add_component, descends_from; src/shape.rs :: coefficient_gradient, tent_slope; src/eval.rs :: rest_standing, evaluate_with
- kind: decision
- logged: v0.4.0 · 2026-12-20

frg-measure and frg-facesolve need the shape basis column by column (exact Jacobians, the face basis), the skin influences (regions, the head mask), the joint tree, the crown, and the standing rest body the height pin measures; they get them through these additions rather than by opening the crate's fields, so the F3BODY layout stays private. `coefficient_gradient` is the analytic derivative of MPFB's multilinear corner weights by one macro: the product rule over the corner tents, each tent's slope taken on the segment the value lies in (the right-hand one at a breakpoint, matching `tent`'s value there). `evaluate_with` takes rest-space offsets per mesh vertex, added after the shape and before the correctives and skinning (the same place the correctives go), so a face layer poses with the body; it does not move the skeleton or the height pin, which are measured on the unsculpted body, so a sculpt never changes the pinned height. `evaluate` is now `evaluate_with` with no offsets, so its results are unchanged. The crate moves to 0.4.0, the pack version it last changed in. The tape measures and the staged solver of the 0.3.0 todo are frg-measure's (0.4.0).

### why a new crate, and its name and version
- refers-to: crates/frg-body/Cargo.toml; Cargo.toml :: workspace.dependencies.frg-body
- kind: decision
- logged: v0.3.0 · 2026-12-20

The clean-room FormRig addendum (option B, unit list items 1 to 7) puts the body shape model in a new crate named `frg-body` beside FormRig's; form3d is now where those crates live, so it is made here under that name. Like `form3d-view` it is form3d's own and starts at the pack version it first shipped in (0.3.0); the `frg-*` crates FormRig wrote keep 0.17.1, which `frg-core` reports as `ENGINE_VERSION`. Its dependencies are the workspace's own (frg-core, frg-drive, glam, serde, serde_json): no new crate, no new licence row. Behaviour comes from the clean-room spec section 1.2 and the FormSculpt and FormFabric plans; the code, the presets, the constants and the data layout are ours. Section 1.3 (the Creator body) is behaviour only and is not built; no Creator or MetaHuman data is used.

### the data stays outside
- refers-to: crates/frg-body/src/pack.rs :: BodyModel::from_bytes; ../form3d-bodies
- kind: decision
- logged: v0.3.0 · 2026-12-20

Law 4 keeps data a crate needs inside the crate, but the bodies are 23 MB and optional, so they ship as their own pack (`formai-binaries/form3d-bodies`, tag `form3d-bodies-<version>`) and `frg-body` takes the bytes of a file. That keeps the crate free of I/O (law 4 still holds) and the form3d archive small; an app downloads the bodies only when the user wants one. `from_bytes` checks every count, index and section bound and refuses an F3BODY format it does not know, so a bad file is an error, not a panic.

### the evaluation order
- refers-to: crates/frg-body/src/eval.rs :: BodyModel::evaluate
- kind: rationale
- logged: v0.3.0 · 2026-12-20

Spec 1.2's order: shape blend, parameter transform, FK, correctives before skinning, linear skinning, normals, height pin, grounding with a two-sole roll. The pose features are each joint's rotation relative to its rest rotation (for MHR that is exactly the Euler part after the prerotation), so a preset or a hand rotation drives the correctives the same way model parameters do. The height pin is measured on the rest body without correctives (with MHR's shape proportion channels applied), so it does not change with the pose; it scales the whole posed result uniformly about the origin, which equals skinning a scaled rig. Native units stay in the pack (MHR centimetres, MPFB decimetres) and become metres at the end.

### skeleton from shape
- refers-to: crates/frg-body/src/shape.rs :: BodyModel::rest
- kind: decision
- logged: v0.3.0 · 2026-12-20

MHR's own skeleton ignores the identity shape, so a strongly shaped body bends about pivots that no longer sit inside its limbs. Each joint therefore moves by its regressor (the converter's: nearest-vertex weights for MHR, the joint cube mean for MPFB). Rest rotations stay the published ones; only positions move. At the default shape the skeleton is exactly the published one, so default bodies match MHR's own evaluation.

### skinning only through frg-drive
- refers-to: crates/frg-body/src/eval.rs :: document, evaluate
- kind: rationale
- logged: v0.3.0 · 2026-12-20

Law 9 (FormRig's law 13) binds: the crate builds a frg-core document (one mesh with up to two four-wide skin sets, a node per joint, inverse binds from the shaped rest frames) and calls `frg_drive::lbs`. It adds no skinning, dual quaternion or delta mush code and changes none in frg-drive. MHR has no dual quaternion skinning, and linear blend is what both sources were weighted for.

### the presets and their constants
- refers-to: crates/frg-body/src/pose.rs :: spec, apply_preset, widths
- kind: decision
- logged: v0.3.0 · 2026-12-20

The seven spec presets are written as limb directions in the body frame (abduction from hanging, forward flexion, elbow or knee bend about the limb's own front), not as joint angles, so the same preset reads the same on MHR (an A pose rest with prerotated joints) and MPFB (world-aligned joints). A limb swings by the shortest arc from its current direction, top-down, and the feet are set back to their rest orientation so the soles stay flat. Our constants (degrees), tuned by eye on our own renders of both bases: A 45, T 90, relaxed 8 with 14 elbow, contrapposto with the free left leg forward 8 and bent 14, pelvis roll 5 and spine counter-bend 8, stride legs 24 and -16, squat thighs 85 with 120 knee bend and 28 spine flex, reach right arm 160. Width-driven abduction: arms gain 90 degrees per unit of (torso half-width over shoulder spacing) above the default body's ratio, up to 20; legs gain 40 per unit of (thigh radius over hip spacing), up to 10. The 30-control semantic slider table the spec mentions is the owner team's to author; the crate takes coefficients, controls and parameters by name.

### the height pin and grounding
- refers-to: crates/frg-body/src/eval.rs :: extent, scale_for, evaluate
- kind: rationale
- logged: v0.3.0 · 2026-12-20

Height is exact by construction: scale = target over (highest crown vertex minus lowest vertex) of the rest body. Planting for contrapposto and reach rolls the whole posed body about the pelvis (the root's roll, applied after skinning, which is the same rigid motion) until the lowest vertex of each foot is level: four secant steps on the two lowest points, capped at 15 degrees. Then the lowest vertex goes to y = 0. Foot vertices are those whose strongest influence is a foot joint the pack names.

### MHR bone proportions and the rigged document
- refers-to: crates/frg-body/src/eval.rs :: standing, rigged
- kind: rationale
- logged: v0.3.0 · 2026-12-20

MHR's scale channels change the posed skeleton, not the bind, so in `evaluate` they act like a pose on the zero-parameter bind and the rest body is the skinned result. `rigged` gives apps a document whose bind is that proportioned rest (so FormRig, FormSculpt and form3d-view can pose it with plain frg-drive). Skinning a re-bound mixed-weight vertex is not exactly the same as skinning the original bind, so `rigged` plus `Evaluated::locals` matches `evaluate` closely but not bit for bit when proportion channels are set; with none set it matches apart from the correctives, which `rigged` leaves out.

### what is not there yet
- refers-to: crates/frg-body
- kind: todo
- logged: v0.3.0 · 2026-12-20

The anatomical bells and medial-axis sculpt, the four-influence weight reduction for single-skin-set renderers, the tape measures and the staged solver (`frg-measure`), the semantic slider table, MPFB's height, proportion, breast and face targets, expressions wired to a face rig, and the pose parameter limits. LOD 0 is readable when the data pack ships it.

## crates/frg-measure

### why a new crate, and what it builds on
- refers-to: crates/frg-measure/Cargo.toml; Cargo.toml :: workspace.dependencies.frg-measure
- kind: decision
- logged: v0.4.0 · 2026-12-20

The FormRig addendum (option B, unit 2) names the tape solver `frg-measure`. It is form3d's own and starts at 0.4.0. Its dependencies are the workspace's (frg-body, glam, serde, serde_json): no new crate, no licence row. Behaviour is from the clean-room spec section 1.3 (tapes, the pinning solve) built on our own bases, MHR and MPFB2, never on Creator or MetaHuman data, and the FormFabric and FormSculpt plans; the definitions, the constants and the code are ours.

### tapes by anatomy, resolved into fixed samples
- refers-to: crates/frg-measure/data/tapes.json; src/tape.rs :: resolve_from, Ctx::anchor, Ctx::section, Ctx::triangles
- kind: decision
- logged: v0.4.0 · 2026-12-20

Tapes are defined by joint roles, fractions and body-frame directions instead of vertex indices, so one table serves both bases (the base overrides map is empty today) and an app can add its own. They are resolved once on a shape (the solve's prior) into fixed samples: anchors become vertices, girths become edge crossings found by walking the plane section across shared edges, the loop kept being the closed one round the bone or body axis (winding number in the plane), smallest if several. Fixed samples make every tape a smooth function of the coefficients with an exact Jacobian, as the spec's barycentric samples do; the price is that a section does not re-slice as the shape changes, which for girths on bodies of one base moves the tape by a few millimetres at most. Girths are measured round the convex hull of the section in its own plane (how a tape lies across the navel or under the bust); the hull is recomputed from the current points each time, so the Jacobian is exact for the hull's active vertices. Searching the plane position for the fullest or narrowest section on the resolving body replaces authored heights. `only` and `skip` (strongest-influence subtrees) keep a thigh section from joining the other leg at the crotch and a chest section from running into the arm at the armpit; such a section comes out open and is passed over. Our constants, tuned on the default bodies of both bases: anchor radii 5.5 % (acromion), 3.5 % (elbow), 3 % (wrist) and 14 % (crotch, within 0.8 % of the midline) of the stature; girth ranges as `tapes.json` gives them, 24 plane positions each. Shoulder width is biacromial (straight); arm length runs acromion, elbow, wrist.

### the solve
- refers-to: crates/frg-measure/src/solve.rs :: Measurer::solve, variables, region_of, read, column
- kind: decision
- logged: v0.4.0 · 2026-12-20

The inversion-lemma update of the plans with per-variable prior weights D = 1/sigma^2 and pins with standard deviation `noise_cm` (0.1 cm by default, so a reachable target is met within a millimetre or two; the spec's 1 cm noise left the fit soft). Values are in centimetres at the pinned height: m = 100 s L with s = H / E, E the stature, so dm = 100 (s dL - L s dE / E) and the height pin stays exact while every other tape scales with it. Exact Jacobians: sample points are weighted sums of rest vertices, rest vertices are linear in the MHR identity components and the MPFB controls and target components, and MPFB's macros go through `coefficient_gradient`. An MPFB control at exactly zero switches target, so its column there is the mean of the two sides; the next step is on one side. The staged unlock (spec 1.3, plan 6.3): stages frame, torso, limbs, extremities, `iterations` (2) steps each, `polish` (2) with everything. A variable's stage is its region's: MPFB macros are the frame, its controls go by their group (torso and head groups to the torso, arms and legs to the limbs), its head scale targets to the extremities; an MHR identity component goes to the region (by strongest skin influence, under the deepest joint role) holding at least 55 % of its delta energy, else to the frame. A full Gauss-Newton step can overshoot where the model is not linear (MPFB's corner breakpoints, a range clamp), so a step that does not lower the staged objective is retried with Levenberg damping towards the current shape at 0.5, 3, 20, 150 and 1000 times the prior weight, which folds into the same update as a moved prior. Ranges: MPFB's own; MHR identity plus or minus 3 (unit-variance components). The spec's separate clamp of the groin and pelvis components to two standard deviations is covered by those ranges for now.

### what is not there yet
- refers-to: crates/frg-measure
- kind: todo
- logged: v0.4.0 · 2026-12-20

MHR's lengths: its identity does not change stature or limb lengths (the bone proportion channels do), so MHR inseam and arm length fit only as far as identity reaches; solving the `scale_*` channels needs the derivative of skinning through the parameter transform and FK, which belongs in frg-body. With proportion channels set in the prior, the Jacobian is the rest-space one (a close approximation). The semantic tape kind, the fat adjustment, CSV export and the overlay colours are the apps'. No wrist variable exists on MPFB, so a wrist pin is met only through the macros.

## crates/frg-facesolve

### why a new crate
- refers-to: crates/frg-facesolve/Cargo.toml; Cargo.toml :: workspace.dependencies.frg-facesolve
- kind: decision
- logged: v0.4.0 · 2026-12-20

The FormRig addendum (unit 4) names it `frg-facesolve`: the marker solve over a basis, the Wendland precision layer and fairing. form3d's own, starting at 0.4.0, on the workspace's frg-body, glam and serde only. Behaviour from the clean-room spec 4.3 and 4.4 and the FormSculpt plan 2.5; no Creator or MetaHuman face data, landmarks, masks or regions are used, and the code and constants are ours.

### the face basis: each base's own targets, not ICT-FaceKit's identity modes
- refers-to: crates/frg-facesolve/src/head.rs :: basis; ../form3d-bodies/convert.py :: MPFB_FACE; NOTICE.md
- kind: decision
- logged: v0.4.0 · 2026-12-20

The brief offered two bases: the ICT-FaceKit Light identity modes (MIT) mapped onto each base's head, or a basis built from the bases' own CC0 and Apache targets. We chose the bases' own. MHR's 45 identity components (Apache-2.0, already in form3d-bodies) faded by the head mask serve MHR, and MPFB2's 264 CC0 face targets (added to form3d-bodies 0.2.0) serve MPFB2. Why: the ICT modes are not in `ict_face.bin` (FormRig left them out), so using them would add a new derived data file of about 100 modes over the ICT topology, and each mode would have to be carried onto each base through a fitted correspondence (frg-facefit's NRICP), a resampling step whose errors land in every column and must be redone when a base changes. The bases' own targets live on the base's own topology, cost no new correspondence, carry a licence already in our notices (MHR Apache-2.0, MPFB2 CC0), and MPFB2's are local by design (a nose target moves the nose), which is what marker sculpting needs. MHR's identity is global (body, face and hands in one PCA), so a marker on MHR moves the face as a whole; measured on our default MHR head, a 9 mm nose-tip drag with the forehead, bridge, eyes and ears pinned reaches about 1 mm, against 9 mm on MPFB2. The precision layer covers local MHR edits. If MHR needs local face columns later, authored region masks over the identity components (the plan's route) or the MHR expression shapes as extra columns are the next steps, and the ICT route stays open. FormRig's ICT notice is unchanged because no new ICT data is used.

### markers by profile and probes
- refers-to: crates/frg-facesolve/src/head.rs :: Head::new, landmarks, Profile
- kind: decision
- logged: v0.4.0 · 2026-12-20

Markers are found on each base's default body instead of shipped as vertex lists, so a new base or LOD gets them without authoring. The skin is the connected part of the head-weighted vertices (mask at least 0.5) holding the top vertex, which leaves out eyeballs, teeth and tongue. The midline features come from the front profile of the head's section by x = 0 (the frontmost segment point per height bin of 2 % of the head height above the head joint), which is continuous whatever the vertex spacing; an earlier per-vertex profile failed on MPFB2, whose nose bridge has sparse rows. Features are turning points of that profile in windows in head heights, our constants: nose tip the frontmost midline point; bridge the deepest point 5 to 60 % above it; forehead the fullest 3 to 35 % above the bridge; nose base the deepest 2 to 15 % below the tip; upper lip the fullest just below; lower lip the next fullest 3 to 13 % lower; mouth line the midline vertex between the lips; chin fold and chin by the same rule. Lateral markers are frontmost (or outermost) skin vertices in boxes at fractions of the head half-width at eye level (eyes and brows 0.42, cheeks 0.58, mouth corners 0.3; nostrils, jaw angles and ears outermost in their bands), found on the left and mirrored to the nearest skin vertex on the right. Checked by eye on renders of both default heads.

### the marker solve
- refers-to: crates/frg-facesolve/src/marker.rs :: MarkerSolve, stage, drag_delta
- kind: decision
- logged: v0.4.0 · 2026-12-20

Spec 4.3's ridge solve, with three choices of ours. Pinned markers are hard constraints, solved by the Schur complement of A_p x = 0 against the Cholesky factor of the normal matrix (with a 1e-9 relative floor so more pins than columns degrades to least squares instead of failing); a 20,000 weight would leave a residual drift, the constraint leaves about 1e-7 mm. The regulariser is the size of the whole head displacement, x^T G x with G the basis Gram matrix, plus a 2 % ridge, scaled by lambda (default 0.03) times the dragged rows' trace over G's: with a plain ridge on the coefficients, MPFB2's whole-head targets (scale, shape) were as cheap as a nose target and every drag reshaped the head; with the displacement norm, a wide column costs what it moves. The stabilising pass is the spec's: dragged markers target their remaining misfit and untouched markers the negative of their predicted motion, solved with a second factor, and the two changes add. Both factors are made once per marker set. Clamp: the basis limit (3 for MHR's unit-variance components, 1 for MPFB2's targets) unless a coefficient already was beyond it. `drag_delta` keeps the spec's mapping (unproject at the marker's depth, speed 0.01 to 1, into the head frame, depth only on the modifier); the per-region rotation correction of the spec has no counterpart here, as the basis has no regions.

### the precision layer and fairing
- refers-to: crates/frg-facesolve/src/precision.rs :: Precision, wendland; src/fair.rs :: fair
- kind: decision
- logged: v0.4.0 · 2026-12-20

Spec 4.4's interpolation: Wendland C2 kernels with each handle's own radius, the kernel matrix factored once per layout by LU with row pivoting (it is not symmetric when radii differ), three right-hand sides per drag. Constants are ours: radius 22 mm by default within 4 to 90 mm, offsets within 20 mm per axis, the displacement capped at 25 mm per vertex, scaled by strength and multiplied by the head mask (the spec divides by max(0.9, mask), which lifts edits in the neck; we fade them instead). Fairing smooths a displacement layer, not positions, over welded edges with a hinge weight ((1 + cos of the dihedral) / 2, squared) so creases smooth along themselves; the spec's delta-mush interpolation after the last pass is left out on purpose, so nothing here comes near law 9's delta mush rules. Fairing a precision layer pulls its handles back a little (2 passes at 0.3 left about 0.7 mm on MHR and 1.5 mm on MPFB2 of 3.5 mm offsets in the example); an app fairs before the handles' final solve or with the handles' vertices masked out.

### what is not there yet
- refers-to: crates/frg-facesolve
- kind: todo
- logged: v0.4.0 · 2026-12-20

Symmetric editing (mirror the drag to the paired marker), lid closure in the precision layer, saving the marker set and its factor with a project, and region masks over MHR's identity for local MHR sculpting. The expressions of MHR as a second face source and the eye motion generator are later units of the addendum.

## crates/form3d-view

### the example's measured body and sculpted face
- refers-to: crates/form3d-view/examples/studio.rs :: measure_and_face, sculpt, table, head_mesh, FACE_BASE; crates/form3d-view/Cargo.toml :: dev-dependencies
- kind: decision
- logged: v0.4.0 · 2026-12-20

The brief for 0.4.0: one body solved to two target tape sets side by side, and a marker-sculpted face. Given the form3d-bodies folder, the example still renders the 0.3.0 scene to its first PNG and now writes a second, `<out>-measure-face.png`, so the earlier image stays comparable. The MPFB2 body is fitted from the default shape to two full tape sets (a short slight body and a tall broad one), rendered at rest with its tapes drawn as strands, and each fit prints target, achieved and residual per tape and the largest residual after each stage. Both bases' faces are sculpted (nose tip forward and down, chin forward by a depth-only drag, cheeks out, seven markers pinned; then three precision handles on the upper lip and brows, faired twice) and print their marker tables; the image shows MPFB2's head before and after (`FACE_BASE`), since its local targets show a sculpt, beside the bodies at three times size, with the markers as short normal ticks. The camera is orthographic so the two heads compare at the same size. `frg-measure` and `frg-facesolve` are dev-dependencies only; the viewport library's dependencies are unchanged. The tape sets and the sculpt are example constants.

### the example's bodies
- refers-to: crates/form3d-view/examples/studio.rs :: bodies; crates/form3d-view/Cargo.toml :: dev-dependencies
- kind: decision
- logged: v0.3.0 · 2026-12-20

The brief for 0.3.0: the example builds one MPFB2 and one MHR body at two shapes each, in one pose, and renders them. The example is not library code, so it may read files: it takes the unpacked form3d-bodies folder as a second argument or `FORM3D_BODIES`, and without it renders the 0.2.0 scene unchanged. The bodies stand in contrapposto (an asymmetric preset, so planting runs) behind the props, at 1.64, 1.86, 1.70 and 1.80 m, as plain meshes from `render_mesh` (the correctives make the posed shape a rest-space change, so `add_skinned` with `rigged` would leave them out). `frg-body` is a dev-dependency, so the viewport library gains no dependency. The colours are example constants; an app takes its own from its tokens.

### which presentation path and why
- refers-to: crates/form3d-view/src/surface.rs, src/render.rs :: render_surface, render_rgba, render_view
- kind: decision
- logged: v0.2.0 · 2026-12-20

Read on 20 December 2026: FormShot never puts wgpu frames into its Tauri window. Its tracer renders in the engine process, the frontend fetches each frame as an image from `/api/render/frame` and draws it on a 2D canvas; its interactive preview is a WebGL2 rasteriser in TypeScript and its browser build runs the tracer through WebGPU (`fsh-wasm`); its shell links no wgpu. FormCharacter's shell is one opaque `WebviewWindow` on the backend's URL with a Python sidecar and no native view. Decision 4 rules out WebGPU in the web view (WebKitGTK has none) and the family rules out WebGL and three.js. So form3d-view supports both remaining paths behind one `Viewport`: a native child surface under a transparent web view (`WindowSurface`, from a raw-window-handle or raw handles the shell owns; macOS child `NSView`/`CAMetalLayer` under `WKWebView`, Windows child `HWND` under WebView2) and frames handed to the web view (`render_rgba`, premultiplied sRGB RGBA8 rows), which is the Linux path because GTK 3 gives no Wayland subsurface for a foreign surface and WebKitGTK transparency over native children differs by compositor; it is also the fallback everywhere and the path for thumbnails. The window embedding itself (creating the child view, transparency, input forwarding) is the shell's work in each app; this crate only needs the handles or a size. Not yet proved on a real macOS or Windows window from this machine; only the offscreen path ran here.

### wgpu 30 and its features
- refers-to: crates/form3d-view/src/device.rs :: Gpu::request
- kind: decision
- logged: v0.2.0 · 2026-12-20

The device asks for no features and `downlevel_webgl2_defaults` limits raised to the adapter's resolution, so it opens on GL 3.3 or ES 3.0 class hardware and on llvmpipe; nothing in the shaders needs storage buffers, compute or primitive index. When the first adapter request fails it retries with `force_fallback_adapter`. `block_on` is a busy poll with a no-op waker: wgpu's native futures complete on the device's own polling, so no executor crate (pollster) is added. On `wasm32` the crate compiles with no backend (no `webgpu`/`webgl` feature), which keeps law 4's wasm build without adding a web path; `Gpu::open` is native only.

### skinning only through frg-drive
- refers-to: crates/form3d-view/src/scene.rs :: Scene::pose, SkinMethod
- kind: rationale
- logged: v0.2.0 · 2026-12-20

Law 9 (FormRig's law 13) binds: `pose` calls `frg_drive::preview::evaluate` (positions and normals for lbs, dqs, blended and delta mush) and, when no morph weights are given, `frg_drive::apply` for the document's drivers. form3d-view has no skinning maths of its own and no GPU skinning. Todo: `evaluate` rebuilds the delta mush operator on every call because frg-drive keeps its builder private; a cached path belongs in frg-drive (made here, through a pack pull request), not in this crate.

### the shading
- refers-to: crates/form3d-view/src/shaders/*.wgsl, src/style.rs
- kind: rationale
- logged: v0.2.0 · 2026-12-20

Published methods only: GGX distribution, height-correlated Smith visibility, Schlick Fresnel, Lambert diffuse, Karis's analytic environment BRDF ("Physically Based Shading on Mobile", 2014) over a sky, horizon and ground gradient as the environment term (rougher surfaces blend toward the irradiance), and Narkowicz's ACES fit for tone mapping. Three directional lights (key, fill, rim) in view space by default so the subject is lit from wherever the camera turns. Every colour is a `Style` field taken from the app's tokens as sRGB; the defaults are a dark studio. Output is written to an sRGB target; on a surface with no sRGB format the shaders encode by hand (`frame.viewport.w`). Selection and hover show as an inverted-hull outline (back faces pushed out along the normal by a pixel width in clip space) plus a rim tint; the grid is one quad on y = 0 with antialiased lines from `fwidth`, major lines every `grid_major_every`, the X and Z axes in their token colours, fading with distance and at grazing angles. No shadows yet.

### picking
- refers-to: crates/form3d-view/src/render.rs :: pick, pick_matrix; src/pick.rs :: triangle
- kind: decision
- logged: v0.2.0 · 2026-12-20

A pick renders one pixel: the camera's projection is narrowed by a pick matrix onto that pixel and the meshes are drawn into a 1x1 `Rg32Uint` target holding the object id and the distance along the ray (bit-cast float), so no full-size id buffer and no float render target (not renderable everywhere on GLES) are needed. The triangle is then found on the CPU among that object's triangles only: the ray hit closest to the measured distance, else the triangle whose centre is nearest the depth point (a silhouette pixel). Strands are not pickable.

### uniforms and uploads
- refers-to: crates/form3d-view/src/render.rs :: objects, sync, upload_mesh; src/bytes.rs
- kind: rationale
- logged: v0.2.0 · 2026-12-20

One frame uniform (336 bytes) and one object uniform per visible object in a dynamic-offset buffer (stride rounded to the adapter's alignment, grown by powers of two). Bytes are written by a small writer rather than bytemuck, so the crate's own dependency list stays wgpu, glam and the frg crates. A mesh is re-uploaded only when its scene revision changes, into the same buffers when the vertex and index counts match, which keeps posing free of reallocation. Strands are flattened to line segments with root-to-tip colour on the CPU when they change.

### what is not there yet
- refers-to: crates/form3d-view
- kind: todo
- logged: v0.2.0 · 2026-12-20

Textures (the material is scalar), shadows and contact shadow, an orientation gizmo (the TypeScript UI can draw one), wireframe and X-ray modes, picking of strands and of single vertices, GPU skinning, and a turntable clock (the app calls `Camera::advance` from its frame loop). The example writes its PNG with stored deflate blocks so that no image crate is added.

## Cargo.toml

### wgpu in the table
- refers-to: Cargo.toml :: workspace.dependencies.wgpu, workspace.dependencies.form3d-view
- kind: decision
- logged: v0.2.0 · 2026-12-20

`wgpu = "=30.0.1"`, the exact version FormShot's `fsh-render-gpu` pins, so an app that links both builds one wgpu. `default-features = false` with `std`, `wgsl`, `vulkan`, `metal`, `dx12` and `gles`: the native backends only. `webgpu` and `webgl` are off on purpose (decision 4 of the clean-room pack: no WebGPU in the web view, and the family never draws through WebGL). `parking_lot` is off; wgpu then uses std's locks, one crate fewer. `form3d-view` is in the table by path like every other crate.

### the pack's version in workspace metadata
- refers-to: Cargo.toml :: workspace.metadata.form3d
- kind: decision
- logged: v0.1.0 · 2026-12-20

`version` is the pack's version and the one version site besides `CHANGELOG.md` and the record; `origin` names the FormRig commit the crates came from and goes into the record. The dependency table holds exactly the eleven crates by path and glam, serde and serde_json with FormRig's features (serde `derive`, serde_json `float_roundtrip`). The profiles are FormRig's, so a build here matches FormRig's; an app that uses the crates as path dependencies builds with its own profiles. `members = ["crates/*"]` keeps every crate a member; `pack.py` checks it.

## Cargo.lock

### wgpu's packages added, FormRig's pins kept
- refers-to: Cargo.lock
- kind: decision
- logged: v0.2.0 · 2026-12-20

`cargo check -p form3d-view` (without `--locked`) added 114 locked packages for every platform wgpu supports: 111 new crates, a second version of hashbrown and of jni-sys, and syn 2.0.119 (thiserror's and wasm-bindgen's derives) beside FormRig's syn 3.0.9; the twelve FormRig pins did not move, checked by comparing each name and version with the 0.1.0 lock. wgpu resolves to 30.0.1 and its own crates (wgpu-core, wgpu-hal, wgpu-types, naga) to 30.0.2, which is what FormShot's lock holds as well. Every package is MIT, Apache-2.0, Zlib, ISC or BSD-2-Clause, or a choice among them; the licence of each was read from its published `Cargo.toml`.

### versions pinned to FormRig's
- refers-to: Cargo.lock
- kind: decision
- logged: v0.1.0 · 2026-12-20

`cargo generate-lockfile` picked itoa 1.0.19, memchr 2.8.4 and syn 3.0.10; `cargo update --precise` took them back to FormRig's 1.0.18, 2.8.3 and 3.0.9, so all twelve crates.io packages are the versions FormRig's `native/Cargo.lock` has at ed87c64 and the notices name exactly what FormRig ships. An app's own lock decides what it builds with.

## pack.py

### frg-pose's MHR limits in the record's data
- refers-to: pack.py :: DATA
- kind: decision
- logged: v0.7.0 · 2026-12-20

`DATA` gains `crates/frg-pose/data/mhr.json`, the second piece of third-party material compiled into a crate (Momentum Human Rig joint limits and twist shares, Apache-2.0). The pose lane left `pack.py` unchanged because its refusal only asks for rows for `assets/*.bin`, so the file would have packed with no row; but an app's notices script reads bundled data from the record's `data` (README, How an app uses it, item 6), so without a row an app linking `frg-pose` would not learn it must carry the MHR notice. The row names the licence, the source and where the notice is, like `ict_face.bin`'s. Added by the integrator in its own commit before the 0.7.0 record.

### widened for wgpu
- refers-to: pack.py :: REGISTRY, LOCKED, locked
- kind: decision
- logged: v0.2.0 · 2026-12-20

Three narrow changes and nothing else. `REGISTRY` gains `wgpu`, the one new registry dependency the workspace table names. `LOCKED` gains a row for each of the 111 new packages with the licence its `Cargo.toml` declares (`/` written as `OR`), so the refusal of an unknown package still holds for everything else. `locked` keys a second version of a package as `"<name> <version>"` in the record's `dependencies`, because hashbrown, jni-sys and syn are locked twice and a plain name key dropped the first silently. Nothing else needed widening: the WGSL files sit inside the crate (`src/shaders/`) and are read with `include_str!`, which the existing check already accepts as long as the target is inside the archive; the example sits under `examples/` inside the crate and is packed with it; wgpu's registry crates carry build scripts, but the build-script refusal applies to the tree's own crates only, as it always did for serde.

### what it refuses
- refers-to: pack.py :: problems, locked
- kind: rationale
- logged: v0.1.0 · 2026-12-20

formvector's pack refuses an import that leaves the folder. The Rust equivalents are a path dependency, a `#[path]` module and an `include_bytes!` or `include_str!` whose target is not in the archive, and pack.py refuses each. It also refuses a build script and C, C++ or assembly source (the owner's rule that the pack carries no C code), a crate whose dependencies do not come from the workspace table, a registry dependency other than glam, serde and serde_json, a locked package with no licence row in `LOCKED`, and a `.bin` under an `assets/` folder with no row in `DATA`, so a new dependency or new bundled data cannot ship without its notice. tomllib needs Python 3.11; CI uses 3.12.

### a reproducible archive from a commit
- refers-to: pack.py :: build, tree
- kind: rationale
- logged: v0.1.0 · 2026-12-20

The same as formvector's: files from git at a ref, entries sorted, times, owners and groups 0, files 0644 and folders 0755, an uncompressed PAX tar. Packed: the workspace files, `README.md`, `CLAUDE.md` (so the patent guardrails travel with the code into each app's vendor folder), the notices and `crates/`. Not packed: `pack.py`, `records/`, `CHANGELOG.md` and every `HASHOUT_LOG.md`.

## NOTICE.md, THIRD-PARTY-NOTICES.txt

### the solvers bring no third-party material
- refers-to: NOTICE.md :: Where the code comes from; THIRD-PARTY-NOTICES.txt; ../form3d-bodies/NOTICE.md
- kind: decision
- logged: v0.4.0 · 2026-12-20

frg-measure and frg-facesolve are the owner's code with no new crates.io dependency, so `pack.py`'s licence table and the dependency lists are unchanged. Their only data inside the archive is our own tape table. The face basis is body data: MHR's identity (Apache-2.0, already noted) and MPFB2's face targets, whose CC0 credit and change list were added to the form3d-bodies NOTICE in 0.2.0, where the data travels. NOTICE.md records the face basis choice and why (the ICT identity route, its cost and why not), as the brief asked; FormRig's ICT-FaceKit notice is unchanged because no ICT data was added.

### the body data's notices live with the data
- refers-to: NOTICE.md; THIRD-PARTY-NOTICES.txt; ../form3d-bodies/NOTICE.md
- kind: decision
- logged: v0.3.0 · 2026-12-20

`frg-body` is the owner's code and holds no third-party data, so form3d's notices gain only a pointer: the MHR Apache-2.0 notice with its change list and the MPFB2 CC0 credit travel inside the form3d-bodies archive, where the data is, and an app that offers bodies carries those rows. `pack.py` needed no change for 0.3.0: frg-body's dependencies all come from the workspace table, `form3d-view`'s new dev-dependency does too, and there is no bundled data to record. CLAUDE.md law 4 now says that time and threads go through `frg_core::host` and that the body data is the one kind of crate data that lives outside the crate.

### the viewport's crates
- refers-to: NOTICE.md, THIRD-PARTY-NOTICES.txt :: crates from crates.io for form3d-view
- kind: decision
- logged: v0.2.0 · 2026-12-20

NOTICE.md gains one row for the wgpu family and its platform bindings, naming the licence groups; THIRD-PARTY-NOTICES.txt gains the full table (crate, version, declared licence, the licence form3d uses it under, source) and the texts of the three crates not usable under MIT or Apache-2.0 (foldhash and slotmap, Zlib; libloading, ISC), copied from their published LICENSE files. The five Apache-2.0-only crates publish no NOTICE file, so LICENSE covers them. Unlike the twelve FormRig dependencies, the 105 MIT crates' own copyright lines are not reproduced here: none of them is inside the archive, and each app's notices generator already copies the licence file of every crate in its Cargo.lock. Todo: if the owner wants form3d's file to be complete on its own, generate the per-crate MIT texts from the registry sources in a later version.

### what travels
- refers-to: NOTICE.md, THIRD-PARTY-NOTICES.txt
- kind: rationale
- logged: v0.1.0 · 2026-12-20

The only third-party material inside the archive is `ict_face.bin`, which `frg-facefit` compiles in, so its MIT notice and FormRig's change list (from FormRig's `NOTICE`, `LICENSES.md` and the crate's `CREDITS.md`) are carried whole, and the addendum's rule that every app linking `frg-facefit` carries them is stated in both files. The crates.io crates are not inside; they are listed with their licences and the MIT texts they publish (eleven share one text byte for byte, memchr has its own), the same way formvector lists paper.js. FormRig's other entries (the desktop shell, Python, fonts, motion clips, add-ons, `licenses/crates`) concern code these crates do not contain.

## .github/workflows/form3d.yml

### the toolchain from rust-toolchain.toml, no secrets
- refers-to: .github/workflows/form3d.yml
- kind: rationale
- logged: v0.1.0 · 2026-12-20

formvector's workflow with its pinned actions, and cargo in place of npm and tsc. The runner's rustup installs the channel `form3d/rust-toolchain.toml` names with `rustup toolchain install` (rustup 1.28 reads the override file when no name is given), so no toolchain action is added. The release job needs only `contents: write` and the run's own token; it does not build, since the archive is source and `pack.py --check` binds it to the record.

### only form3d-<version> tags start it
- refers-to: .github/workflows/form3d.yml
- kind: fix
- logged: v0.4.0 · 2026-12-20

The trigger was `form3d-*`, which also matches the body data pack's tags (`form3d-bodies-<version>`), so pushing `form3d-bodies-0.1.0` and `form3d-bodies-0.2.0` started this workflow too; its release job then refused them at the version step ("does not match form3d/Cargo.toml"), as it should, but left a failed run on the tagged commit beside form3d-bodies' own successful one. A pack version always starts with a digit and the bodies tags never do, so `form3d-[0-9]*` keeps every pack tag and drops the bodies tags. The pull-request trigger and the release job's own tag check are unchanged.
