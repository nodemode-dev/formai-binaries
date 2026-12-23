# HASHOUT_LOG · frg-layers

Living context log for `form3d/crates/frg-layers/`. In-code comments stay near zero; the reasons, the choices and the todos live here, anchored to the file and symbol. Newest entry first within each heading.

## Table of contents

- the crate · why a new crate, its name and version; behaviour sources; no new dependency
- src/segment.rs · segments from roles and skin weights; axes
- src/body.rs, src/stack.rs · joint moves through evaluate_layered; bind space through evaluate_with; the fixed order; millimetres at the pinned height; keep_height
- src/proportions.rs · scales with carry; joint moves the skeleton does not take yet; landmarks
- src/contour.rs · the 2 cm cubic profile
- src/relief.rs · arm sections, shin, back, foot: shapes and constants
- src/patch.rs · material coordinates; the apex; the dome and its direction
- src/crease.rs · patent check; the method; the plane; only what the pose adds; measured
- src/record.rs · the F3LAYR record
- what is not there yet

## the crate

### why a new crate, its name and version
- refers-to: crates/frg-layers/Cargo.toml; Cargo.toml :: workspace.dependencies.frg-layers
- kind: decision
- logged: v0.6.0 · 2026-12-20

The round plan (PLAN_full_scope.md section 3 and 5.1) puts the edit layers and crease clearance in a new crate, `frg-layers`, for form3d 0.6.0. Like frg-body, frg-measure and frg-facesolve it is form3d's own and starts at the pack version it first ships in (0.6.0). Its dependencies are the workspace's (frg-body, glam, serde, serde_json): no new crate, no licence row. It does no I/O, uses no threads or clock, and builds for `wasm32-unknown-unknown` (law 4). `#![forbid(unsafe_code)]`.

