# HASHOUT_LOG · frg-pose

Living context log for `crates/frg-pose`. The reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Newest entry first within each section.

## Table of contents

- why a new crate, and what it builds on
- the pose model: stance, deltas, limits, followers, placement
- stances by direction, and the library
- hinges: elbows and knees bend about their own axis
- the floor, the seat and the soles
- two-link IK and the view-plane clamp
- hip, chest and head drags
- mirroring
- joint limits: MHR's own, ours for MPFB2
- the base meshes: limits, and measuring any skinned mesh
- the abduction hint
- the joins with frg-body 0.5.0: the sliders' hint and layered bodies
- pose libraries: the pack's data, applying a pose, the faces
- patents and law 9
- what is not there yet

## why a new crate, and what it builds on
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-pose
- kind: decision
- logged: v0.7.0 · 2026-12-20

The full-scope plan puts posing in a new crate, `frg-pose`, for form3d 0.7.0 (clean-room spec 2.4). It is form3d's own and starts at the pack version it first ships in (0.7.0). Dependencies are the workspace's own (frg-body, glam, serde, serde_json): no new crate, no new licence row for code. `frg-body` is used through its public API only (`evaluate`, `role`, `influences_of`, `descends_from`, `crown`), with no change to it: a pose reaches frg-body as `Pose::rotations` (each joint's rotation relative to its rest rotation), and the placement is a translation of the evaluated result, which equals moving the root. `Skeleton::new` takes plain arrays so an app's own rig (FormRig's, a garment's) can pose without a frg-body model.

## the pose model: stance, deltas, limits, followers, placement
- refers-to: src/solve.rs :: PoseState, PoseState::solve, Solved, evaluate
- kind: decision
- logged: v0.7.0 · 2026-12-20

Spec 2.4's storage: per-joint local Euler deltas in degrees keyed by joint name, applied after a named stance that is scaled then offset (`StanceRef { amount, offset }`, number by number over `Values`). The Euler order is MHR's own parameter order (x applied first, then y, then z; glam `EulerRot::ZYX` with the angles reversed), so an MHR delta reads as MHR's own rotation channels. Order of a solve: stance on the rest rotations, the ground rule (floor or seat solve, part of the stance layer so a delta can still lift a foot), deltas, limits on the joints the deltas touch, twist followers, placement, then the hand-placed offset (metres, spec: applied after grounding). Interactive edits (IK, drags) never store rotations; they store the deltas that reproduce them (`PoseState::store`, delta = stance local inverse times new local), so a pose stays a small, readable, serialisable record (`to_bytes`, JSON with a `format` field, a newer format refused). `evaluate` runs frg-body with grounding off and moves the whole result by `root + placement`; for `Ground::Lowest` it first drops the lowest vertex to y = 0 and returns the placement it used in `Posed`, which the drags take, because a skeleton alone cannot know which vertex touches the floor when sitting or kneeling.

## stances by direction, and the library
- refers-to: src/stance.rs :: apply, Values, Stance, Library; data/stances.json
- kind: decision
- logged: v0.7.0 · 2026-12-20

A stance is numbers in the body's frame (Y up, Z forward, X to the body's left), not joint angles, so one library serves MHR (A-pose rest, prerotated joints) and MPFB2 (A-pose rest, world-aligned joints) and any skeleton with the roles: posture (pelvis, spine shared evenly over its joints, neck, head; each forward bend, bend to the left, turn to the left), then per side the clavicle (raise, forward), the arm and leg (abduction from hanging, forward flexion, elbow or knee bend, the bend plane turned toward the midline, inward roll), the hand (flex toward the palm, deviation toward the thumb, inward roll about the forearm, finger curl) and the foot (toes down, sole inward, toes inward, toe curl). `both` holds what the sides share and `left` and `right` add to it. A limb swings by the shortest arc from where it is to its direction, top-down. Hand roll goes on the joint between forearm and hand when there is one (MHR's `l_wrist_twist`), so MHR's forearm twist joints follow it instead of the skin wrapping at the wrist. The palm normal comes from the index and little finger bases (side-signed cross product), so finger curl and wrist flexion go toward the palm on either base. With `flat_feet` (standing, chair) the feet keep their rest orientation turned to the leg's heading; for floor sitting and kneeling they follow the shins. The library is ours, 24 stances tuned by eye on renders of both default bodies at 1.75 m: A-pose, T-pose, relaxed, attention, contrapposto, hands on hips, arms crossed, hands clasped in front, hands behind the back, the four walking keys (contact, down, passing, up), stride, seated on a chair (450 mm), seated on the floor, seated cross-legged, kneeling, kneeling on one knee, squat, reaching up, arms raised, waving, thinking. Mirrored versions come from `StanceRef::mirrored`, not from duplicate entries. Each stance's `ground` says how it meets the floor; `widen: false` (T-pose, arms raised) keeps the abduction hint off.

## hinges: elbows and knees bend about their own axis
- refers-to: src/skeleton.rs :: Skeleton::rest_hinge, hinge; src/stance.rs :: align_hinge
- kind: decision
- logged: v0.7.0 · 2026-12-20

The first library pass bent the forearm and shin by the shortest arc toward a bend direction turned toward the midline, which bends the elbow about an axis it does not have: MHR's knees are hinges about local z (its y is locked at zero) and the turned bends read as 147 degrees of hyperextension on MHR's elbow channel in hands on hips. Now each limb has a hinge in the lower joint's frame (the rest bend's normal where the rest limb bends more than 15 degrees, as MPFB2's elbows do at about 45; else the lower joint's own axis nearest to bone cross front for an elbow or bone cross back for a knee, which is MHR's z), and a stance rolls the upper bone about its own direction until the hinge is square to the wanted bend before the lower bone bends, so the bend plane comes from the shoulder's or hip's roll, as it does anatomically, and the arm's `twist` adds to its `plane`. The IK uses the hinge too for a limb that starts straight. Measured on MHR: the knee's locked y channel no longer moves in any library stance, and the largest elbow reading past MHR's range is the T-pose's fully straight arm (-35 degrees from MHR's bent rest elbow against its -28.65 limit), not a bend about the wrong axis.

