# frg-facesolve

Face solving on a `frg-body` head: markers on each base's head, marker sculpting as a regularised solve over a face shape basis with pinned markers held exactly and depth-only dragging, the radial-kernel precision layer, and fairing; and the face rig: named controls over MHR's expression basis, jaw edits on the neutral face, eye joints and the eye motion channels. Library code only, no I/O, builds and runs on `wasm32-unknown-unknown`. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Head, markers and basis

`Face::new(model)` works on the base's default body:

- **Head**: each mesh vertex's weight on the head joint and every joint under it (0 to 1, the mask the layers fade by); the head vertices are those with any weight, and the skin markers sit on is the connected part of the vertices with at least half their weight there that holds the top of the head (so eyeballs, teeth and tongue stay out).
- **Markers** (23): a front profile of the midline section of the head gives the head top, forehead, nose bridge, nose tip, nose base, upper lip, mouth line, lower lip and chin (turning points of the profile in windows sized by the head's height); probes at fixed fractions of the head's width give the eyes, brows, cheeks, nostrils, mouth corners, jaw angles and ears, found on the left and mirrored to the right.
- **Basis**: on MHR, its 45 identity components (Apache-2.0) faded by the head mask; on MPFB2, its 264 CC0 face targets (the `face` components of form3d-bodies 0.2.0) faded the same way. Each column is sparse over the head vertices.

## Marker sculpting

`MarkerSolve::new(basis, markers, dragged, pinned, lambda)` factors once per choice of dragged and pinned markers; `solve(basis, start, moves)` then runs for every drag step. It finds the coefficient change x minimising the dragged markers' misfit plus lambda times the size of the whole head displacement (x^T G x with G the basis Gram matrix, plus a small ridge), with every pinned marker held exactly (A_p x = 0, by the Schur complement of the constraint), then a stabilising pass that also targets the untouched markers with the negative of their predicted motion, so neighbours stay put; coefficients keep to the basis limit (3 for MHR's components, 1 for MPFB2's targets) unless they were already beyond it. Falloff comes from the basis itself. `drag_delta` turns a pointer drag into a move in the head's frame at the marker's depth, and with `depth_only` (a modifier key) into a pure depth move whose sign follows the larger of the horizontal and vertical drag.

## Precision layer

`Precision` holds up to 256 handles, each a head vertex with a kernel radius (default 22 mm, 4 to 90 mm) and an offset (at most 20 mm per axis). They are solved together as one interpolation with Wendland's C2 kernel, (1 - d)^4 (4 d + 1): the kernel matrix K_ij = phi_j(|x_i - x_j| / r_j) is factored by LU with row pivoting once per layout, and each drag step solves three right-hand sides. Every vertex moves by the sum of the kernels' weights, its length capped at 25 mm, scaled by the layer's strength and the mask factor (since 0.15.0: 1 where the head mask is 0.9 or more, falling linearly to 0 at mask 0; before, the mask itself). `add_masked` (0.15.0) refuses a handle whose vertex has a head mask below 0.9, so each handle lands exactly on its offset.

Since 0.15.0 the layer has a versioned record, `PrecisionRecord` (UTF-8 JSON: `format` 1, `strength` 0 to 1, `handles` with `vertex`, `offset_mm` and an optional `radius_mm`), written by `to_record` or `to_bytes` and read by `from_record` or `from_bytes` against the head mask: another format is refused, and handles off the head, below the mask threshold, repeated or not finite are skipped and named.

Defaults and units, for an app porting settings from another tool:

| Field | Unit | Default | Range | Note |
| --- | --- | --- | --- | --- |
| offset per axis | mm in the record, model units in `add` | none | -20 to 20 | clamped per axis |
| radius | mm in the record, model units in `add` | 22 | 4 to 90 | clamped; our own default |
| displacement length | mm | | at most 25 | our own cap |
| strength | fraction | 1 | 0 to 1 | not a percentage |
| head mask threshold | fraction | | 0.9 | handles below it are refused |

## Fairing

`fair(rest, triangles, field, mask, iterations, strength)` smooths a displacement layer over the welded edges, each edge weighted by its hinge (the angle between its two faces on the rest mesh), so creases at the lids, lips and nostrils smooth along themselves and not across; it never touches posed positions.

`Fairing::new(rest, triangles, mask, options)` (since 0.8.0; `Face::fairing` builds it for a head) precomputes the whole fairing as one sparse operator from the rest mesh: hinge-weighted welded one-rings, Taubin's smoothing and inflating steps per pass so a layer does not shrink, crease protection (an edge sharper than 55 degrees or with other than two faces is a crease; a vertex on a crease line smooths along it only, a crease corner holds), and the unmasked border holding and feeding its neighbours. `apply(field)` fairs a displacement layer in one sparse product. It is only ever applied to an edit layer, never to positions, and form3d `CLAUDE.md` law 9 binds it; its HASHOUT log has the patent check and why there is no delta-mush interpolation.

## Face rig (0.8.0)

`FaceRig::new(model)` sets a base up for faces:

- **Controls**: 72 named controls (`data/controls.json`, our ids such as `brow_inner_up_l`, `lid_close_r`, `mouth_corner_up_l`, `jaw_open`), each driving MHR's expression shapes (Apache-2.0) by weight, grouped as brow, lids, gaze, cheek, nose, lips, mouth, chin and jaw, with a side (`l` is the character's left, +X). Opposed pairs (jaw and mouth sideways, eye left and right, corner up and down, nostril flare and narrow, cheek puff and hollow) net out before each control is clamped to 0..1. `pose(name)` gives 18 built-in expressions (`data/poses.json`: smile, grin, frown, surprise, fear, anger, disgust, sadness, contempt, kiss, blow, wide_open, squint, blink, winks, pout, sneer_left). `from_capture(scheme, values, mirror)` reads common capture naming (`data/capture.json`: the 52 `arkit` names, and `facs` action units with an optional side such as `AU12L`), reporting what it cannot map (a tongue); `mirror_control` flips sides. MPFB2 has no expression basis, so it has no controls; its jaw edits and gaze work.
- **Jaw edits** (`JawEdit`, millimetres and degrees): rest opening, protrusion and sideways set about the jaw pivot, and width at the jaw angles, angle height, chin projection, chin length and chin width. They act on the neutral face (plus any face layer) before the expression, whose deltas are carried through the edit's local linear map, so expressions act on the edited jaw. The motion weight is the jaw joint's skin weight where the base has one (MHR); the shape edits act on the lower face below the plane through the anatomical jaw hinge and the mouth line. Both fade with the head mask, so the neck transition stays the body's.
- **Eyes**: `FaceInput::gaze` turns the eye joints (MHR's `l_eye` and `r_eye`) by yaw and pitch in the head's rest frame, so `Evaluated::joints` carries each eye's orientation for eye geometry; `add_eyes` takes a frame of `frg-face`'s eye motion generator and adds its twelve channels as controls (`eye_channels` in `data/controls.json`) and its directions as the gaze.
- **Evaluation**: `evaluate(model, shape, pose, options, input, layer)` is `BodyModel::evaluate_with` on the neutral shape with the face's offsets and the eye and jaw joint rotations added to the pose, so the body's pose correctives (which MHR provides for the neck, head, jaw and eye joints, and which are off unless `Options::correctives` is turned on) see them; expression shapes given in the shape join the face's. `offsets` and `pose` give the two halves for an app that evaluates itself.
- **Teeth**: `jaw_motion` gives the lower jaw's rigid transform in rest space (the edit's rigid part, then the best rigid fit of the expression's jaw controls), for teeth and a tongue to ride.
- **Morph targets**: `write_morphs` writes every control as a named morph target, carried through the jaw edit, onto the document from `BodyModel::rigged` with the same shape and options, for apps that animate by morph weights.
- **Open eyes on MHR (0.16.0)**: MHR's lids are sealed by a band of skin across each eye. `EyeOpening::find(model, shape, options)` finds the bands (the triangles that collapse when the lids close, the same on both sides) and seats a ball on each eye joint, as large as fits `LID_CLEARANCE_MM` inside the skin at rest and with the lids closed, widened or tensed. Draw `open_indices(&render_mesh.indices)` instead of the body's triangles and an eyeball of `seats[k].radius` at `ball(&posed, k)` (its own frame: centre at the origin, +Z the line of sight, as form3d-view's eye shading takes it); the gaze turns it with the joint and the lids close over it. Display only; MPFB2 is refused (its lids are open).

## On a GNM head (0.17.0)

`frg-gnm` builds a `Face` for Google's GNM Head (`GnmModel::face`: its face mask, our markers on GNM, its head identity components as the basis), so `MarkerSolve` and `Precision` run on it unchanged, and drives the same controls on GNM's OpenXR-named expressions (`frg_gnm::GnmRig`). `opposed_controls` and `eye_channel_controls` expose this crate's opposed pairs and eye channel table for such a rig.

## Use

```rust
let face = frg_facesolve::Face::new(&model)?;
let tip = face.marker("nose_tip").unwrap();
let pins: Vec<usize> = ["forehead", "chin", "ear_l", "ear_r"].iter().filter_map(|n| face.marker(n)).collect();
let solve = frg_facesolve::MarkerSolve::new(&face.basis, &face.landmarks, &[tip], &pins, frg_facesolve::LAMBDA)?;
let coefficients = solve.solve(&face.basis, &vec![0.0; face.basis.columns.len()], &[move_in_model_units]);
let offsets = face.offsets(&coefficients, None);
let body = model.evaluate_with(&shape, &pose, &options, &offsets)?;

let rig = frg_facesolve::FaceRig::new(&model)?;
let mut eyes = frg_face::EyeMotion::new(seed, frg_face::EyeSettings::default());
let mut input = frg_facesolve::FaceInput { expression: frg_facesolve::pose("smile").unwrap(), ..Default::default() };
input.jaw.chin_forward_mm = 3.0;
rig.add_eyes(&eyes.advance(dt), &mut input);
let body = rig.evaluate(&model, &shape, &pose, &options, &input, Some(&offsets))?;
```
