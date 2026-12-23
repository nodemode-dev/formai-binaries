# HASHOUT_LOG · frg-photofit

Living context log for `crates/frg-photofit/`. In-code comments stay near zero; the reasons, the choices and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
crates/frg-photofit/
├── src/lib.rs        the public surface
├── src/flat.rs       a bounds-checked FlatBuffers reader
├── src/tflite.rs     our TensorFlow Lite model reader and float32 interpreter
├── src/image.rs      8-bit images, bilinear sampling, turned rectangles to tensors
├── src/detect.rs     the face detector: anchors, decoding, weighted suppression
├── src/landmark.rs   the face landmark model: regions from a detection or from landmarks
├── src/fit.rs        the camera, the marker table, the head pose fit, marker moves, the fit loop with frg-facesolve
├── src/lips.rs       the lip contour from a trace, and its marker moves
├── src/gnm.rs        the direct GNM fit, and where MediaPipe's landmarks lie on GNM (0.17.0)
├── data/calibration.json  where the detector puts our markers on MHR and MPFB2, measured on their renders (0.16.0)
└── data/gnm-mediapipe.json  312 landmarks' measured places on GNM's surface (0.17.0)
```

## Table of contents

- the runtime · the licence choice: our own reader, no new dependency
- src/tflite.rs · what it runs; how it was checked
- src/detect.rs, src/landmark.rs · the decoding and the regions, from MediaPipe's published graph settings
- src/fit.rs · the calibration on renders it was not tuned on, and what binds it (J-M1); a face fits back to its own render: the per-base calibration (S-formcharacter-005); the marker table; the camera; the pose fit; marker moves; the loop
- src/lips.rs · the contour and its moves
- src/gnm.rs · MediaPipe's landmarks measured on GNM (review G-M3); the adult range in the fit; fitting GNM's identity and expression to landmarks (0.17.0)
- what is not there yet

## the runtime

### the licence choice: our own reader, no new dependency
- refers-to: src/tflite.rs, src/flat.rs; Cargo.toml
- kind: decision
- logged: v0.12.0 · 2026-12-20

The lane brief asks for a permissive runtime for the MediaPipe face models, pure Rust preferred, and the reason recorded (PLAN_full_scope.md section 8). The options: TensorFlow Lite's own C++ runtime (Apache-2.0, but C and C++, which form3d law 4 forbids, and it would need a build script); ONNX Runtime bindings (MIT, C++ underneath, same problem, and the models would need converting); tract (MIT or Apache-2.0, pure Rust, but a large tree of crates, its TensorFlow Lite front end is young, and law 5 needs the owner's yes for every new dependency). The two models use ten operators between them (2D and depthwise convolution, max pooling, add, pad, reshape, concatenation, ReLU, PReLU and float16 dequantization), so `frg-photofit` reads the `.tflite` FlatBuffers itself and runs those operators in plain Rust: no new crate, no licence row, no C, no unsafe code, no threads, and it builds and runs for `wasm32-unknown-unknown` like every other crate. The format is read from the TensorFlow Lite schema's published field layout (Apache-2.0); no TensorFlow or MediaPipe code is copied or linked. Anything outside the supported set (another operator, quantized tensors other than float16 weights, a bad offset) is an error, never a panic.

## src/tflite.rs

### what it runs; how it was checked
- refers-to: src/tflite.rs :: Model::from_bytes, Model::run
- kind: decision
- logged: v0.12.0 · 2026-12-20

Float32, batch 1, NHWC, shapes as the file declares them; SAME padding as TensorFlow defines it (total pad (out - 1) stride + (k - 1) dilation + 1 - in, the smaller half before); depthwise channel k reads input channel k / multiplier; add broadcasts over size-1 dimensions; PReLU's alpha repeats over the last axis; float16 to float32 by the IEEE 754 binary16 rule. Checked in scratch against the reference TensorFlow Lite runtime (ai-edge-litert 2.5.0, Apache-2.0, used only for the comparison and not shipped) on the same seeded random inputs: largest difference 6e-5 on outputs up to 145 (detector) and 1.1e-4 on outputs up to 162 (landmarks), float rounding. On two shared cores the detector takes about 0.06 s and the landmark model about 0.1 s in a release build.

## src/detect.rs, src/landmark.rs

### the decoding and the regions, from MediaPipe's published graph settings
- refers-to: src/detect.rs :: anchors, Detector::detect; src/landmark.rs :: region_from_detection, region_from_points
- kind: decision
- logged: v0.12.0 · 2026-12-20

The models only make sense with MediaPipe's pre- and post-processing settings, which its graph files at v0.10.21 publish (Apache-2.0): the detector reads a 128 by 128 letterboxed image scaled to -1..1 with a black border; its 896 anchors are unit squares centred on 16 by 16 cells (2 each) and 8 by 8 cells (6 each); boxes and keypoints are offsets over 128 in x, y order; scores are sigmoids of clipped logits kept above 0.5; overlapping boxes (intersection over union above 0.3) are blended weighted by score. The landmark model reads the detection's box turned so the eye keypoints are level, made square on its longer side and grown by 1.5, at 192 by 192 in 0..1; its 1404 outputs are x, y, z per point in that crop. `refine` reruns it on the region its own landmarks give (outer eye corners 33 and 263 for the turn, the points' box, 1.5 times its longer side), which steadies the result. The code is ours. On the public-domain NASA test photograph shipped with scikit-image (used in scratch only), one face is found at 0.92 and the 468 points sit on it (checked on a render of the points over the photograph).

## src/fit.rs

### the calibration on renders it was not tuned on, and what binds it (review J-M1)
- refers-to: src/fit.rs :: Calibration, Calibration::matches, Calibration::builtin, Calibration::measure, CalibrationUse, PhotoFit::calibration; src/landmark.rs :: Landmarks::model; data/calibration.json; ../frg-body/src/pack.rs :: digest, BodyModel::digest
- kind: fix
- logged: v0.16.0 · 2026-12-21

An independent review found that the entry below checked the calibration on its own five renders of one default face, and that nothing tied it to the detector or body file it was measured with. Both were right.

Evidence first. Every held-out render has its own identity (MHR: 45 identity coefficients from a normal with spread 0.9; MPFB2: a random gender and about a tenth of its face targets at 0.2 to 0.7), camera (yaw to 0.45 rad, pitch to 0.2, field of view 20 to 50 degrees), light, skin tone, and every second one an expression; on MHR half show opened eyes with eyeballs. Two measures, RMS over the head after a rigid alignment: what the fit invents when it starts from the very face in the picture (0 is right), and how far the fit is from the true face when it starts from the default one. On 30 renders per base, without calibration, with the five-render one, and with the one that ships: invented MPFB2 3.81, 0.91 and 0.44 mm, MHR 7.28, 2.69 and 1.52; face error MPFB2 5.44, 4.28 and 4.26, MHR 8.42, 5.35 and 4.89. So the old calibration did carry over, less well than its own renders said (0.12 and 0.98 mm invented there), and a wider one is better.

The one that ships is measured on 48 neutral renders per base of 48 other identities (`measure` takes a shape per view, and refits the head poses with the offsets found, four rounds). Its offsets are close to the old ones (median difference 1.5 mm, largest 5.1 at MHR's left jaw); its scatter is larger, 0.9 to 3.6 mm where it was 0.1 to 1.4, because it now holds how much the gap differs between people and not only between views of one face. The scatter threshold stays: with offsets alone the same 48-identity calibration gives 1.14 and 3.32 mm invented, 4.32 and 5.68 mm face error, worse on every count. Since that choice was made on the 30, a third set of 20 per base was rendered afterwards and used once, through the shipped `fit_face`: before 0.16.0 and now, invented MPFB2 3.92 and 0.43 mm, MHR LOD 1 7.54 and 1.27, LOD 0 8.02 and 1.92; largest vertex 13.4 and 2.9, 22.8 and 3.9, 29.5 and 5.5 mm; face error 5.26 and 4.02, 8.17 and 4.24, 8.66 and 4.50 mm. LOD 0 takes LOD 1's calibration on that evidence.

What this does not show: the default face, unfitted, is 4.04 mm (MPFB2) and 3.87 mm (MHR) from those true faces. The calibrated fit no longer makes the face worse than leaving it alone on MPFB2 (4.02) and nearly so on MHR (4.24), where the old one doubled the error, but twenty markers do not recover a likeness, so an app should not promise one. No real photograph with a known face was available; the scatter means a real move under 1 to 3.6 mm is not sculpted, on purpose. Renders: shots5/engine/review-photofit-heldout-mpfb2.png and -mhr-lod1.png (four faces each: the face drawn, refitted without and with the calibration).

What binds it: a calibration names the landmark model and body files it was measured with by a 64-bit digest of their bytes (frg-body's `digest`; the packs' SHA-256 stay the security check), and in words by pack version. `Landmarks` carries its model's digest, `BodyModel::digest` its file's. `fit_face` uses the built-in calibration only when both match; otherwise it runs the uncorrected fit and `PhotoFit::calibration` is `Refused` with a sentence for the user (`Applied` and `Off` are the others). A new form3d-vision or form3d-bodies release that changes those files therefore turns the correction off, visibly, until `measure` is run again; one that repacks the same bytes keeps it. An unreadable data file is `Refused` too, no longer a silent none. `fit_face_calibrated(..., None)` is the fit as it was before 0.16.0 (a refused calibration gives the same coefficients). The detector that only places the first crop is not part of the tie: the second pass reads the crop the landmarks give.

### a face fits back to its own render: the per-base calibration (S-formcharacter-005)
- refers-to: src/fit.rs :: Calibration, Calibration::measure, Calibration::builtin, fit_face, fit_face_calibrated; data/calibration.json; Cargo.toml
- kind: fix
- logged: v0.16.0 · 2026-12-21

FormCharacter fitted MPFB2's own neutral face to a render of itself and got a wider face with a lumpy brow and narrowed eyes. Reproduced with form3d-view renders (1200 by 1200, 35 degrees, the head at 0.75 m, the vision pack's two models through our reader): MPFB2 reprojected 8.01 px before the fit and 0.59 after, its largest vertex moved 6.19 mm; MHR 12.99 and 10.20 px, 19.54 mm. The cause: MediaPipe's face mesh and our markers are two definitions of "the eye", "the brow", "the mouth corner", and on an unchanged face they sit a few millimetres apart (MPFB2's brows 3.5 mm, mouth corners 5 mm in depth; MHR's brows 9.6 mm, mouth corners up to 12 mm), so the solve sculpted the face until our markers sat where the detector's points are. The gap belongs to the pair (base, detector), not to the person in the photo, so it is measured once per base and taken out before solving. `Calibration::measure` takes landmarks found on renders of the base itself with the cameras that made them: per view the head pose is fitted to the uncorrected markers, each marker's move onto its landmark lies in the plane facing that camera, and the offset is the least-squares point whose projections onto those planes are nearest the moves (a tiny ridge keeps an unseen direction at 0); what is left is the detector's scatter for that marker. `fit_face_calibrated` adds the offsets to the markers for the pose fit and the moves, and drops from each move the part within that marker's scatter (a soft threshold: the move shrinks by the scatter's length, never past zero), the prior that keeps a self-render at no sculpt. `fit_face` keeps its signature and now uses the base's built-in calibration (`Calibration::builtin` by body name, `mhr-lod1` and `mpfb2`, another level of detail by its family), so apps get it without a change; `fit_face_calibrated(..., None)` is the old behaviour.

These first values, replaced the same day (entry above; the figures here are in-sample: the front view is one of the five measured), (data/calibration.json, read with `include_str!`; `serde_json` from the workspace table, no new dependency) were measured in a scratch program on form3d-bodies 0.3.0's default bodies: five form3d-view renders each (front, yaw plus and minus 0.35 rad, pitch plus and minus 0.17 rad, the head at 0.75 m, 35 degrees), rounded to 0.01 mm; the offsets mirror across the midline to about a millimetre, and the scatter is 0.1 to 1.2 mm on MPFB2 and 0.26 to 1.4 mm on MHR. After: a self-render fit moves the largest vertex 0.45 mm (MPFB2, 1.41 to 1.20 px) and 1.67 mm (MHR, 2.22 to 1.82 px) front on, 0.92 and 1.95 mm at a yaw of 0.2 rad, 0.76 and 2.79 mm at -0.3 rad (before: 6 to 9 mm and 17 to 20 mm). A face sculpted along the six components that move the markers most and rendered the same way: MHR's face error (RMS over the head) 9.80 mm unfitted, 11.87 mm after the uncorrected fit, 9.25 mm after the calibrated one; MPFB2 14.15, 14.40 and 14.02 mm. Twenty 2D markers recover little of a face, with or without the correction; what changed is that the fit no longer invents a face. Renders: shots5/engine/S-formcharacter-005-before-mpfb2.png, -before-mhr-lod1.png, -after-mpfb2.png and -after-mhr-lod1.png (the rendered base left, the fit right). A shape far from the default keeps the default's offsets (they describe the detector's habits, which change slowly with the face); an app with another base or detector measures its own with `measure`. Patents: a search (21 December 2026) for correcting a landmark detector's bias against a morphable model's own renders found academic fitting work (fixed landmark correspondences in multiresolution morphable model fitting) and no claims; nothing here deforms a surface beyond the existing marker solve.

### the marker table
- refers-to: src/fit.rs :: MARKERS
- kind: decision
- logged: v0.12.0 · 2026-12-20

frg-facesolve finds its markers on each body by rules (turning points of the midline profile; frontmost or outermost points in boxes at fixed fractions of the face width). The same rules run on MediaPipe's canonical face mesh (Apache-2.0, in its repository at v0.10.21) picked the landmark that stands for each marker: forehead 9, bridge 168, nose tip 4, nose base 164, upper lip 0, mouth line the mean of 13 and 14, lower lip 16, chin 199, eyes the mean of the lids (386 and 374, 159 and 145), brows 334 and 105, cheeks 347 and 118, nostrils 327 and 98, mouth corners 291 and 61, jaw 397 and 172; mirrored pairs were checked to be each other's reflection on the canonical mesh. The canonical mesh's x is the subject's left, like the bodies'. The head top and ears have no landmark and stay out.

### the camera
- refers-to: src/fit.rs :: Camera
- kind: decision
- logged: v0.12.0 · 2026-12-20

A pinhole looking down minus z with image y down, from a vertical field of view or a 35 mm equivalent focal length (43.27 mm full-frame diagonal), since photographs rarely carry calibration and the EXIF focal length is what an app has. A wrong focal length mostly changes how deep the face sits; the marker moves are taken in the plane facing the camera, so they change little.

### the pose fit refuses a head behind the camera (P-027)
- refers-to: src/fit.rs :: fit_pose
- kind: fix
- logged: v0.15.0 · 2026-12-21

`fit_pose` returned whatever pose Levenberg-Marquardt stopped at, so a mismatched set of landmarks could place the head behind the camera or at an infinite depth and the photo fit carried on. It now refuses, with a message the app can show, a pose whose error is not finite or whose posed landmark centroid is not in front of the camera (z below 0 in the camera frame, the side `Camera::ray` looks to). A good fit is unchanged. The registration of points in a plane is frg-tissue's `similarity_checked`.

### the pose fit
- refers-to: src/fit.rs :: fit_pose
- kind: decision
- logged: v0.12.0 · 2026-12-20

Levenberg-Marquardt on a rotation vector (applied on the left of the current rotation) and a translation, with forward-difference derivatives, started facing the camera at the depth the 3D and 2D spreads give and placed on the ray through the points' 2D centre; 60 iterations at most, a step is kept only if it lowers the error. The head keeps its size; distance absorbs scale.

### marker moves; the loop
- refers-to: src/fit.rs :: marker_moves, fit_face
- kind: decision
- logged: v0.12.0 · 2026-12-20

A photograph gives no depth, so each marker moves only within the plane through it that faces the camera: the ray through its observed pixel meets that plane, and the point taken back into the head frame minus the marker is the move. `fit_face` runs pose, moves, frg-facesolve's `MarkerSolve` (every observed marker dragged, none pinned, its default regulariser), new marker positions, pose again, three rounds. Measured on the test photograph with a 50 mm lens: MPFB2 reprojection error 3.6 px before, 1.0 px after; MHR 4.9 px before, 3.5 px after, with many identity components at their limit of 3, because MHR's identity is global (body, face and hands in one basis; frg-facesolve's log has the same finding). The photograph should be a neutral expression: a smile moves the mouth corners into the identity.

## src/lips.rs

### the lip model fit is frg-mouth's
- refers-to: src/lips.rs :: lip_fit, project; ../frg-mouth/src/contour.rs :: LipContour::fit
- kind: decision
- logged: v0.12.0 · 2026-12-20

The join with the mouth lane, made on the integration branch with frg-mouth 0.9.0 under this crate: both lanes had a lip contour from a trace, and the parametric fit belongs to one place. `lip_fit` takes the photo trace (and, optionally, the opening) onto the same frontal plane as `lip_contour` (the shared projection is now `project`), moves it into frg-mouth's lip frame (millimetres, body axes; the head frame's x is the subject's left, as frg-mouth's is) about the origin the caller gives (the lip frame's origin, so the fitted contour maps the lip strips through `Placement`), and calls `frg_mouth::LipContour::fit`, which owns the eleven-number model, its ranges and its damped Gauss-Newton. No second fit is written here. `lip_contour` stays: it is not a model fit but the borders and heights `lip_moves` turns into frg-facesolve marker moves. New dependency: the workspace's own `frg-mouth`. cargo also re-sorted three `Cargo.lock` entries (frg-groom, frg-hairsim, frg-layers) that an earlier merge had left out of name order; the content is unchanged.

### the contour and its moves
- refers-to: src/lips.rs :: lip_contour, lip_moves
- kind: decision
- logged: v0.12.0 · 2026-12-20

The user (or the landmarks' outer lip ring) traces the lips' outer edge; every point goes onto the plane through the mouth marker facing forward from the head (not the camera, so a turned head still gives frontal proportions), the leftmost and rightmost points are the corners, the trace splits there, and the chain with the higher mean is the upper border. Each border is resampled by arc length. Heights are measured from the corner chord; the cupid's bow depth is the upper border's height a third of the way to each corner minus its height in the middle. Moves: corners to the corners, the upper and lower lip markers vertically to the borders at their own x. On the test photograph (a smile) the contour gives 63 mm width, 1.5 mm upper and 20.6 mm lower height from the raised corner line, bow 1.1 mm, the same on both bodies. The mouth lane's `frg-mouth` makes the lip textures; this gives it, and frg-facesolve, the shape.

## src/gnm.rs

### MediaPipe's landmarks measured on GNM (review G-M3)
- refers-to: src/gnm.rs :: GnmLandmarkMap, gnm_mediapipe, GnmMatches, gnm_mediapipe_markers, GnmFitOptions::mediapipe, GnmView; src/landmark.rs :: Landmarks::model; data/gnm-mediapipe.json
- kind: fix
- logged: v0.17.0 · 2026-12-21

`gnm_mediapipe` put the mean pixel of MediaPipe's points for each of our 20 markers on GNM's own marker vertex, two definitions of a marker that sit millimetres apart, and had only been tried on synthetic landmarks. On renders of GNM heads through the real detector it was far worse than doing nothing: the face came out 6.4 mm from the truth where GNM's mean face is 2.9, every fit ran into the adult range's edge, and the pictures show one heavy-browed face for everyone.

On GNM the gap can be closed better than with offsets, because the topology is fixed: `GnmLandmarkMap::measure` casts the ray through each of the 468 landmarks' pixels onto the head that was drawn, carries the point it meets to the same place on GNM's template, and averages those over the views. The shipped map is from 48 renders (32 sampler identities, 16 random ones, half with a sampled expression at 0.8, yaw to 0.5 rad, pitch to 0.22, field of view 20 to 50 degrees, six skin tones, random lights): the 312 landmarks that meet the skin in at least 80 percent of the views and stray under 5 mm, median 3.2 mm (a 3 mm limit keeps 129 and fits about as well). MediaPipe's errors are millimetres on the face, not a pixel, so the priors had to grow: `GnmFitOptions::mediapipe` sets them to 0.001 and 0.002 of the face region's squared width, chosen among eight pairs on the same 48 renders. `gnm_mediapipe` returns the pairs with those options.

Held out: 24 renders of other identities, expressions, cameras and lights, rendered after everything above was fixed (RMS over GNM's `hockey_mask`, rigid alignment, millimetres). The face as shown, expression included: old route 6.90, now 3.21, mean face 3.64; with the size freed (a single picture barely gives it) 6.47, 2.55 and 3.14. Identity alone: 6.39, 2.84 and 2.85, size freed 5.98, 2.23 and 2.35. Head turn error 7.3 degrees, now 4.1. A second set of 30 agrees. So the route now reads the expression and the head's pose and no longer harms the face, and it recovers only a little of the person: an app should offer it as a starting point, not a likeness. The 68-point route with a pixel-good detector stays the better one. No photograph of a person with known GNM parameters exists to test on. Renders: shots5/gnm/photofit-heldout-after-review.png (six faces: drawn, old route, new route, mean face).

The map names the GNM version and the landmark model's digest it was measured with. With another of either, `gnm_mediapipe` falls back to the old markers (with the wider priors, which alone keep them near the mean face: 2.87 mm identity) and `fallback` says why. `measure` makes a map for another detector.

### the adult range in the fit
- refers-to: src/gnm.rs :: fit_gnm, GnmFit::held_adult; ../frg-gnm/src/adult.rs
- kind: decision
- logged: v0.17.0 · 2026-12-21

A photograph of a child must not become a child's head. `fit_gnm` passes the identity through frg-gnm's `adult_identity` before the first step and after every one (the pose is then fitted to the face that is left), so what it returns always evaluates; `held_adult` tells the app that it was held. A point naming a vertex GNM does not have is an error.

### fitting GNM's identity and expression to landmarks
- refers-to: src/gnm.rs :: fit_gnm, GnmFitOptions, gnm_landmarks68, gnm_mediapipe; ../frg-gnm
- kind: decision
- logged: v0.17.0 · 2026-12-21

On MHR and MPFB2 the photo fit drags frg-facesolve's markers through `MarkerSolve`, identity only. GNM is a linear model with unit-variance coefficients, so it is fitted directly, the classic way for a morphable model: points on GNM's surface (barycentric, like its landmarks) and their pixels; rounds of `fit_pose` (unchanged) and one Gauss-Newton step on the coefficients through the pinhole projection, with a ridge prior that pulls each coefficient toward 0 by its weight in pixels squared (identity 4, expression 8 by default; tried 0.25 to 20 on the synthetic case below: weaker priors fit the pixels better and the shape worse, stronger ones the reverse), over the first 80 head identity components and every expression component. GNM's neck and head joints stay at rest; the head pose carries the head, as `HeadPose` does for the bodies. Correspondences: `gnm_landmarks68` for any 68-point detector (GNM's own head_sparse_68 definitions), `gnm_mediapipe` for frg-photofit's MediaPipe landmarks (first through `MARKERS` on GNM's own marker vertices, now `gnm_mediapipe_markers`; the entry above replaced it).

Checked on a synthetic photograph, since no labelled photograph with known GNM parameters exists: a sampled identity (female, black, seed 5) with a sampled happy expression at 0.6, turned 20 degrees and pitched 4.6 at 0.85 m before a 30 degree, 1024 pixel camera, its 68 landmarks projected with 0.5 px noise. From the mean face, in 0.6 s: reprojection 8.43 px before, 0.82 px after; pose within 1.4 degrees and 3.6 mm; in the head's own frame the landmarks are 1.41 mm rms from the truth (3.86 mm for the mean face) and the front of the face 1.51 mm rms (3.34 mm). Depth along the camera axis is the weak direction a single view leaves, which is why camera-frame errors stay near 6 mm. Rendered truth, fit and mean face side by side (`/home/claude/shots5/gnm/photofit_truth_fit_mean.png`). Additive (law 7): `fit_face` and the marker path are unchanged; frg-photofit now depends on frg-gnm.

## what is not there yet

- refers-to: crates/frg-photofit
- kind: todo
- logged: v0.12.0 · 2026-12-20

Several photographs at once (front and profile would give depth), the iris and blendshape models of the newer task bundle, an expression-neutralising step for smiling photographs, and skin colour sampling for the look lane (the landmarks give the regions to sample).