## the floor, the seat and the soles

### skinned sole points and the foot lock (P-010)
- refers-to: src/skeleton.rs :: Skeleton::sole_skin, Skeleton::from_layered, Skeleton::sole_low; src/solve.rs :: foot_lock, FOOT_LOCK_M, plant
- kind: fix
- logged: v0.15.0 · 2026-12-21

Round 4's replay (unit two-link-ik-and-floor) reported the two soles up to 3.6 mm apart and up to 2.1 mm below the floor. Two findings. First, its measure (the lowest vertex within 15 cm of each ankle) missed the toes of a forward foot; measured instead on the vertices whose strongest influence is the foot or below it, the 0.14.0 gaps were 0.02 to 2.2 mm. Second, the root cause of what remained: each sole point rode its one strongest joint rigidly, while the mesh is linear-blend skinned, so a sole vertex shared between the foot and the ball (or the calf) went where the skeleton did not expect; without pose correctives the 0.14.0 mesh soles were 1.8 mm apart in contrapposto and 0.4 mm below the floor in stride. Now `from_body` keeps every rest vertex within 25 mm of each sole with its skin influences (`sole_skin`, a new field; `soles` is kept for callers), and `sole_low` blends them exactly as frg-body's skinning does (checked: every low vertex predicted to 0 mm against the evaluated mesh), and `plant` ends with `foot_lock`, which raises the lower leg's ankle by the gap, foot angle held, whenever the soles differ by 0.2 mm or more. Without correctives every standing stance now has both soles at 0.000 mm. With MHR's pose correctives on (the replay's setting) the network moves sole vertices by up to 2 mm after skinning, which the skeleton cannot see: stride -0.83 and 0.88 mm, walk_contact -0.72 and 1.33 mm, squat -2.07 and -0.84 mm. Replay: 8 of 13 before, 9 of 13 after, worst 3.6 mm before, 2.07 mm after. A corrective-aware sole needs frg-body to expose its corrective deltas for a pose (a join for the owner: it would double the cost of a floor solve on MHR). Textbook two-bone IK, no new method; the patent entry is unaffected.

### the floor solve
- refers-to: src/solve.rs :: plant, seat, drop, ankle_targets; src/skeleton.rs :: Skeleton::from_body, soles, sole_low, seat
- kind: decision
- logged: v0.7.0 · 2026-12-20

Spec 2.4's legs solver: two load-bearing chains against one floor plane, from fitted segment lengths, foot clearance and pelvis height. The root height is the one at which the straighter leg reaches the floor keeping its stance bend (the higher of the two legs' heights), capped where both can still reach at 0.999 of their lengths; then each leg is solved by two-link IK to its ankle target with the foot's angle held. The ankle target height is where the foot, at its current angle, touches the floor with its lowest sole point (`drop`), not a fixed ankle clearance: the first pass used the flat-foot clearance and walking keys sank 4 to 7.5 cm (a heel strike or a toe-off tilts the foot below its ankle). Sole points: up to 96 of the foot's vertices within 25 mm of the sole, lowest first, each kept in the frame of its strongest joint (so a toe vertex follows the toe), measured on the rest mesh by `from_body`; `Skeleton::new` uses a point under the ankle and one under the toe joint. After the deltas the lowest sole point goes back to y = 0. Measured on both default bodies at 1.75 m: two-foot standing stances within 0.1 mm of the floor except MHR's squat (2.1 mm below) and MPFB2's contrapposto (3.0 mm below), walking keys and stride 1 to 6 mm below it (the sampled points miss the exact lowest vertex of a strongly tilted foot). Seated: the hips sit the seat depth above the seat, where the seat depth is how far the buttocks and thighs reach behind the hip joints on the rest mesh (thigh and pelvis vertices in a band below the hips), which is how far below the hips they are once the thighs are level; MHR 14.0 cm, MPFB2 10.6 cm. The legs then reach for the floor and dangle if they cannot.

