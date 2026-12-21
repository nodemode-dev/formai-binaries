# form3d

The shared 3D Rust engine of the Form family: FormRig's document model, skinning, auto weights, weight editing, controls and IK, face rig, face template fitting and morph tools, as one Cargo workspace that the 3D apps build against, so a rig, a skin or a face made in one app means the same in every other. It began as FormRig's own code, moved here unchanged so every Form app with characters uses the same crates and the same behaviour, and it is now where those crates live: FormRig builds from the pack like the other apps. Since 0.2.0 it also carries `form3d-view`, the family's real-time 3D viewport. Like formvector it is source, not a program; it is published the same way, as a release archive each app downloads and checks against a SHA-256 record it carries.

Git holds the source. The release archive lives on the [releases](https://github.com/nodemode-dev/formai-binaries/releases) page under the tag `form3d-<version>`.

| Tag | Assets |
| --- | --- |
| `form3d-<version>` | `form3d-<version>.tar`, `form3d-<version>.json` (the record), `SHA256SUMS` |

A published tag is never replaced; a change goes out as a new version.

## Crates

| Crate | What it is |
| --- | --- |
| `frg-core` | the document every other crate reads: nodes, meshes, skeletons and joints with inverse binds, skin sets, morphs, `ENGINE_VERSION` |
| `frg-drive` | skin evaluation (linear blend, dual quaternion, the painted blend of the two, direct delta mush), pose correctives and drivers |
| `frg-skin` | auto weights (voxel, heat, closest, hierarchy, per-part modes, cloth transfer) |
| `frg-weights` | weight editing: stroke, flood, smooth, mirror, transfer, limits, locks and layers; since form3d 0.7.0 also shape-dependent weights fitted from example bodies, the exact four-influence reduction over sample poses, and garment weight transfer from nearby body triangles merged across UV seams |
| `frg-control` | controls and IK: two-bone with stretch and pole, three-bone legs, splines, fingers, feet, aim and gaze |
| `frg-face` | face landmarks, face joints, eye and lid joints; since form3d 0.8.0 also the seeded eye motion generator (saccades, fixations and look-aways, micro-saccades, drift, blinks, lid lag, pupil oscillation, target follow) with 12 channels per eye |
| `frg-facefit` | fitting the bundled face template onto a head and transferring its 53 ARKit expression shapes, visemes and look shapes |
| `frg-morph` | morph tools: editing, regions, symmetry, links, the morph graph, brushes on morphs and their storage |
| `frg-anim`, `frg-analyze`, `frg-rig` | what the crates above need: clips, BVH and ASF/AMC read from text, sampling and range of motion; mesh analysis, orientation and fixes; skeleton templates for humans and creatures, building from markers and editing |
| `frg-body` | the parametric body: the Momentum Human Rig (LOD 1, and LOD 0 since form3d-bodies 0.3.0) and the MPFB2 (MakeHuman) base, read from the bytes of a form3d-bodies F3BODY file and evaluated from shape parameters (MHR identity, expression and proportion channels; MPFB gender, age, muscle, weight, height, proportions, cup size and firmness macros, regional controls, face targets and joint rotations) and a pose: shape blend, skeleton from shape, pose correctives, linear blend skinning through `frg-drive`, normals, the exact height pin, grounding and two-sole planting, a seam-split render mesh and a rigged frg-core document. Since 0.5.0 the 30 semantic sliders from the pack's `sliders.json` with the stance abduction hint and the narrow-shoulder limit, an 18-year floor on every body, region blending of donor bodies, and layered evaluation with moved joints. Its README has the pipeline |
| `frg-measure` | tape measures on a `frg-body` body and the fit to pinned measurements: fourteen default tapes (height, shoulder width, inseam, shoulder height, neck, chest, waist, hip, arm length, upper arm, thigh, calf, wrist, head) defined by anatomy in `data/tapes.json` and resolved onto MHR and MPFB2 as fixed surface samples, the staged regularised Gauss-Newton solve by the matrix inversion lemma with exact Jacobians and the height pinned exactly, and since 0.5.0 the fat adjustment with height, shoulder height and neck held. Its README has the method |
| `frg-facesolve` | face solving and the face rig on a `frg-body` head: 23 markers found on each base's head, a face basis from each base's own data (MHR identity on the head; MPFB2's CC0 face targets from form3d-bodies 0.2.0), marker sculpting with pinned markers held exactly and depth-only dragging, the Wendland precision layer (up to 256 handles), hinge-weighted fairing and, since 0.8.0, a crease-protected fairing operator precomputed from the rest mesh; the face rig: 72 named controls over MHR's expression basis with capture naming (ARKit-style, FACS) and 18 poses, jaw edits on the neutral face with expressions carried through them, the lower jaw's rigid motion for teeth, eye joints turned by the gaze, and morph targets for a rigged document. Its README has the method |
| `frg-mouth` | the mouth of a `frg-body` head: procedural teeth from our own crown templates with a continuous gingival cuff per arch, the exact occlusion contact between the arches (and on a hinge), a per-vertex crown shadow and tooth, gum and tongue tints, a tongue fitted between the lingual crown support lines, the two lip strips (height, pigment variation, roughness, wetness as RGBA8) with a lip contour fitted from a traced outline, and the placement that makes teeth and tongue ride the head and jaw of MHR and MPFB2, following the face rig's jaw; since 0.15.0 MHR's closed mouth opens for drawing (`MouthOpening`: the band between the lips left out and a mouth bag) and `seat_inside` keeps the teeth inside the skin of every expression. Its README has the method |
| `frg-groom` | hair grooming on a `frg-body` head: guides bound to the scalp, followers, every grooming edit as a replayable record, hairstyle recipes that grow on MHR and MPFB2, mesh-to-groom from hair cards or a blockout, brows as strand ribbons, lashes as cards with coverage maps, and the `.fgroom` file. Its HASHOUT log has the methods |
| `frg-hairsim` | hair dynamics for `frg-groom` guides: implicit Euler mass-spring chains at 1/120 s with stretch and bending springs, a rest pull, the head's inertia, wind, contact with the head and body, balance pins and the shake test. Its HASHOUT log has the method and the patent record |
| `frg-look` | the look of a character as data and pure functions: the spectral skin pigment model (melanin, epidermis, blood and oxygenation to linear sRGB and ACEScg under E, and the gain on an authored albedo), regional skin modifiers, six-Gaussian diffusion profiles with the curvature lookup and per-channel mean free path, two-lobe skin specular, tileable skin detail and detail from a photo, makeup masks and layers on a face chart, the eye material schema with the iris palette, procedural iris atlas and sclera vessels, and look records with their OpenPBR mapping. Its README has the details |
| `frg-toon` | stylised characters: the toon head generator (sections in head heights, eye openings with eyeballs, a painted mouth) and outline extraction for any mesh (silhouettes, creases, boundaries, region borders, smooth silhouettes, the inverted hull). Its README has the details |
| `frg-tissue` | soft tissue: body tissue on nine regions (breasts, glutes, belly, thighs, upper arms) as two prism layers under the skin moved by implicit Euler on a rest-stable Neo-Hookean energy; facial tissue as a two-layer cage over the form3d-anatomy skull registered to each head, linear elasticity with a sliding layer over the vault and brow, tension-only muscle cables and a reduced brow model, giving rest-space offsets for `evaluate_with`; since 0.14.0 the facial cage follows the face rig's lower jaw; since 0.15.0 external loads on the body tissue (forces or pressures from an app, one way) and a checked registration. Its HASHOUT log has the methods and the patent record |
| `frg-photofit` | photo fitting: MediaPipe's face detector and face landmark model from the form3d-vision pack, run by its own pure-Rust TensorFlow Lite reader; camera, head pose, marker moves and a fit to `frg-facesolve` coefficients; the lip contour from a traced outline, and its fit to `frg-mouth`'s lip model |
| `frg-dna` | DNA files (MetaHuman's rig format) read and written for bring-your-own MetaHuman only, behind a warning the user accepts each time; no MetaHuman data inside |
| `frg-layers` | edit layers on a `frg-body` body, all in bind space so they survive posing and re-shaping: proportions (percent scales per segment and millimetre landmark shifts), contours sampled every 2 cm, arm section, shin relief, back surface, foot profile, breasts and glutes in material coordinates, stacked in a fixed order into offsets and joint moves for `evaluate_layered`; crease clearance by skin overlap at the inner thighs and armpits for a pose; every layer as versioned bytes. Its README has the layers |
| `frg-pose` | posing for the bodies: a skeleton from a `frg-body` model with roles, mirror pairs, hinges, sole points and seat depth; a pose as a named stance scaled and offset plus per-joint Euler deltas in degrees, a ground rule and an offset, stored as versioned bytes; form3d's own library of 24 stances set by direction so they read the same on MHR and MPFB2; mirroring; two-link IK with bend-plane transport and the view-plane reach clamp; hip, chest and head drags; the two-leg floor solve and the seat solve; joint limits (MHR's own, ours for MPFB2) and MHR's twist joints; the body sliders' abduction hint; `evaluate` poses a body through frg-body, and `evaluate_layered` with frg-layers' offsets and joint moves. Its HASHOUT log has the method |
| `frg-motion` | motion for the bodies: our clip format F3CLIP with sampling at any time, name maps (F3MAP) and a library index (F3MIDX); retargeting onto MHR and MPFB2 (or any frg-pose skeleton) by joint name through the maps, chains matched by length fraction, root travel scaled by pelvis height, foot contacts held by a position-based full-body IK and a stance pass that keeps planted ankles on the floor in the knee plane without stretching; aim goals without Euler singularities; loop crossfade; a seeded procedural idle. Its HASHOUT log has the method |
| `frg-attach` | accessories bound rigidly to a joint or to a surface point by a triangle's barycentric frame, with offsets that survive shape and pose, and a versioned record |
| `form3d-view` | the family's real-time 3D viewport on wgpu: device and window surface or offscreen frames, meshes and skinned meshes posed by `frg-drive`, a physically based studio look, grid and axes, selection and hover outlines, orbit, pan, zoom, frame, turntable and fly cameras, hair-guide strands, depth picking of object and triangle, RGBA readback; since 0.14.0 per-vertex colours, skin, eye and toon shading previews from frg-look and frg-toon with toon outlines, frg-groom's fibres as camera-facing strips under a budget, and a studio light preview (softboxes, key disks, flags). Its README says how frames reach a Tauri window on each platform |
| `form3d-export` | every export of a character as bytes: rigged GLB (posed or rest; full skin sets with the four-influence palette, sparse face morph targets, look-record materials, the mouth, garments), animation GLB with frg-motion clips, game GLB on a renamed reduced skeleton from our own humanoid table, OBJ, CSV of measurements and sliders, Alembic (Ogawa) hair curves from frg-groom and GLB hair cards; since 0.15.0 the groom attribute convention game-engine importers read (`alembic_groom`). Its README has the formats |

The `frg-*` crates keep FormRig's names and FormRig's crate version (0.17.1), so FormRig switches to form3d by changing only the paths in its workspace table, and `ENGINE_VERSION` stays what FormRig reports. FormRig's `frg-io` (which builds the ufbx C library), `frg-ai`, `frg-commands`, `frg-py` and its other app crates are not here: an app keeps its own file formats, commands and bindings. `form3d-view`, `frg-body`, `frg-measure`, `frg-facesolve`, `frg-layers`, `frg-pose`, `frg-attach`, `frg-mouth`, `frg-groom`, `frg-hairsim`, `frg-look`, `frg-toon`, `frg-tissue`, `frg-photofit`, `frg-dna`, `frg-motion` and `form3d-export` are form3d's own and carry the pack version they last changed in (0.15.0, 0.15.0, 0.15.0, 0.15.0, 0.15.0, 0.15.0, 0.7.0, 0.15.0, 0.10.0, 0.10.0, 0.11.0, 0.11.0, 0.15.0, 0.15.0, 0.15.0, 0.15.0 and 0.15.0). `frg-weights` keeps FormRig's crate version though form3d 0.7.0 added its shape-dependent weights, four-influence reduction and garment transfer, and `frg-face` keeps it though form3d 0.8.0 added its eye motion module.

`frg-body`'s data is not in this archive: the bodies (144 MB in form3d-bodies 0.3.0, LOD 0 included; LOD 1 and MPFB2 alone are 45 MB) are the separate form3d-bodies pack (`formai-binaries/form3d-bodies`, tag `form3d-bodies-<version>`), which an app downloads only when the user wants a body and passes to `BodyModel::from_bytes`, so the crate does no I/O and the archive stays small.

`frg-look`'s baked data (skin detail tiles, pore and fine-line sets, makeup masks, and the pigment, spectral, curvature and iris palette tables) is not in this archive either: it is the separate form3d-looks pack (`formai-binaries/form3d-looks`, tag `form3d-looks-<version>`), generated by `frg-look`'s `bake` example from the pack's `looks.json`. An app that links `frg-look` can bake any of it itself; the pack fixes a shared set.

`frg-tissue`'s facial tissue reads the separate form3d-anatomy pack (`formai-binaries/form3d-anatomy`, tag `form3d-anatomy-<version>`): an app downloads it when the user turns facial tissue on and passes the bytes of `anatomy/skull.f3anat` to `frg_tissue::SkullAtlas::from_bytes`. Its skull is BodyParts3D's (CC BY 4.0), so every app that loads it shows "BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International" in its About panel. `frg-photofit` reads the separate form3d-vision pack (tag `form3d-vision-<version>`), MediaPipe's face models (Apache-2.0), downloaded when the user starts photo fitting and passed to `Detector::from_bytes` and `Landmarker::from_bytes`. `frg-dna` reads only files the user chooses, after the app shows `frg_dna::WARNING` in a pop-out the user accepts, every time.

The motion library is not in this archive either: the Rocketbox clips (82 MB) are the separate form3d-motion pack (`formai-binaries/form3d-motion`, tag `form3d-motion-<version>`), which an app downloads only when the user wants motion and passes to `frg_motion`'s readers.

The crates hold no C code and no build script, and every crate builds for `wasm32-unknown-unknown`; since 0.3.0 they also run there, as time and worker threads go through `frg_core::host` (on `wasm32-unknown-unknown` the clock reads 0.0 seconds and auto weights run on the calling thread). Only `form3d-view` does I/O, to the GPU through wgpu (Vulkan, Metal, Direct3D 12 and GL; no WebGL or WebGPU backend is enabled, so on `wasm32` it builds with no backend).

## Layout

The paths below are relative to `form3d/`.

| Path | What it is |
| --- | --- |
| `Cargo.toml` | the workspace: members `crates/*`, the package fields the crates inherit, the dependency table (the crates by path, and glam, serde, serde_json and wgpu), FormRig's profiles, and `[workspace.metadata.form3d] version`, the pack's version |
| `Cargo.lock` | the crates.io versions, the same as FormRig's `native/Cargo.lock` at the extraction |
| `rust-toolchain.toml` | Rust 1.99.1, FormRig's |
| `crates/<name>/` | each crate's `Cargo.toml`, `src/` and, for `frg-facefit`, `assets/` (`ict_face.bin`, `mappings.json`, `CREDITS.md`); for `frg-measure`, `data/tapes.json` and its `README.md`; for `frg-facesolve`, its `README.md` and `data/controls.json`, `data/poses.json`, `data/capture.json`; for `form3d-view`, `src/shaders/*.wgsl` (with `ribbons.wgsl` since 0.14.0), `examples/studio.rs` and its `README.md`; for `form3d-export`, `data/game.json` (our game joint names) and its `README.md`; for `frg-body`, its `README.md`; for `frg-layers`, its `README.md`; for `frg-pose`, `data/stances.json`, `data/mhr.json` (MHR's limits and twist shares, Apache-2.0) and `data/mpfb.json` (our MPFB2 limits); for `frg-mouth`, `data/crowns.json` (our crown templates) and its `README.md`; for `frg-groom` and `frg-hairsim`, their `src/` only (their reasons are in each crate's `HASHOUT_LOG.md`, which the archive leaves out); for `frg-look`, its `README.md` and `examples/bake.rs` (the form3d-looks generator, the one place it writes files); for `frg-toon`, its `README.md`; for `frg-tissue`, `frg-photofit`, `frg-dna` and `frg-motion`, their `src/` (their reasons are in each crate's `HASHOUT_LOG.md`) |
| `LICENSE`, `NOTICE.md`, `THIRD-PARTY-NOTICES.txt` | Apache-2.0, where the code comes from, and the ICT-FaceKit notice and change list with the crates.io licences |
| `CLAUDE.md` | the rules for changing the crates, with FormRig's deformer patent guardrails |
| `pack.py` | packs the archive from a commit and writes the record, `SHA256SUMS` and the release notes |
| `records/form3d-<version>.json` | the record of each version |
| `HASHOUT_LOG.md` | why things are the way they are |
| `CHANGELOG.md` | what each version changed |

## The record

`records/form3d-<version>.json`, written by `pack.py` and attached to the release:

| Field | What it holds |
| --- | --- |
| `version`, `tag`, `asset`, `url` | the pack's version, its tag, the archive's name and its download address |
| `sha256`, `bytes`, `files` | the archive's SHA-256, its size and the number of files in it |
| `crates` | each crate's name and version |
| `toolchain` | the Rust channel of `rust-toolchain.toml` |
| `source` | this repository, the folder, the commit that last changed a packed file, and where the code comes from |
| `licence`, `documents` | Apache-2.0, and the SHA-256 of `LICENSE`, `NOTICE.md` and `THIRD-PARTY-NOTICES.txt` |
| `data` | the bundled third-party data (`ict_face.bin`, and since 0.7.0 `frg-pose`'s `data/mhr.json`) with its SHA-256, size, licence and where its notice is |
| `dependencies` | every crates.io package of `Cargo.lock` with its version and licence; none is inside the archive |

## How an app uses it

1. Carry a copy of the record (for example `native/form3d.json`). The app reads `version`, `asset` and `sha256`.
2. A setup script downloads
   `https://github.com/nodemode-dev/formai-binaries/releases/download/form3d-<version>/form3d-<version>.tar`,
   checks its SHA-256 against the record, and unpacks the contents of the one top folder `form3d-<version>/` to `vendor/form3d-<version>/`, which git ignores. If the hash differs, nothing is installed and the script says so.
3. `FORM3D_ARCHIVE=/path/to/form3d-<version>.tar` makes the script use that file instead of the download, for a version not yet published. It is still checked against the record's hash.
4. The app's build and its CI run the script before cargo.
5. The app's workspace table points at the crates by path:

   ```toml
   [workspace.dependencies]
   frg-core = { path = "../vendor/form3d-0.1.0/crates/frg-core" }
   frg-drive = { path = "../vendor/form3d-0.1.0/crates/frg-drive" }
   ```

   The unpacked folder is a workspace of its own, which the crates take their package fields and dependencies from. Keep it outside the app's own Cargo workspace folder (`vendor/` beside `native/`), or list it in the app workspace's `exclude`; otherwise cargo makes the crates members of the app's workspace and stops at their inherited fields. The app's own `Cargo.lock` decides the crates.io versions in its build; the versions in form3d's lock are the ones the record names and the notices cover.
6. An app that links `frg-facefit` ships `ict_face.bin` inside its binary and carries the ICT-FaceKit notice and change list from `THIRD-PARTY-NOTICES.txt` in its own `NOTICE.md` and `THIRD-PARTY-NOTICES.txt`; its notices script reads the bundled data from the record's `data`.
7. Code that touches skinning follows the deformer patent guardrails in `CLAUDE.md` (FormRig's law 13), and the app's own `CLAUDE.md` names them.
8. An app that offers bodies through `frg-body` carries the form3d-bodies record too, downloads that pack when the user asks for a body (checked the same way), reads `bodies/<name>.f3body` and passes the bytes to `frg_body::BodyModel::from_bytes`. It shows the pack's `NOTICE.md` (the MHR Apache-2.0 notice and change list, the MPFB2 CC0 credit) and carries those rows in its own notices for the bodies it offers. `frg-body` 0.3.0 reads F3BODY format 1 (form3d-bodies 0.1.0). `frg-body` 0.4.0 reads the same format; `frg-facesolve` on an MPFB2 body needs form3d-bodies 0.2.0, whose MPFB2 file carries the face targets (on 0.1.0 it reports that the head has no face shapes), and `frg-measure` works with either. `frg-body` 0.5.0 reads F3BODY format 1 from any form3d-bodies version; the slider table (`sliders.json`, read with `frg_body::SliderTable::from_bytes`), MPFB2's joint rotations and the height, proportion and breast targets need form3d-bodies 0.3.0, which also adds `bodies/mhr-lod0.f3body`. An app that offers sliders carries `sliders.json` with the bodies and translates names and hints by slider id.
9. An app that poses bodies builds a `frg_pose::Skeleton` from the same model, shape and height it evaluates with, keeps a `PoseState` per character (its bytes are the saved pose), and calls `frg_pose::evaluate`, which runs frg-body and places the body; drags take the `Posed::placement` of the body on screen. With edit layers it builds the skeleton with `Skeleton::from_layered` and poses with `frg_pose::evaluate_layered`, both given frg-layers' `Applied::offsets` and `Applied::joints`; with sliders it sets `Skeleton::abduction` from `SliderBody::abduction`. An app that links `frg-pose` carries the MHR limits notice (see `NOTICE.md`), since `data/mhr.json` is compiled into every build of the crate.
10. An app that shows a mouth builds a `frg_mouth::Dentition` (and a `Tongue`), places it with `Placement::fit` on the body it shows (re-run when the body's shape changes) and draws each arch with `Placement::upper` and `Placement::lower` from the evaluated body's joints. On MHR the lower arch follows `c_jaw`; on MPFB2, which has no jaw joint, the app passes a `Jaw`. With the face rig, `Placement::jaw_from(&placement.rest_map(..), &rig.jaw_motion(..))` gives that `Jaw` on either base. The tints are vertex colours; the lip strips are textures for the face mesh's lips, mapped through `Placement::lips` (or a fitted `LipContour`) in the lip frame.
11. An app that offers hair builds a head with `frg_groom::Head::from_body(&model, &evaluated)`, grows a style from the form3d-groom pack (tag `form3d-groom-<version>`, `hair/<id>.fgroom` read with `frg_groom::GroomFile::from_bytes`) with `Recipe::grow`, makes fibres with `frg_groom::fibres` and refits them with `Fibres::refit`; brows and lashes grow from `brows/` and `lashes/` the same way. For dynamics it creates `frg_hairsim::Sim::new(&groom, Params::default())` and calls `step` once per 1/120 s with the head's pose (from `Head::follow` on the posed body, for example `frg_pose::evaluate`'s `Posed::body`) and `Colliders { head: Some(&head.field), body: Some(&head.body), capsules: &head.capsules }`, then makes fibres from `Sim::posed`. form3d-groom's styles are NodeAgentc, Inc.'s own (Apache-2.0); the app carries its NOTICE row.
12. An app that offers baked looks carries the form3d-looks record, downloads that pack when the user asks for one (checked the same way) and reads its `catalogue.json`. The pack is Apache-2.0 and the owner's own; it carries no third-party notice.
13. An app that plays motion carries the form3d-motion record, downloads that pack when the user wants motion (checked the same way), reads `index.f3midx` with `frg_motion::Index::from_bytes`, a clip with `Clip::from_bytes` and its map with `NameMap::from_bytes`, and retargets with `frg_motion::retarget` onto the same `frg_pose::Skeleton` it poses with and `NameMap::builtin(&skeleton.base)`; `frg_motion::solved` turns a sampled pose of the result into a `frg_pose::Solved` for `frg_pose::evaluate` (or `evaluate_layered` with edit layers). It shows the pack's `NOTICE.md` (the Rocketbox MIT notice and change list) and carries that row in its own notices.
14. An app that exports builds a `form3d_export::Character` from the body's `rigged` document (with `FaceRig::write_morphs` targets), sets the reduced palette from `frg_weights::four::reduce`, adds surfaces (`Surface::skin`, `Surface::eye`), the mouth (`add_mouth`) and hair (`add_hair`), sets `pose` from `Evaluated::locals`, and writes the bytes of `rigged`, `animation` (with `sample_clip`), `game`, `obj`, `csv` or `alembic` where the user chose. The GLB's `_JOINTS_REDUCED` and `_WEIGHTS_REDUCED` are glTF application attributes; a strict reader that refuses them takes `Palette::Reduced`.

## Checks

```
cd form3d && cargo check --workspace --locked
cd form3d && cargo check --workspace --locked --target wasm32-unknown-unknown
cd form3d && cargo run -p form3d-view --release --example studio -- /tmp/form3d-view.png [/path/to/form3d-bodies-<version>]
python3 form3d/pack.py --check
python3 form3d-bodies/pack.py --check
python3 form3d-groom/pack.py --check
python3 form3d-looks/pack.py --check
python3 form3d-anatomy/pack.py --check
python3 form3d-vision/pack.py --check
python3 form3d-motion/pack.py --check --text-only
```

The example needs an adapter; a machine with no GPU uses Mesa's llvmpipe through the GL backend. With the bodies folder it also writes `/tmp/form3d-view-measure-face.png` and prints the tape fits (target, achieved and residual per tape, the largest residual after each stage) and the face sculpts (target, achieved and residual per dragged marker, the pinned markers' drift).

`pack.py` refuses a build script, C or C++ source, a path dependency, `#[path]` or include that leaves the folder, a registry dependency it does not name, and a locked package with no licence row.

## Cutting a new version

1. Change the source on a branch of formai-binaries. form3d is the single source of truth for its crates (FormRig removed its copies in 0.18.0), so every change to a pack crate is made here, in `form3d/`, through its own pull request; no app edits a copy.
2. Bump `[workspace.metadata.form3d] version` in `Cargo.toml` (minor for features or a breaking change, patch for fixes); bump `[workspace.package] version` only when the crates take a new FormRig engine version. Add the `CHANGELOG.md` section and a `HASHOUT_LOG.md` entry. A new crates.io dependency also needs its rows in `NOTICE.md`, `THIRD-PARTY-NOTICES.txt` and `pack.py`'s licence table.
3. Run `cargo check --workspace --locked` (after `cargo update -p <crate>` for a new dependency), commit, then run `python3 form3d/pack.py`. It packs the committed tree (never uncommitted files), writes `records/form3d-<version>.json` and puts the archive in `form3d/dist/`. Commit the record last, as `chore(release): form3d <version>`. The record is outside the archive, so committing it does not change the archive.
4. Open a pull request. The `form3d` workflow checks the workspace and checks the record against a fresh pack.
5. After the merge, push the tag `form3d-<version>` on the merge commit. The workflow checks the tag against `Cargo.toml`, refuses if that release exists, checks the record again, and publishes the archive, the record and `SHA256SUMS`.
6. Each app (FormRig, FormSculpt, FormFabric, FormShot, FormCharacter) takes the new version in its own release: it updates the record it carries and the version its workspace pins (`vendor/form3d-<version>/` paths), so it builds against the new hash.

The archive is reproducible: the same commit gives the same bytes and the same SHA-256 (entries sorted, times, owners and groups 0, files 0644, folders 0755). It is an uncompressed tar for the same reason as formvector's: gzip's bytes depend on the zlib that writes them.

## Licence

Apache-2.0 (`LICENSE` in this folder), Copyright 2026 NodeAgentc, Inc. The `frg-*` crates come from FormRig and `form3d-view` was written here, both by the same owner. The one piece of third-party material inside is the face template `crates/frg-facefit/assets/ict_face.bin`, derived from ICT-FaceKit Light (MIT, Copyright (c) 2020 USC Institute for Creative Technologies); its notice and change list are in `THIRD-PARTY-NOTICES.txt`. Since 0.7.0 `crates/frg-pose/data/mhr.json` holds joint limits and twist shares derived from the Momentum Human Rig v1.2.2 (Apache-2.0, Copyright (c) Meta Platforms, Inc. and affiliates), with its notice and change list in the same file. The crates.io dependencies (glam, serde and serde_json with what they need, and wgpu with what it needs for `form3d-view`; MIT, Apache-2.0, Zlib, ISC or BSD, listed with versions in `THIRD-PARTY-NOTICES.txt`) are downloaded by cargo and are not inside the archive.