### behaviour sources
- refers-to: crates/frg-layers/src/*
- kind: rationale
- logged: v0.6.0 · 2026-12-20

Behaviour is from the clean-room spec section 1.3 (the edit layers: proportions as percent scales and millimetre landmark shifts, contours as cubic profiles at 2 cm, breasts and glutes as patch displacement in material coordinates, shin relief, back surface, foot profile, arm section with independent width and depth per segment, all in bind space and surviving posing) on our own bases, MHR and MPFB2. The segment model, the shapes of every layer, the constants and the record format are ours, tuned on renders of both default bodies and an MPFB2 female shape; no Creator or MetaHuman data, region masks or landmarks are used.

## src/segment.rs

### segments from roles and skin weights
- refers-to: src/segment.rs :: Segment, Segments::new, Segment::root
- kind: decision
- logged: v0.6.0 · 2026-12-20

Nineteen segments (pelvis, abdomen, chest, neck, head, and per side clavicle, upper arm, forearm, hand, thigh, shin, foot) are rooted at the joints the F3BODY roles name, so one table serves both bases. The spine role splits at its middle: abdomen from its first joint, chest from the middle one (MHR c_spine2, MPFB2 spine_02). Every other joint belongs to the segment of its nearest rooted ancestor, so MHR's twist joints fall into their limb. A vertex's membership in a segment is the sum of its skin weights on that segment's joints, so edits blend across joints exactly as the skin does and a vertex skinned to the joint above the pelvis (MHR body_world) is untouched. Measured: MHR's neck skin is weighted mostly to its neck twist joints and the head, so its neck segment has no vertex at membership 0.5 or more; it still deforms through partial membership.

### axes
- refers-to: src/segment.rs :: Segments::axes, Axis::new, Axis::closest
- kind: decision
- logged: v0.6.0 · 2026-12-20

An axis runs from a segment's root joint to the next segment's root; the pelvis runs from the middle of the two hips to the abdomen root. Hands, feet and the head have no next joint, so they end at the furthest strong-member vertex along the direction to the toe joint (feet), the highest crown vertex (head) or the member centroid (hands). Across the axis, `front` is the body's +Z with the axial part removed (-Y, then +X, when the axis lies along Z), `width` is axis cross front, and `outer` is width turned away from the midline on a sided segment. `closest` is the clamped closest-points of two segments (the standard segment-segment distance), used by crease clearance.

## src/body.rs, src/stack.rs

### joint moves through evaluate_layered
- refers-to: src/stack.rs :: Layers::evaluate; ../frg-body/src/eval.rs :: evaluate_layered
- kind: decision
- logged: v0.6.0 · 2026-12-20

The join the entry "joint moves the skeleton does not take yet" asked for, made on the integration branch once frg-body 0.5.0 was under this crate: `Layers::evaluate` hands `Applied::offsets` and `Applied::joints` to `BodyModel::evaluate_layered`, for the posed body and for the rest body crease clearance compares against, so a lengthened or widened segment bends at its moved pivot. `Layers::apply` is unchanged, and `Applied::offsets` still work alone with `evaluate_with` for a caller that wants the old skeleton. One consequence comes from frg-body: `evaluate_layered` measures the height pin on the layered body, so with a height in the options a lengthening layer no longer makes the body taller than the pin; the whole body is scaled to the pinned height instead, and `keep_height` changes nothing visible under a pin (it still matters with no height in the options). Whether an app wants a proportion edit to grow the pinned figure is the owner's call; the entry "keep_height" describes the behaviour before this join.

### bind space through evaluate_with
- refers-to: src/stack.rs :: Layers::apply, Layers::evaluate, Applied
- kind: decision
- logged: v0.6.0 · 2026-12-20

Every layer edits the shaped rest mesh (`BodyModel::rest`, the space `evaluate_with` adds its offsets in) and the result is one offset per mesh vertex, handed to `BodyModel::evaluate_with`, which poses it with the body through the correctives and skinning. Layers are parameters, not baked positions: they are evaluated again on each shape, against that shape's own axes, normals and apexes, so they survive re-shaping as well as posing. The default `Layers` changes nothing: measured offsets and joint moves are exactly 0 on both bases.

### the fixed order
- refers-to: src/stack.rs :: ORDER
- kind: decision
- logged: v0.6.0 · 2026-12-20

Proportions, contours, arm section, shin relief, back surface, foot profile, breasts, glutes. Proportions go first because they move the joints every later axis is measured from; the section layers follow on the scaled limbs; the surface reliefs read normals of the body so far; the patches go last because they find their apex on the finished surface. Axes and normals are recomputed between layers only when the one before moved something.

### millimetres at the pinned height
- refers-to: src/body.rs :: Body::new
- kind: decision
- logged: v0.6.0 · 2026-12-20

A layer's millimetres are millimetres on the finished body: frg-body pins the height by scaling the standing rest body, so a millimetre is 0.001 / (height over the standing body's floor-to-crown extent) model units, measured the way frg-body measures it (`rest_standing`, `crown`). With no height in the options it is the model's own metres per unit. `Applied::units_per_mm` reports it.

### keep_height
- refers-to: src/stack.rs :: keep_height
- kind: decision
- logged: v0.6.0 · 2026-12-20

frg-body measures its height pin on the body without offsets, so a layer that lengthens a leg makes the finished body taller than the pinned height (110 % on one thigh: 1720 to 1760.5 mm on MPFB2). `keep_height` scales the edited rest body and the joint moves uniformly about the middle of its floor back to the unedited floor-to-crown extent (measured 1719.9999 mm after, against 1720). Off by default, so a proportion edit shows as the length it says.

## src/proportions.rs

### scales with carry
- refers-to: src/proportions.rs :: field, Proportions::scale
- kind: decision
- logged: v0.6.0 · 2026-12-20

Each segment's scale is a field: along the axis, distance from the root times (length - 1), constant past the end; across it, the width and depth components times (width - 1) and (depth - 1). A segment's carry is its parent's carry plus the parent's field at this segment's root joint, so a longer thigh moves the shin and foot rigidly, a wider pelvis moves the hips apart and carries the legs, a wider chest moves the clavicles. A vertex moves by the membership-weighted sum of each segment's field plus carry. Measured: thigh_l at 110 % moves the left knee and ankle joints by exactly 10 % of the thigh (40.89 mm on MPFB2, 41.81 mm on MHR) and the right knee by 0. Ranges: length 70 to 140 %, width and depth 50 to 200 %.

### joint moves the skeleton does not take yet
- refers-to: src/stack.rs :: Applied::joints; ../frg-body/src/eval.rs :: evaluate_with
- kind: todo
- logged: v0.6.0 · 2026-12-20

`evaluate_with` adds offsets to the skinned mesh and leaves the skeleton where the unsculpted shape puts it (frg-body's documented contract), and this lane may change frg-body only through that call. So a length or width change moves the skin but not the pivots: posed, a 110 % thigh bends at the old knee height, 4 cm above the new knee. Width, depth, contours and every other layer leave joints where they are and are exact. The crate therefore reports `Applied::joints`, the rest-space move of every joint (the same field and carry evaluated at the joint), and the join is for frg-body to take joint offsets beside vertex offsets (the inverse binds and rest locals from the moved joints) so lengths pose exactly. Recorded for the integrator.

### landmarks
- refers-to: src/proportions.rs :: Landmark, Proportions::shift
- kind: decision
- logged: v0.6.0 · 2026-12-20

A landmark is a segment's root joint (hip, knee, ankle, shoulder, elbow, wrist, neck base, skull base) or, with `end`, its distal end (crown, finger tip, toe tip), so landmarks need no vertex lists and exist on every base. The shift is millimetres in the body frame (plus or minus 80 per axis) with a (1 - d^2)^3 falloff over `radius_mm` (20 to 300, default 90), masked to the segments that meet there (the segment and its parent, or its children at an end) so a hip shift does not drag a hanging hand. Joints of those segments inside the radius move with the same falloff.

## src/contour.rs

### the 2 cm cubic profile
- refers-to: src/contour.rs :: profile, Contour::apply
- kind: decision
- logged: v0.6.0 · 2026-12-20

Samples sit every 20 mm (at the pinned height) from the segment's root along its axis, at most 64 per contour, each within plus or minus 60 mm. Between samples a uniform Catmull-Rom cubic, with phantom zero samples one step before the first and after the last, so the profile passes through every sample, is C1, and fades to nothing within one step of each end instead of cutting off. The offset pushes along the unit direction from the axis; `facing` narrows it to a ((1 + cos) / 2)^2 lobe round front, back, outer or inner (on a midline segment outer and inner mean both sides, by the width direction).

## src/relief.rs

### arm sections, shin, back, foot: shapes and constants
- refers-to: src/relief.rs :: ArmSection, ShinRelief, BackSurface, FootProfile
- kind: decision
- logged: v0.6.0 · 2026-12-20

Arm section: width and depth percent (50 to 200) per upper arm and forearm, about the segment's own oblique axis, eased to half strength over the first and last 15 % so the elbow and the ends stay continuous with membership doing the rest. Shin: the tibial crest is a narrow lobe (power 16) turned 0.35 rad from the front toward the inner side, over 15 to 85 % of the shin; the calf is a bell (half width 30 % of the shin) at `calf_height` (0.1 to 0.7, default 0.3 below the knee) on two lobes at the back turned 0.6 rad inward and outward, mixed by `calf_balance`. Back: on torso skin whose normal faces back, the spine groove (a Gaussian 16 % of the shoulder half-span wide, from pelvis to neck), erector ridges (at 20 % of the half-span, lumbar and lower thoracic), the lumbar hollow (a bell at the middle of the abdomen axis) and the shoulder blades (bells at 45 % of the half-span, halfway from the chest root to the neck); positive values make each more pronounced. Foot: in a frame from heel to toe tip on the floor, the arch lifts the low medial sole round 45 % of the length, the instep raises upward-facing skin round 55 %, and the width scales about the foot's line from the heel value to the ball value between 25 and 70 % of the length, below the ankle only. Every constant was set by eye on renders of both default bodies and an MPFB2 female shape. Measured symmetry with symmetric settings: MHR mirror mismatch at most 0.03 mm across every layer stacked; MPFB2 up to 1.4 mm on the shin, which is its own skin weights (left and right shin memberships differ by up to 0.26 on mirrored vertices; its joints mirror exactly).

## src/patch.rs

### material coordinates
- refers-to: src/patch.rs :: Material
- kind: decision
- logged: v0.6.0 · 2026-12-20

Material coordinates are each vertex's position on the model's default body (`BodyModel::rest` of the default shape) in millimetres, with the normal there. They belong to the skin, not to the shape, so a patch's falloff covers the same skin on every shape. The midline is the middle of the default body's hips; an earlier mean of all x was a fraction of a millimetre off on MHR, which let one side's patch reach the midline vertices alone (5.7 mm mirror mismatch); with the hips' midline and a 15 mm smoothstep across it each side gives the midline half, measured mismatch 0.000 mm.

### the apex
- refers-to: src/patch.rs :: apex
- kind: decision
- logged: v0.6.0 · 2026-12-20

The centre is found on the current shape, so it follows a reshaped body, then expressed in material coordinates. Breast: chest-member, front-facing skin between 7 and 19 % of stature below the shoulder joints and 20 to 90 % of the shoulder half-span out; glute: pelvis, abdomen and thigh skin facing back between 35 % of the thigh below the hip and the abdomen root. The apex is the weighted mean of candidates within 4 mm of the frontmost (or backmost), not one vertex, because near-ties picked different, non-mirrored vertices on each side. An earlier band from the chest root put MHR's default breast centre on the belly, which is the frontmost chest-region skin of that body.

### the dome and its direction
- refers-to: src/patch.rs :: apply
- kind: decision
- logged: v0.6.0 · 2026-12-20

Falloff (1 - r^2)^3 over the patch radius (default 85 mm breast, 115 mm glute, 30 to 200), the radius stretched above the centre and shrunk below by 0.35 times `upper_pole`. Projection uses its square root, (1 - r^2)^1.5, still flat at the edge but rounder in the middle, and pushes along each vertex normal steered 75 % toward the patch's mean normal; pushing along each normal alone made a cone on an already curved breast. Lift is +Y, spread is away from the midline, and `fold_mm` deepens a band 0.9 radius below the centre along the normal. Breasts weight chest, abdomen and clavicle skin facing front on the default body; glutes weight pelvis, abdomen and that side's thigh skin facing back.

## src/crease.rs

### contact by skin overlap at sampled stations, capped moves (P-011)
- refers-to: src/crease.rs :: plane, Plane, to_axis, near_axis, Crease::clear, Contact::depth_mm, Contact::rest_depth_mm
- kind: fix
- logged: v0.15.0 · 2026-12-21

Round 4's replay (unit stance-clearance-pass) measured moves of up to 62.8 mm at the thighs and 43.7 mm at the armpits of MHR in the relaxed stance, and a thigh move that shrank as the thighs were pulled together. Root cause: the plane sat at the closest points of the two bone axes, which for a hanging arm beside the torso (nearly parallel axes) and for the two thighs (closest at the hip joints, where no skin meets) is not where the surfaces are, and it was placed by a share of the two sides' reach, so whole bands of skin read as tens of millimetres across it; nothing bounded a move. A probe also showed that the replay's "extra adduction" deltas barely moved the knees (the joint limits clamp them), so the 63 mm were plane artefacts on a nearly unchanged pose. Now: along each side's axis we sample seven stations (thighs 10 to 80 %, upper arm 10 to 90 % of the length), take the normal across the first axis toward the other, and measure the inner skin of side A (10th percentile along the normal of its strong members within 10 % of the axis length) and the outer skin of side B (90th percentile); their difference is the overlap, negative for a gap. The station with the largest overlap gives the plane, half way between the two skins. Nothing moves unless the pose adds overlap beyond the rest body's (`added = depth - max(rest depth, 0)`); each move is the old ramp toward the margin, capped at half the added overlap plus the margin and never above 30 mm, and only skin within the other side's thickness plus the cap of the other side's axis moves (eased over 20 mm), so the crotch and the back are left alone. `Contact` reports both overlaps (`depth_mm`, `rest_depth_mm`; new fields, additive). Replay, the six round 4 runs: largest move 62.8 mm before, 9.7 mm after; 2 of 12 before, 12 of 12 after within the cap. Relaxed: thighs 0 vertices (they do not touch), each armpit about 195 vertices by up to 6.5 mm where the arm meets the hip (overlap 1 mm). With joint limits off, pushing the upper arm into the torso by 15 and 30 degrees about its y axis grows the overlap to 51 and 100 mm and the move to the 30 mm cap; turning it away gives 0. Renders: /home/claude/shots5/engine/P-011-0.png (relaxed, off left, on right) and P-011-1.png (arm turned 15 degrees behind): no tear or fold at the edge of the moved skin (the dot between the thighs in P-011-1 is the left hand's fingers, present with clearance off too).

Patent check, 21 December 2026 (EST): searched again (WebSearch) for skin self-contact methods near this one (contact plane between limbs, penetration depth, moves along the normal); nothing new beyond the patents in the entry below. The changes keep every difference recorded there: no collider object whose shape the skin follows, no inflated boundary or ray from a bone, no secondary deformation, no volume step, no smoothing; still a displacement added after skinning, so law 9 is not engaged.

### patent check
- refers-to: src/crease.rs; PLAN_full_scope.md section 6; form3d CLAUDE.md law 9
- kind: decision
- logged: v0.6.0 · 2026-12-20

Searched Google Patents and the USPTO on 20 December 2026 (EST) for granted claims on skin contact and collision deformation of characters before writing this. Found, with what each claims and how this method differs:
- US 8,154,544 B1, Pixar, "User specified contact deformations for computer graphics", priority 2007-08-03, Google's anticipated expiry 2031-01-05 (in force). Both independent claims need a primary deformation of the intersecting part that roughly follows the collider's shape and a received secondary deformation specification applied to a second portion of the object (claim 22: at locations derived from two collision points, on skin not in contact); claim 1 also has the positions interpolated between control knots. Here: no secondary deformation, bulge or response specification of any kind, only skin that has crossed the plane moves; there is no collider object whose shape is followed, the plane is computed from two bone axes per pose; nothing is keyed or interpolated between knots.
- US 10,803,660, "Real-time collision deformation", priority 2018-06-29 (in force; the assignee is not on the copy read). All independent claims need an inflated outer boundary of a collision object and a ray from an internal element such as a bone to the vertex's reference position, intersected with that boundary to set the deformed position. Here: no collision object or inflated surface and no ray; the move is along the one plane normal, by a ramp of the signed distance.
- US 7,545,379 B2, DreamWorks Animation, filed 2005-10-28, Google's anticipated expiry 2026-08-10. Claims move intersecting points, then pump volume back from polygon areas and distances to a centre, then smooth the region, per key frame. Here: no volume preservation and no smoothing step.
- US 7,307,633 B2, Pixar, expired 2023-10-24: precomputed skin impulse responses and a subset of collision points. Not used.
Published sources the method stands on: contact at creases as a skinning problem (Vaillant, Barthe, Guennebaud, Cani, Rohmer, Wyvill, Gourmel, Paulin, "Implicit Skinning: Real-Time Skin Deformation with Contact Modeling", ACM TOG 32(4), SIGGRAPH 2013), closest points of two segments (the standard clamped segment-segment distance), and a C1 quadratic-then-linear penalty ramp. Nothing here touches skinning: the clearance is a displacement added to the skinned positions after frg-body's evaluation; no LBS, dual quaternion or delta mush code is added or changed, so law 9 is not engaged. This is an engineering record, not legal clearance.

### the method
- refers-to: src/crease.rs :: Crease::clear, ramp, Clearance::apply
- kind: decision
- logged: v0.6.0 · 2026-12-20

Three creases: the thighs (left thigh skin against right thigh skin), and each armpit (that upper arm's skin against abdomen and chest skin). For each, a plane between the two sides in the pose; every vertex of either side with signed distance s on its own side of the plane moves along the plane normal toward its side by ramp(T - s), where T = min(margin, s at rest) and ramp is 0 below 0, x^2 / 2b up to the band b, and x - b/2 beyond; the move is scaled by the vertex's membership in its side, by a window that keeps it to skin lying beside the other side's axis (its parameter on that axis in 0 to 1, eased over 0.15), and by the crease's strength. Defaults: margin 6 mm (0 to 30), band 4 mm (1 to 30), strengths 1. Normals are recomputed after.

### the plane
- refers-to: src/crease.rs :: plane, quantile
- kind: decision
- logged: v0.6.0 · 2026-12-20

The plane's normal joins the closest points of the two axes (thigh to thigh; upper arm to the torso line from the abdomen root to the neck). It sits between them in proportion to how far each side's skin reaches toward the other near those points (the 90th percentile of the strong members within 20 % of the axis length), so a thick torso and a thin arm meet where their surfaces would, not at the midpoint of the bones.

### only what the pose adds
- refers-to: src/crease.rs :: Crease::clear; src/stack.rs :: Layers::evaluate
- kind: decision
- logged: v0.6.0 · 2026-12-20

Heavy bodies touch at the inner thighs at rest, and the rest body is the shape the user made. So each vertex's limit is the lesser of the margin and where it sat against the rest plane of the same body (same shape and layers, bind pose); only crossing the pose adds is cleared and the rest body comes back exactly (measured: 0 vertices moved in the bind pose on both bases). `Layers::evaluate` builds that rest evaluation itself when a crease is given.

### measured
- refers-to: src/crease.rs
- kind: rationale
- logged: v0.6.0 · 2026-12-20

At 1.72 m, counting skin at membership 0.9 or more that lies beside the other side and across the plane: MHR relaxed, 58 vertices up to 38.8 mm deep at the left armpit, after 0 (largest move 42.8 mm); MHR contrapposto thighs, 5 up to 10.8 mm, after 0; MHR stride right armpit 75 up to 49.6 mm, after 3 up to 0.4 mm; MPFB2 relaxed armpits 18 up to 13.7 mm, after 0; MPFB2 squat armpits 14 up to 17.3 mm, after 0. Renders of both bases in relaxed, contrapposto and squat showed no tear or fold at the edge of the moved skin.

## src/record.rs

### the F3LAYR record
- refers-to: src/record.rs :: Record, header, name, MAGIC, FORMAT
- kind: decision
- logged: v0.6.0 · 2026-12-20

Every layer, the whole stack and the crease settings serialise to bytes and back: `F3LAYR`, format u16 (1), a tag naming the record (0 stack, 1 proportions, 2 contours, 3 arm section, 4 shin relief, 5 back surface, 6 foot profile, 7 breasts, 8 glutes, 9 crease clearance), a zero byte, the body's length u32, then the body as UTF-8 JSON, integers little endian. JSON because the layers are small parameter sets (the full sample stack is 1944 bytes), an app's project file can hold them as they are, and serde's defaults make the record tolerant both ways: a field a reader does not know is skipped and a field a record leaves out takes its neutral default, so a later version that adds a field stays format 1. A reader refuses another record's tag, a format above its own, a short or truncated record, and a value that is not a number; it clamps ranges at evaluation, not at reading, so a record keeps what the user set. Every record read back equals the original and writes the same bytes (checked for every record on both bases).

## what is not there yet

### todo
- refers-to: crates/frg-layers
- kind: todo
- logged: v0.6.0 · 2026-12-20

Joint offsets in frg-body so length scales pose at the new pivots (above). Per-layer masks painted by the user, and a mirror helper that copies one side's edits to the other by segment (`symmetric` sets both sides today). Soft-body breast and tissue dynamics are frg-tissue's (0.12.0).