## two-link IK and the view-plane clamp
- refers-to: src/ik.rs :: two_link, clamp_reach, shared
- kind: decision
- logged: v0.7.0 · 2026-12-20

Analytic two-bone IK by the law of cosines. The bend plane is carried, not recomputed: its in-plane offset k (the middle joint's offset from the root-to-end line) is turned by the shortest arc from the old reach direction to the new one and squared to it, so dragging a hand around keeps the elbow where it was going; a straight limb bends about its hinge (elbows back, knees forward), and the anatomical pole only when there is no hinge. The upper bone turns by the rotation that maps its old (bone, plane normal) frame onto the new one, which carries its roll with the plane; the lower bone then turns by the shortest arc in that plane. Reach is clamped to 0.9999 of the chain's length; with a view plane the clamped target is on the circle where the plane through the target (facing the camera) cuts the reach sphere, so the hand slides along the circle instead of jumping toward or away from the camera. Measured: hand and foot targets met to 1e-7 m with limits off; a far target clamped onto the circle keeps the target's depth to 1e-7 m.

## hip, chest and head drags
- refers-to: src/solve.rs :: PoseState::drag_hips, drag_chest, drag_head; src/ik.rs :: shared
- kind: decision
- logged: v0.7.0 · 2026-12-20

Hip drag moves the rigid pelvis and re-solves both legs to their planted ankles with the feet held. On the floor rule the vertical part is not stored: the legs bend and the floor rule's re-grounding lowers the body by exactly that much; the horizontal part goes into the hand-placed offset so the feet stay where they are in the world. Seated or lying, all of it goes into the offset. Measured: pelvis moved by the asked delta to 1e-7 on MPFB2 and the feet stayed to 1e-7 m. Chest and head drags share one rotation over nearby joints, each turning about its own pivot by its share, six passes so the shared rotation converges: the chest over the spine evenly; the crown over the head 45 %, the neck 35 % and the top two spine joints 20 % (ours, by eye). Rotation cannot change the distance from the pivot, so a target off that sphere is met in direction only.

## mirroring

### live mirrored edits and the near Euler branch (P-008, P-009)
- refers-to: src/mirror.rs :: mirror_edit, mirror_delta; src/limits.rs :: to_degrees_near
- kind: fix
- logged: v0.15.0 · 2026-12-21

Round 4's replay (unit mirroring) found two causes. `mirror_delta` is a one-shot copy of a whole delta through rest frames, so an app that used it for live mirrored editing overwrote the partner's own offset (an arm already raised 5 degrees lost it) and ignored the current pose; and `to_degrees` returns the principal ZYX branch, so a mirrored 85 degree turn could come out as (170, -85, 170) and a slider jumped by half a turn. Added `mirror_edit`: the edit's change (new delta times the inverse of the old) is carried into world terms through the edited joint's frame before its delta, reflected, and applied on top of the partner's current delta through the partner's frame, and `to_degrees_near`, which picks between the two ZYX solutions (x, y, z) and (x + 180, 180 - y, z + 180), each angle unwrapped by whole turns, the one nearest a given value. `mirror_edit` answers on the branch nearest the partner's old delta; `mirror_delta` now answers on the branch nearest zero (same rotation, smaller numbers). Replay: 6 of 11 before, 9 of 11 after. Cases 5 and 6 still differ by up to 4 degrees on purpose: in the reference a stored offset is added to the joint's Euler channels (we checked the recorded numbers against that model to 1e-4 degrees), while our deltas compose as a rotation after the stance (`evaluate`), so the same numbers are a different rotation in a posed frame; `mirror_edit` is exact for our pose model. A pure name and math change, no new method; the patent entry below is unaffected.

### the rest-frame mirror
- refers-to: src/mirror.rs :: reflect, mirror_delta, PoseState::mirror
- kind: decision
- logged: v0.7.0 · 2026-12-20

Spec 2.4: a change in a joint's rotating frame is reflected across x by negating the quaternion's y and z. That is exact only for world-aligned frames, so the delta is first carried into world terms through its joint's rest world rotation, reflected, and carried back through the pair's rest world rotation; this holds for any pair whose rest frames are mirror images, whatever their local axes (MHR's prerotated joints included), and stays exact under a symmetric stance because the stance's accumulated rotations conjugate the same way on both sides. Swap mirrors the template (`mirrored`) and swaps the offset's sides; a copy (left to right, right to left) copies the offset's side values and zeroes sideways bends and turns, and makes centre joints symmetric (the x part of the world rotation kept); an asymmetric template stays as it is. Pairs are found by name (`l_`/`r_`, `_l`/`_r`, left/right). Measured: swapped pose against the reflected original 6e-6 m (MHR) and 8e-8 m (MPFB2); swapping twice returns the deltas to 1e-5 degrees.

## joint limits: MHR's own, ours for MPFB2
- refers-to: src/limits.rs :: Limits, Limits::builtin, from_table, clamp, follow, anatomical; data/mhr.json; data/mpfb.json
- kind: decision
- logged: v0.7.0 · 2026-12-20

MHR's rig carries per-model-parameter limits (`limit_min`, `limit_max`, `limit_parameter_index` in `rig.npz` of the MHR v1.2.2 release, Apache-2.0), which the form3d-bodies F3BODY file does not carry. `data/mhr.json` is derived from them once, outside the repository, by a converter that is not shipped: for each joint rotation channel (rows 3 to 5 of the joint's seven in `parameter_transform`) the range is the interval sum of coefficient times each driving parameter's range, converted to degrees; a channel driven by an unlimited parameter (the root) has no range. The same pass reads MHR's twist distribution: a `*_proc` joint driven by one parameter that also drives another joint's channel with coefficient 1 follows that joint's Euler angle on that axis with share = its coefficient (upper arm and thigh twist joints -1 to -0.25, forearm and shin twist joints 0.2 to 0.8, neck -1 and -0.5), which `Limits::follow` applies after the deltas, so MHR deforms as its own parameters would. It is MHR data in a new form, so its Apache-2.0 notice and change statement go into the notices (see the notes for the integrator). MHR's channels lock some axes at zero (knee y, foot y, clavicle x); those are MHR's choice and are kept. MPFB2 has no limits of its own; `data/mpfb.json` is ours, read as twist about the bone and two swings (exponential map, regular through 170-degree swings where a y-middle Euler order is not) in an anatomical frame per joint (x along the bone; y along the hinge for elbows and knees, else z toward the front, or up for a bone that points mostly forward), relative to rest (so MPFB2's elbows, bent about 45 degrees at rest, extend to -50 and flex to 110), left and centre rows only, the right side reflected (twist and front swing negated and swapped, the side swing kept, which follows from the reflection of each axis). Clamping applies only to joints the deltas touch, and each axis's range is widened to include the stance's own value, so a stance that goes past a limit is never snapped by a small edit and the library is not distorted by limits written for sliders. The IK writes deltas, so its result is clamped too; a clamped joint leaves the target short by what the limit removes.

### a centre joint's frame lies in the mid-plane
- refers-to: src/skeleton.rs :: Skeleton::next; src/limits.rs :: anatomical
- kind: fix
- logged: v0.17.0 · 2026-12-21

The independent review of 0.17.0 found why a mirrored pose missed its reflection. A swing range is read along the bone to `next`, the child with the largest subtree; after the top spine joint that was a clavicle (the two tie and beat the neck), so the frame leaned to one side and a chest turn at its limit was clamped differently in the mirror: up to 62 mm at a finger on MPFB2, 122 and 143 mm on the two base meshes, whose head frame pointed at the left eye besides. `next` now takes a centre joint's centre child, the head's range is read along the neck's bone (as it was on MPFB2, whose head has no children), and a centre joint's bone is laid in the mid-plane, because a scan's joints stand up to 2 mm off it. Mirrored turns of every spine, neck and head joint now match the reflection to 0.00 mm on MPFB2 and to the rest skeletons' own unevenness on the base meshes (2.3 and 2.7 mm). MHR's ranges are Euler channels in its own frames and were right.

`drag_chest` pulls on the same `next`, so it held a clavicle: dragged straight forward from the A-pose it moved the head 37 to 60 mm sideways. It holds the neck's base now and goes straight. An app that draws its chest handle at `next` (FormCharacter does) follows without a change. No library stance, hand pose, idle or retargeted clip moved (24 stances, 7 hand poses, an idle and 17 Rocketbox clips compared on all four skeletons).

## the base meshes: limits, and measuring any skinned mesh
- refers-to: src/limits.rs :: BASE_MESHES, Limits::builtin; data/basemesh.json; src/skeleton.rs :: Skeleton::measure
- kind: decision
- logged: v0.17.0 · 2026-12-21

The realistic and stylized form3d-basemeshes bodies pose through this crate under frg-rig's joint names, each under its entry id as its base, because they rest differently. `data/basemesh.json` is `mpfb.json`'s ranges under those names, with the shoulder and elbow rows moved for a rest with the arms 21 to 27 degrees from hanging and the elbows bent 15 to 18 (MPFB2 rests wider and bent more). The stylized bodies rest with the arms 38 degrees out, which the shared row would have stopped short of hanging, so a table can hold rows for one base alone (`only`). The soles, seat depth and crown were measured inside `from_layered` on a frg-body model; that part is now `Skeleton::measure`, which takes positions and influences, and `from_layered` calls it. Its output on MHR and MPFB2 at 1.55 and 1.75 m is unchanged to the last digit.

Seen on these bodies and not theirs: the stance hands_on_hips puts the hands behind the back, on MHR at the same place (0.08 m out and 0.11 m behind the pelvis). The library's stance numbers are the cause; the pose Relaxed of form3d-poses has a hand on the hip.

## the abduction hint
- refers-to: src/skeleton.rs :: Abduction, Skeleton::abduction; src/stance.rs :: apply
- kind: decision
- logged: v0.7.0 · 2026-12-20

The body lane computes the stance abduction hint from frame, fullness and muscle. frg-pose cannot depend on that lane's code, so the hint is a neutral input, `Abduction { arms, legs }` in degrees on the skeleton, added to every widening stance's arm and leg abduction. Zero by default. The integrator joins it to the body sliders' output.

## the joins with frg-body 0.5.0: the sliders' hint and layered bodies
- refers-to: src/skeleton.rs :: impl From<frg_body::Abduction> for Abduction, Skeleton::from_layered; src/solve.rs :: evaluate_layered, place
- kind: decision
- logged: v0.7.0 · 2026-12-20

Made on the integration branch once frg-body 0.5.0 sat under this crate. The hint: frg-body's `SliderBody::abduction` is `frg_body::Abduction { arms_deg, legs_deg }`, already degrees and already floored at zero, so `Abduction::from` copies the two fields and an app sets `skeleton.abduction = slider_body.abduction.into()`. Layered bodies: `evaluate` called `BodyModel::evaluate`, so frg-layers' offsets never reached a posed body. `evaluate_layered` takes the vertex and joint offsets (`Applied::offsets`, `Applied::joints`) to `BodyModel::evaluate_layered`; `Skeleton::from_layered` builds the bones, soles and seat from the same layered rest body, so a lengthened leg plants and seats at its new length and the height pin agrees between skeleton and mesh. `from_body` and `evaluate` keep calling `BodyModel::evaluate`, so nothing changes without offsets; the placement after frg-body is shared in `place`. frg-pose takes plain slices rather than frg-layers' types, so it does not depend on frg-layers; crease clearance stays a call the app makes on `Posed::body` (`Crease::clear(model, rest, posed)`).

## pose libraries: the pack's data, applying a pose, the faces
- refers-to: src/library.rs :: PoseLibrary, PoseSource, full, hand, face, within; src/solve.rs :: plant
- kind: decision
- logged: v0.17.0 · 2026-12-21

`PoseLibrary` reads the form3d-poses pack's `poses.json` from bytes (format 1, another refused, every rotation and control checked). Its rotations come baked per base (`targets`), because frg-motion, which retargets, depends on this crate; `PoseSource` reads the pack's neutral poses for `frg_motion::bake_poses`, and `add_target` takes the result for any other skeleton. Applying a pose returns a new `PoseState` made of ordinary deltas, so drags, limits, mirroring, storage and older readers work on it unchanged, and a pose keeps no link to the library; an app that drags an amount slider keeps the state from before the drag and calls again.

`full` stores the pose on the `a_pose` stance whatever the base stood or sat on, because the floor rule belongs to the stance and every library full pose stands or leaps. Rotations blend joint by joint by slerp from the base's solved pose. When the pose plants both feet, `plant` (the stances' own two-leg floor solve) runs on the target skeleton, so other leg lengths still stand; the planted foot is held level, which on one body passed the ankle's limit, and the solve's clamp then lifted that sole by 8 mm. `within` now applies the legs' limits after `plant` and plants again until neither changes anything (at most eight passes): 0.0 mm. A leap's height is `lift` times the skeleton's leg length in the hand-placed offset.

`hand` moves the fingers only, relative to the hand, and mirrors a left pose through the rest frames as `mirror_delta` does. `face` returns control values and a gaze as plain data (`FacePose`), since this crate does not depend on frg-facesolve; an eye pose changes only the brow and lid controls and a mouth pose only the mouth, cheek, chin and jaw ones (`scopes`), so the two combine in either order. `credit.line` is the CC-BY line an app must show.

Checked with form3d-bodies 0.3.0 at 1.75 m on both bases and on heavy 1.55 m bodies, every pose rendered and looked at: soles of poses that plant both feet within 0.1 mm of the floor, amounts 0, 0.5 and 1 over standing, seated and kneeling bases, mirrored full poses within 0.2 mm of the reflected original. (Scared on MPFB2 was 18 mm off and first put down to a wrist at the end of its range; the cause was the chest's limit frame, above.) A library's leap must be 0 to 2 leg lengths and its gaze within 90 degrees, and a hand pose moves only joints under a hand, whatever its file lists. A heavy body's arms can enter its torso: the poses carry no clearance for shape.

## patents and law 9
- refers-to: src/**
- kind: rationale
- logged: v0.7.0 · 2026-12-20

Posing and IK are not among the methods the full-scope plan's section 6 lists for a patent search (shape-dependent weights, influence reduction, correctives, delta-mush style relaxation, hair dynamics, soft tissue); the methods here are textbook (law-of-cosines two-bone IK, shortest-arc swings, swing-twist decomposition, Euler clamping). No skinning, dual quaternion or delta mush code is here: bodies are skinned by frg-body through frg-drive, unchanged, so law 9 is not engaged.

## what is not there yet
- refers-to: src/**
- kind: todo
- logged: v0.7.0 · 2026-12-20

Limit-aware IK (today a limit clamps the IK's result afterward and can leave the target short); finger IK and finger-level stance values beyond curl; lying stances (the legs are set by world direction, so a body rotated to lie down needs posture-relative limb directions); per-joint stance values by role beyond the side values; the feet of floor-sitting stances are not solved to touch the floor (the mesh grounding settles whatever is lowest). On MHR a knee whose ankle sits off the knee's hinge plane can leave up to about 2 mm after a hip drag with limits on, since the knee's y channel is locked.
