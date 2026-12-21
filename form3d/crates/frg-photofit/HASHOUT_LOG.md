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
```

## Table of contents

- the runtime · the licence choice: our own reader, no new dependency
- src/tflite.rs · what it runs; how it was checked
- src/detect.rs, src/landmark.rs · the decoding and the regions, from MediaPipe's published graph settings
- src/fit.rs · the marker table; the camera; the pose fit; marker moves; the loop
- src/lips.rs · the contour and its moves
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

## what is not there yet

- refers-to: crates/frg-photofit
- kind: todo
- logged: v0.12.0 · 2026-12-20

Several photographs at once (front and profile would give depth), the iris and blendshape models of the newer task bundle, an expression-neutralising step for smiling photographs, and skin colour sampling for the look lane (the landmarks give the regions to sample).
