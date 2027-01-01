# HASHOUT_LOG · frg-facesolve

Living context log for `crates/frg-facesolve/`. The crate's 0.4.0 reasons (markers, the marker solve, the precision layer, the first fairing) are in form3d's own `HASHOUT_LOG.md`; this file holds what came after. Newest entry first.

## src/eyelids.rs

### the eye opening looks at the eyes alone
- refers-to: src/eyelids.rs :: EyeOpening::find
- kind: performance
- logged: v0.19.0 · 2027-01-01

Two ordered maps over every edge and every triangle of the body were built at each new shape to grow a band of 32 triangles. The edges are now those of the triangles that could join the band, and the mirror of a vertex is looked for among those about the eyes, with the whole body as the answer where that could miss a nearer one. The bands, rims and seats are the same.

### the ball's radius belongs to the band that is left (review)
- refers-to: src/eyelids.rs :: EyeOpening::find
- kind: fix
- logged: v0.16.0 · 2026-12-21

The loop that puts back band triangles the ball would not fill took the radius, then shrank the band, at most three times. Had the third pass still shrunk it, the radius would have been measured without the triangles it had just put back, and the ball could poke through them. The loop now runs until a pass leaves the band alone (it only ever shrinks, so it ends), and the radius it returns is the one measured against that band. MHR's default body already settled within the three passes, so its seats are unchanged. Units: distances here scale with the eye spacing over 64 mm, while frg-mouth's `follow.rs` works in metres; both are right for frg-body, which returns metres for every base.

### MHR's eyes open and the balls sit on their joints (S-formrig-013)
- refers-to: src/eyelids.rs :: EyeOpening::find, EyeOpening::socket, EyeOpening::open_indices, EyeOpening::ball, EyeSeat, BAND_SHRINK, LID_CLEARANCE_MM
- kind: fix
- logged: v0.16.0 · 2026-12-21

FormRig drew MHR's eye meshes and saw only skin: MHR's LOD 1 is one closed surface, and across each eye a band of large triangles (5 to 18 mm^2, no vertex inside the opening) joins the upper lid's margin to the lower lid's, so the lids look open but are sealed. Measured on form3d-bodies 0.3.0 at 1.75 m: the band lies at least 1.9 mm in front of a 12 mm ball on the eye joint within 6 mm of its axis (FormRig's export put its 24 mm balls there and measured 4 to 6 mm of skin in front). The same kind of cause as the closed mouth (frg-mouth's `MouthOpening`), so the same kind of answer, for display: `EyeOpening::find` evaluates the face rig with `lid_close`, `lid_widen` and `lid_tense` on both sides; the band is the triangles that collapse when the lids close (closed area under `BAND_SHRINK`, 0.35, of the rest area; band triangles fall to 0.03 to 0.3, lid skin stays above 0.5 except in the corner folds), grown across shared edges from the triangle the eye joint's forward ray meets, within 0.45 of the eye spacing. MHR's two sides are not quite the same mesh (one inner-corner triangle collapses to 0.37 on the left and under 0.35 on the right), so each eye's band is joined with the mirror of the other's (vertex by nearest mirrored position, triangle by its three corners) and the two eyes open alike. The ball sits on the eye joint's rest position, so turning the joint (gaze) never moves its surface; its radius is the nearest skin (point to triangle, every triangle within half the eye spacing except the band) at rest and in the three lid poses, less `LID_CLEARANCE_MM` (0.6 mm, scaled by the eye spacing over 64 mm). Band triangles the ball would not fill (a corner outside its radius from the eye's axis) are put back and the radius taken again, so no opening shows past the ball; this keeps a small skin fold at the inner corner, like the caruncle. Result at 1.75 m: 64 triangles out (32 per eye), two 30-vertex rims, balls of 14.26 and 14.39 mm (MHR's joints sit deeper than an anatomical eye centre, so a ball on the joint is larger than a 12 mm eye; a smaller ball moved forward off the joint would swing into the lids when the gaze turns), found in under 0.2 s. A radius outside 6 to 20 mm (scaled) or no band in front of an eye is refused. `ball` gives the eye's own frame (centre at the origin, +Z the line of sight, as form3d-view's eye shading and frg-look's eye texture expect) on a posed body through the eye joint. Display only: evaluation, vertex count and skinning are unchanged; MPFB2 is refused (no expression basis; its lids are open already). Not a deformer, so law 9 is not engaged. Renders: shots5/engine/S-formrig-013-before.png (the full mesh with 12 mm balls on the joints: lids sealed) and -after.png, -after-side.png (band left out, seated balls, frg-look's default eye); checked also with the gaze turned 25 degrees and with the lids closed (the ball never shows through).

## src/controls.rs

### the opposed pairs and eye channels for other expression bases
- refers-to: src/controls.rs :: opposed_controls, eye_channel_controls; ../frg-gnm/src/face.rs :: GnmRig
- kind: decision
- logged: v0.17.0 · 2026-12-21

frg-gnm's face rig drives the same 72 controls on GNM's OpenXR-named expressions and must net the same opposed pairs and read the same eye channel table as `FaceRig`. Both tables live in `data/controls.json` behind the crate-private `tables()`; two read-only accessors expose them instead of copying the data into frg-gnm. Additive (law 7): nothing existing changes. GNM's `Face` (markers, face mask, identity basis) is built in frg-gnm from this crate's public `Face`, `Head`, `Landmark` and `Basis`, so `MarkerSolve` and `Precision` run on GNM unchanged (frg-gnm's log has the numbers).

## src/precision.rs

### the mask factor, masked handles and the precision record (P-001 to P-004, P-025)
- refers-to: src/precision.rs :: mask_factor, Precision::add_masked, Precision::displacement, PrecisionRecord, Precision::from_record
- kind: fix
- logged: v0.15.0 · 2026-12-21

Round 4's replay of the reference's precision layer (parity unit edit-layers) agreed to float precision on the kernel and the joint solve, and differed in four ways. Root cause of the first two: `displacement` scaled every vertex by its head mask, and `add` took a handle anywhere, so a handle on a vertex with mask 0.95 landed on 95 % of its offset, which broke the layer's own promise that each handle lands exactly. Now the scale is `mask_factor`: 1 from mask 0.9 up, falling linearly to 0 at mask 0 (the neck transition still fades the layer), and `add_masked` refuses a handle whose vertex is below 0.9, so every accepted handle lands exactly. `add` keeps its old behaviour for callers that place handles themselves (law 7). The reference divides by max(0.9, mask) in the value it returns (0.5 mask gives 1.11 times the field), which only makes sense with a later multiply by the mask in its own pipeline; ours is the final displacement, so on partly masked vertices the replay still differs by design (case 3 layers 1 and 3, 4 vertices each). Replay: 23 of 30 layers before, 26 after (case 9 layers 0 and 1 and case 10 layer 0 now pass).

The record: form3d now owns the layer as `PrecisionRecord`, our own JSON shape (`format`, `strength`, `handles` with `vertex`, `offset_mm`, `radius_mm`), read against the mask: a format other than 1 is an error, bad handles are skipped and named for the app to show. Vertex ids are JSON numbers, so the key checks a string-keyed document needs do not arise.

Kept on purpose (P-003): the default radius 22 mm and the length cap 25 mm are our own constants, chosen against MHR's and MPFB2's heads in 0.4.0; the reference's are 23 mm and 24 mm (case 3 layer 4 and case 6 still differ by those). P-025: the README now has a table of defaults, units and ranges for apps porting settings.

### clippy at the pinned toolchain
- refers-to: src/precision.rs :: Precision::displacement; src/marker.rs :: drag_delta, stage
- kind: fix
- logged: v0.15.0 · 2026-12-21

The integrator ran `cargo clippy -- -D warnings` (Rust 1.99.1, `rust-toolchain.toml`) on every crate 0.15.0 changed. `displacement` sums the kernels over centres, handles and coefficients zipped together instead of by index; the pinned-row columns of the marker solve are built for the three axes at once with `std::array::from_fn`, in the same order; `drag_delta` keeps its eight arguments under an allow, because a new signature would break the apps that call it (law 7). Same results. CI does not run clippy; the release does.

### morph targets through frg-body's seam map
- refers-to: src/rig.rs :: FaceRig::write_morphs; ../frg-body/src/pack.rs :: BodyModel::seam_map
- kind: decision
- logged: v0.8.0 · 2026-12-20

The join the entry "evaluation order, eyes and morph targets" asked for, made on the integration branch once frg-body 0.5.0 (which adds `seam_map`) was under this crate: `write_morphs` takes the body vertex behind each of `rigged`'s seam-split vertices from `BodyModel::seam_map()[i].0` instead of matching the exact bits of placed positions, so it no longer depends on `rigged`'s floor, scale and order of operations, and a change there cannot make it fail. A document whose first mesh does not have the seam map's vertex count is refused; the old 90 % match threshold is gone with the match. The height scale is still measured as before, for the targets' metres. Checked with a scratch program on form3d-bodies 0.3.0: 72 targets on MHR LOD 1's 19,455 rigged vertices, every one non-zero (`jaw_open` up to 0.0398 m); MPFB2 writes none, as it has no expression basis.

### why the rig lives here, and its version
- refers-to: src/rig.rs :: FaceRig; Cargo.toml
- kind: decision
- logged: v0.8.0 · 2026-12-21

The full-scope plan puts the face rig in `frg-face` and `frg-facesolve`. The rig needs a `frg-body` model (its expression shapes, skin weights, joints, rest frames) and this crate's head and markers, and `frg-face` is FormRig's document-level crate with no body in it, so the rig is a module here and `frg-face` carries only the body-free eye motion generator. The crate moves to 0.8.0, the pack version it last changed in. New dependencies are the workspace's own: `frg-core` (the morph targets `write_morphs` writes), `frg-face` (the eye frame) and `serde_json` (the data tables); no crates.io package is added, so no licence row changes. Additive only (law 7): nothing of 0.4.0 changed.

### our control names, and the compatibility lists as data
- refers-to: data/controls.json, data/poses.json, data/capture.json; src/controls.rs :: tables, from_capture, mirror_control
- kind: decision
- logged: v0.8.0 · 2026-12-21

The brief: named expression controls with our own names, a compatibility list for common capture naming allowed as data. Each of MHR's 72 expression shapes gets one control with our id (lower snake case, a plain verb or state, the side last: `brow_down_l`, `lid_tense_r`, `mouth_corner_up_l`, `lip_roll_in_low_r`, `jaw_shift_left`); MHR's own shape names are read from the body file (Apache-2.0 data, already noticed with the body pack) and appear only as the targets each control drives. Sides were checked on the data: every `_L` shape's delta centroid sits at +X, the character's left, the side frg-body calls left, so `_l` maps to `_L`. Opposed pairs net out (`a - b`, the positive part to one side) before the 0..1 clamp, so a capture or an app sending both cannot stack two opposite shapes. MHR's expression basis is linear and has no combination shapes; "correctives where MHR provides them" is its pose network, which the rig feeds by turning the eye and jaw joints (its features cover every joint from the third on), so a gaze or a skinned jaw opening drives the same correctives a body pose does. The 18 poses are compositions of ours, weighted by eye on renders. Capture: the 52 ARKit-style names (the subject's own left and right; `eyeLookIn` on the left eye looks toward the character's right) and FACS action units by number, with a side as suffix or prefix for unilateral codes; names with no counterpart (a tongue, unknown units) come back unmapped rather than guessed, and `mirror` flips sides for capture in image space. All three tables are JSON inside the crate read with `include_str!` (law 4), parsed once.

### evaluation order, eyes and morph targets
- refers-to: src/rig.rs :: FaceRig::offsets, FaceRig::pose, FaceRig::evaluate, FaceRig::add_eyes, FaceRig::write_morphs
- kind: decision
- logged: v0.8.0 · 2026-12-21

Order: the shape's expression components are taken out of the shape (their values join the face's), the neutral rest body is built, the face layer (a marker sculpt or precision layer) is added, the jaw edit acts on that, the expression's deltas are carried through the edit, and the result goes to `BodyModel::evaluate_with` as rest offsets, so pose correctives, skinning, the height pin and grounding are the body's. Checked on MHR: the smile through the rig and the same weights given as shape components differ by at most 5e-7 m with no jaw edit. MHR's LOD 1 mesh is one connected skin (no eyeballs, teeth or tongue), and its eye-look shapes move only the lids and the skin about the eyes, so the gaze also turns the `l_eye` and `r_eye` joints: the turn is yaw about Y then pitch about -X in the head's rest frame, conjugated into each joint's local frame by its rest rotation (read once from an evaluation of the default body), so `Evaluated::joints` gives the eye geometry's orientation and it follows the head (checked: 20 and 10 degrees asked, 20.00 and 10.00 measured on the joint). Eye channels map to controls by `eye_channels` in `data/controls.json`; MHR has no lower-lid-down shape, so `lower_lid_down` opens the lid slightly through `lid_widen` (0.25), our approximation. `write_morphs` finds each vertex of `rigged`'s seam-split mesh by the exact bits of its placed position (the same floor, scale and order of operations `rigged` uses), because frg-body keeps its seam map private; with MHR's bone proportion channels set the targets are rest-space deltas on a proportioned bind, a close approximation. A frg-body accessor for the seam map would make this exact without the position match; it is listed in the lane's joins.

## src/jaw.rs

### jaw edits in the neutral frame, before the expression
- refers-to: src/jaw.rs :: JawEdit, JAW_LIMITS, JawRig::new, JawRig::apply, JawRig::hinge, JawRig::pivot
- kind: decision
- logged: v0.8.0 · 2026-12-21

Spec 4.5: jaw edits happen in the neutral frame before expression skinning, and the neck transition is the body's. `JawEdit` is ours: a rigid part (rest opening in degrees about the pivot's left-right axis, protrusion and sideways set in millimetres) and a shape part (width across the jaw angles, height of the angles, chin projection, chin length, chin width, in millimetres), each clamped to `JAW_LIMITS`. The edit acts on the neutral rest body plus any face layer, so a sculpt and a jaw edit stack. The expression's deltas, authored on the default neutral, are then carried through the edit's local linear map (the Jacobian: the rigid part's rotation, plus the shape part's gradient by central differences 1 mm apart, each scaled by its weight), so an opening or a smile acts on the edited jaw rather than on the old one; on MHR a 12 mm wider jaw changes the full jaw-open deltas by up to 0.6 mm. Two weights per vertex, both inside the head mask (the body's own skin weights on the head subtree), so nothing outside the head moves (checked: zero on every vertex off the head) and the neck blend is the body's. The motion weight is the skin weight on the jaw joint's subtree where the base has one (MHR's `c_jaw`), so rigid edits move exactly what the joint would; the shape weight is the lower face, below the plane through the anatomical hinge and the mouth line (smoothstep over 6 % of the head height, faded out 15 % of the head height behind the hinge). The two differ on purpose: MHR skins its jaw angle mostly to the head, so with the skin weight alone a 10 mm width edit moved the angles 1.8 mm; with the shape region it moves them 9.2 mm (10.0 on MPFB2), and chin edits land exactly (5.00 and 6.00 mm asked, 5.00 and 6.00 measured). The anatomical hinge, ours, is 5 % of the head height below and 8 % in front of the midpoint of the ear markers (where the condyle sits, in front of the ear canal); the rigid pivot is the jaw joint on MHR, so edits agree with its skinning, and the hinge on MPFB2, which has no jaw joint. Shape kernels are Wendland C2 ((1 - d)^4 (4d + 1)) centred on the jaw-angle markers (radius 45 % of the head height) and the chin marker (40 %); chin width spreads across 35 % of the jaw-angle half-span. All constants ours, tuned on renders of both default heads at three-quarter view.

### the lower jaw's rigid motion for teeth
- refers-to: src/jaw.rs :: JawMotion, JawRig::motion, fit, jacobi4
- kind: decision
- logged: v0.8.0 · 2026-12-21

MHR opens the jaw by a blend shape (`jawDrop`, about 4 cm at the chin), not by its jaw joint, so teeth and a tongue (the mouth lane) cannot ride a joint. `JawRig::motion` gives them a rigid transform in the model's rest space and units: the edit's rigid part about the pivot, then the best rigid fit of what the expression's jaw controls do to the mandible's strongly weighted vertices (motion weight at least 0.9), carried through the edit. The fit is Horn's closed-form quaternion method ("Closed-form solution of absolute orientation using unit quaternions", JOSA A 1987): the largest eigenvector of the 4 by 4 matrix from the weighted cross-covariance, found by cyclic Jacobi rotations. Measured on MHR: full `jaw_open` fits a 16.1 degree turn about X; an edit of 4 mm forward and 5 degrees open gives exactly 5.00 degrees and moves the pivot 4.00 mm. The posed transform is the head's skinning of that rest transform, which the mouth lane applies.

## src/fairing.rs

### the fairing operator, and law 9
- refers-to: src/fairing.rs :: Fairing::new, Fairing::apply, FairOptions; src/lib.rs :: Face::fairing
- kind: decision
- logged: v0.8.0 · 2026-12-21

Spec 4.5 asks for fairing on welded head edges with brush-boundary hinges, a relax that follows welded edges only so crease sides do not merge, and a delta-mush interpolation after the last pass. `Fairing` does the first two and replaces the third, for the patent reason in the next entry. It is a linear operator built once from the rest mesh: per masked vertex, its welded one-ring weighted by the hinge on the rest mesh ((1 + cos of the dihedral) / 2, squared, as the 0.4.0 `fair`), every pass a smoothing step by lambda and an inflating step by mu (Taubin, "A signal processing approach to fair surface design", SIGGRAPH 1995: lambda 0.5, mu -0.53 here, so a smooth layer keeps its volume; measured on MHR, a bump over half the head lost nothing measurable and a checkerboard's edge roughness fell from 1.20 to 0.31 in the default four passes), each step scaled per vertex by strength times mask. Crease protection, ours: an edge is a crease where its faces meet at more than 55 degrees on the rest mesh or where it has other than two faces (an open border such as the mouth or eye opening); a vertex on exactly two crease edges smooths along them only, so a lid or lip line keeps its shape and its two sides never mix (cf. the feature-line handling in Hildebrandt and Polthier, "Anisotropic filtering of non-linear surface features", Eurographics 2004); a vertex at a crease end or corner holds. Only welded edges are used, never proximity, so the upper and lower lips, which touch without sharing an edge, cannot merge. Vertices outside the mask hold and feed their masked neighbours (the brush-boundary hinges), so the faired region meets its border smoothly. The passes are multiplied out once into one sparse row per vertex (weights under 1e-7 dropped, each row renormalised to sum to one so a constant layer is kept exactly up to float rounding: 3e-6 on MHR); applying it is one sparse product (5,685 rows and 957,158 weights on the MHR head, built in 0.6 s, applied in 3 ms). Form3d law 9 says delta mush is evaluated from smoothing matrices precomputed from the rest mesh and never by relaxing the posed mesh. This operator is precomputed from the rest mesh, and it is only ever applied to an edit layer (a displacement field in rest space), never to positions, rest or posed. The 0.4.0 `fair` stays as it was (law 7).

### why there is no delta-mush interpolation: the patent check
- refers-to: src/fairing.rs
- kind: decision
- logged: v0.8.0 · 2026-12-21

Searched Google Patents and the web on 21 December 2026 for granted, live claims on delta mush, detail-preserving relaxation and mesh fairing. Found: US 10,740,968 B2, "Patch-based surface relaxation" (Pixar, priority 14 February 2018, granted 11 August 2020, shown active to 2039). Its claim 1 determines a relaxation offset for each vertex of a first geometry and of its corresponding vertices in a second geometry, and updates each vertex of the first from both offsets and a rotation that carries the second geometry's offset into the first's frame; claim 19 flattens each vertex's edge stencil into a decal map and weights its edges by span. The classic delta-mush interpolation (smooth the rest and the edited surfaces, store the rest detail in local frames of the smoothed rest, rotate it onto the smoothed edited surface and add it back) is exactly a relaxation offset on two geometries joined by a rotation, so building it would read on claim 1. We do not build it. The goal it serves (keep the rest surface's detail while an edit is smoothed) is met differently: the operator filters only the edit layer, a displacement field, and the rest surface is never smoothed, so its detail is never removed and never needs to be put back; there is no relaxation offset of any geometry, no second geometry, no local frame and no rotation, and the weights are dihedral hinges on the mesh's own one-ring, not span-aware weights on a flattened stencil. US 7,239,313 ("System and method for diffusing curvature", filed 2004) came up in the same search and has expired. The operator rests on Taubin 1995 and Desbrun, Meyer, Schroeder and Barr, "Implicit fairing of irregular meshes" (SIGGRAPH 1999), both published long ago. This is an engineering record, not legal clearance; anything near law 9 still goes to the owner and counsel first.
