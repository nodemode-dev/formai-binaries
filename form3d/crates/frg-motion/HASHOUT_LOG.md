# HASHOUT_LOG · frg-motion

Living context log for `crates/frg-motion`. The reasons, the choices and the todos that would have been comments live here, anchored to the file and symbol. Newest entry first within each section.

## Table of contents

- why a new crate, and what it builds on
- the patent check (retargeting, full-body IK, stance, aim, loops, idle)
- src/clip.rs · F3CLIP, our clip format, and sampling
- src/map.rs · name maps and slots
- src/retarget.rs · calibration, transfer by name, chains by length fraction, root scaling
- src/retarget.rs · contacts and holds
- src/ik.rs · the full-body IK
- src/ik.rs · the stance pass and the swing-foot lift
- src/ik.rs · aim goals without Euler singularities
- src/retarget.rs · MHR's forearm twist
- src/loops.rs · loop crossfade
- src/idle.rs · the procedural idle
- src/index.rs · the library index
- src/poses.rs · a pose library onto a skeleton
- measured
- what is not there yet

## why a new crate, and what it builds on
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-motion
- kind: decision
- logged: v0.13.0 · 2026-12-20

The full-scope plan puts motion clips, retargeting by name, root scaling, full-body IK, the stance pass and the procedural idle in a new crate, `frg-motion`, for form3d 0.13.0 (clean-room spec 2.5). It is form3d's own and starts at the pack version it first ships in. Dependencies: frg-pose (the skeleton of a body, FK, the two-link IK the stance pass reuses, the stance library the idle starts from, MHR's twist followers) and glam; no new crates.io dependency and no serde, since every format here is a small binary of our own written by hand (`codec.rs`). No I/O, no clock, no threads: bytes in, values out (law 4); it builds for `wasm32-unknown-unknown`. The spec's glTF and FBX loading is not here and never will be: form3d links no FBX reader, and an app that imports a glTF clip converts it to a `Clip` itself. The Rocketbox library comes converted in the form3d-motion pack.

## the patent check (retargeting, full-body IK, stance, aim, loops, idle)
- refers-to: src/retarget.rs, src/ik.rs, src/loops.rs, src/idle.rs
- kind: decision
- logged: v0.13.0 · 2026-12-20

Searched Google Patents on 20 December 2026 (EST) with WebSearch and read the claims through WebFetch, before writing the methods. This is an engineering record, not legal clearance (full-scope plan section 6). Law 9 is not engaged: nothing here skins or deforms a mesh; bodies are skinned by frg-body through frg-drive, unchanged.

- NVIDIA US11270041B2 (position-based dynamics simulation, priority 2017-09-25, active, adjusted expiry 2040-04-06). Its independent claim 1 needs a particle with a current position and velocity, an estimated next position from them, an incremental constraint force magnitude computed from the constraint's running total force, an incremental position change from that, both added into running totals, the next position and velocity, and rendering of a deformable object: the XPBD compliance and Lagrange multiplier formulation. The tissue lane flagged it for this crate too. Ours (`ik::solve_body`) has no velocity, no time step, no next-position prediction, no compliance and no force or multiplier, running or incremental: it is a static, plain iterative projection of bone lengths on joint positions (Jakobsen, Advanced Character Physics, GDC 2001; the constraint projection of Muller et al., Position Based Dynamics, VRIPHAS 2006, without its velocity update), solving a pose, not simulating a deformable object.
- Electronic Arts US11113860B2 (particle-based inverse kinematic rendering, priority 2017-09-14, active). Claims 1, 11 and 18 need a game environment, a first prediction model whose estimated pose is not rendered, fed into a second prediction model whose output is rendered. Ours is one deterministic solve with no prediction models.
- Autodesk US9959655B2 (segmented full-body IK, priority 2015-04-17, active to 2035-06-13). Claims 1 and 14 need a creature diagram drawn with chains and sections, an effector created for every section and chain, a chain solving type selected per chain, and the diagram mapped onto a model. Ours has no drawn diagram, effectors only for planted ankles, and one fixed solver for every joint.
- Adobe US11170551B1 (motion retargeting with kinematic constraints, priority 2020-05-01, active) and Electronic Arts US12524943B2 (retargeting with object interaction, priority 2023-03-29, active): both are a learned network that predicts the retargeted motion (Adobe's with root velocities fed back, EA's with physics optimisation and candidate torque sequences). Ours has no learned model, no torques and no candidate selection.
- Electronic Arts US12444115B2 (behaviour layering with a gating network, 2021 priority): learned pose prediction for a game character; unrelated to our idle, which is sums of sines.

Published bases: transfer of rotations relative to a bind by joint name and the T-pose alignment of two skeletons (Monzani et al., Using an Intermediate Skeleton and Inverse Kinematics for Motion Retargeting, Eurographics 2000; Gleicher, Retargetting Motion to New Characters, SIGGRAPH 1998, for the root scaled by leg length and footplant constraints); foot contact from height and speed (Kovar, Schreiner and Gleicher, Footskate Cleanup for Motion Capture Editing, SCA 2002); two-bone IK by the law of cosines (frg-pose); swing and twist (Dobrowolski, Swing-Twist Decomposition in Clifford Algebra, 2015); slerp (Shoemake, SIGGRAPH 1985); smallest-three quaternion packing (a textbook animation compression, described in Forsyth and others); the crossfade is a linear blend on a smoothstep weight (Kovar and Gleicher, Flexible Automatic Motion Blending with Registration Curves, SCA 2003, for blending and the root's velocity).

## src/clip.rs · F3CLIP, our clip format, and sampling
- refers-to: src/clip.rs :: Clip, ClipSkeleton, Track, Moves, RootMotion, Playback, Clip::sample, Clip::to_bytes, Clip::from_bytes, Clip::from_poses; src/codec.rs :: pack_quat, unpack_quat
- kind: decision
- logged: v0.13.0 · 2026-12-20

Our own format, little-endian, versioned (`F3CLIP`, format 1; a newer format is refused; every count, index and parent order is checked; trailing bytes are refused). A clip holds its frame rate, frame count, root motion kind (in place, ground plane, full), a looping flag, its skeleton (names, parents first, the bind as local translations in metres and local rotations), a rotation track for each joint that moves (one value, or one per frame) and a translation track for the root and each joint whose translation leaves its bind. A joint with no track holds its bind. Rotations are packed in 6 bytes: the largest component made positive and its index in two bits, the other three in 15 bits each over [-1/sqrt 2, 1/sqrt 2]; measured over 200,000 random rotations the worst error is 1.3e-4 rad (0.008 degrees). Translations are 16-bit steps over each track's own range (a 7.7 m root path keeps 0.12 mm). That brings the Rocketbox library from 1.1 GB of JSON to 82 MB. Sampling: slerp between the two nearest frames (glam's slerp takes the short way, so the packing's sign does not matter), translations linear; a looping clip runs its last frame on into its first; with `wrap` the time is taken round the clip and the root's horizontal travel carried on by one `travel` per cycle, so a looped walk keeps walking; `in_place` holds the root's horizontal position at the first frame's. `duration` is first to last frame, or to the first again when looping. The bind is the clip's own calibration: the retargeter measures every rotation relative to it, so a clip whose first frame is not a T-pose (every Rocketbox clip) still retargets right as long as the bind is the rig's.

## src/map.rs · name maps and slots
- refers-to: src/map.rs :: NameMap, SLOTS, next_slot, NameMap::builtin, to_bytes, from_bytes
- kind: decision
- logged: v0.13.0 · 2026-12-20

A name map is data, one per skeleton: each of our slots (pelvis, spine, neck, head, jaw, eyes, and per side clavicle, upper arm, lower arm, a forearm twist joint, hand, five fingers, thigh, shin, foot, toe) holds an ordered chain of that skeleton's joint names. Transfer goes source slot to target slot, so a new source skeleton needs only its own map (F3MAP bytes, which the Rocketbox map ships as in form3d-motion), not one map per pair. MHR's and MPFB2's maps are built in, keyed by the base name a `frg_pose::Skeleton` carries. Finger chains start at the knuckle joint that matches the source's first finger joint by position: MHR's `thumb1` (4.2 cm from the wrist, Rocketbox's `Finger0` 4.4 cm) and `pinky1`, not the metacarpal `thumb0` and `pinky0`, which then follow the hand. A slot that only one side maps is not transferred; the target's joints there keep their calibrated rotation. Reading refuses a slot this build does not know, so a typo cannot drop a joint silently.

### the base meshes' map
- refers-to: src/map.rs :: HUMANOID, NameMap::builtin
- kind: decision
- logged: v0.17.0 · 2026-12-21

`builtin` answers for `frg_pose::BASE_MESHES` with frg-rig's humanoid names (three spine joints, five fingers, no forearm twist joint), so clips and `bake_poses` reach the form3d-basemeshes bodies as they reach MHR and MPFB2.

## src/retarget.rs · calibration, transfer by name, chains by length fraction, root scaling
- refers-to: src/retarget.rs :: retarget, Pair, Topo, mids, bracket, segment, secondary
- kind: decision
- logged: v0.13.0 · 2026-12-20

Spec 2.5, our way. Calibration: the target is posed into the source's bind posture. For every mapped target joint, parents first, its segment (to the next joint of its chain, to the first joint of the slot that continues it, or for a leaf its own bone continued) is turned by the shortest arc onto the source bind's direction at the same place along the chain; the first joint of the pelvis, the hands and the feet is then turned about its segment so a second direction matches too (hips left to right, the palm's normal from index to little finger, the knee from the ankle). Transfer: each source joint's rotation relative to its bind, in the world frame (`W(t) B^-1`), is applied to the calibrated target joint in the world frame, and local rotations are read back parents first; unmapped target joints keep their calibrated local rotation. Expressed per joint this is the bind-relative local rotation carried across, and it does not depend on how either skeleton orients its local axes, which differ between Biped, MHR and MPFB2. Chains of different joint counts (Rocketbox's three spine joints, MHR's four, MPFB2's three; thumbs and pinkies) are matched by cumulative length fraction: each target segment takes the source rotation at its own middle fraction, slerped between the two source segments whose middles bracket it. Root: the target pelvis follows the source pelvis with every travel scaled by the ratio of the two pelvis heights above the ankles in the bind (the leg lengths), horizontally from the origin and vertically from the ankle (the target's sole clearance plus the source height above its ankle times the scale). Measured on both default bodies at 1.75 m: root travel matches the source's times the scale to 1 mm on every tested clip, and step lengths to within 2 to 4 cm, which is what the holds move.

### no joint under a head says where the head points (FF-J1)
- refers-to: src/retarget.rs :: retarget_with (facing, cal)
- kind: fix
- logged: v0.17.2 · 2026-12-22

On the Blender bodies every library clip threw the head back by 49 to 55 degrees and turned the eyes and jaw out of the face. The head slot has no slot after it, so its segment ended at a child of the head: on those rigs an eye, which lies forward, laid onto the clip's head end, which stands up. An eye or jaw without a child was turned by the step from the head to it in the same way. It was not only the Blender bodies: against the clip's own head turn MHR was up to 13 degrees off (its `c_head_null` and Rocketbox's head nub do not lie on the same line) with its jaw pushed 20 degrees into the face, MPFB2 13 and Ellie 29.

FormRig and FormCraft cured it on their side by adding a joint straight above the head and leaving the eye and jaw slots out. Better here is to use no such line at all. Where a head's children lie says nothing about how it is held; what both skeletons share is that a head stands upright in the bind. So the head's calibration is its rest orientation, turned about the vertical by the angle between the two binds' left directions: from eye to eye where a skeleton has both mapped, from hip to hip otherwise. The hips alone were up to 4 degrees off, since Rocketbox binds stand with one hip forward while the eyes are exactly level. Eyes and jaw keep their rest under the head and take the clip's own turns, so a clip's gaze now reaches the eyes. An app's added joint does no harm and is no longer needed.

Measured on f_walk_neutral_01, f_idle_neutral_01 and f_idle_look_around_01 on the four Blender bodies, MHR, MPFB2 and Ellie: the head within 4.2 degrees of the clip's own turn at worst (1.2 on the walk), eyes and jaw within 0.1 degree of the clip's, every joint outside the head as before. The pictures were looked at, with the procedural idle and frg-anim's range of motion clip, which do not come through here and were right already.

## src/retarget.rs · contacts and holds

### ground checks and the planted variant (P-012, P-013)
- refers-to: src/retarget.rs :: retarget, retarget_planted, retarget_with
- kind: fix
- logged: v0.15.0 · 2026-12-21

P-013, root cause: `retarget` checked only that each pelvis stands above its own ankles in the bind, so a target skeleton standing below the floor (round 4's case 14: the target pelvis at -1.05 m) gave a pose with the feet 1.9 m under the floor and no error. Now a target whose rest pelvis is not above y = 0 is refused (a frg-pose skeleton stands on the floor by contract), and so is a source frame whose pelvis is not above the source's bind ankle height (the body would be planted through the floor; the frame is named). The reference's own message is about the pelvis and the ground too; ours are our words.

P-012 is a policy difference, not a bug: our stance pass holds a foot only where contact detection finds a plant, so a moving source leg moves the target's; the reference pins both ankles to their rest positions on every frame. Both are wanted: motion follows its source, a held pose or a pose preview should stand. `retarget` is unchanged and `retarget_planted` (new, additive; no field was added to `Options`, which FormRig builds as a literal) treats every frame as a contact for both feet, holding each ankle at the target's rest ankle position at the height where the sole touches the floor. Replay (unit retargeting-and-stance): `retarget` 14 of 15 before, 15 of 15 after (case 14 now refused like the reference), largest ankle distance from rest 39.5 cm (following the source on purpose); `retarget_planted` 15 of 15, largest ankle distance from rest 7.3 cm (a lifted pelvis that the legs cannot reach lowers the body rather than stretch). Case 15 (a non-standard hierarchy) stays not comparable: ours retargets any hierarchy through its name maps. Same methods as the patent entry above; nothing new to search.

### clippy at the pinned toolchain
- refers-to: src/retarget.rs :: retarget_with
- kind: fix
- logged: v0.15.0 · 2026-12-21

The integrator ran `cargo clippy -- -D warnings` (Rust 1.99.1, `rust-toolchain.toml`) on every crate 0.15.0 changed. The ground check was written `!(y > 1e-4)` so that a NaN pelvis height is refused too; clippy's `neg_cmp_op_on_partial_ord` refuses that form, so it reads `y.is_nan() || y <= 1e-4`, the same answer for every value. CI does not run clippy; the release does.

### contacts and holds
- refers-to: src/retarget.rs :: Contacts, spans, retarget
- kind: decision
- logged: v0.13.0 · 2026-12-20

Contacts are found on the source, where the motion was recorded: a foot is planted on a frame when the lower of its ankle and toe (each measured above its own height in the bind) is within 5 % of the leg length of the floor and moving horizontally slower than 0.4 leg lengths a second; gaps of up to 2 frames are closed and contacts shorter than 4 frames dropped. Our constants, set on walks, runs, turns and sitting clips so that a run's short stance is found and a swinging foot never is. Each contact holds the target ankle at its mean horizontal position over the contact, and at the height that puts the foot's lowest sole point (frg-pose's measured sole points) on the floor at that frame's foot angle, so the foot rolls from heel to toe on the floor. The hold fades in and out over up to 4 frames at each end (fewer for a short contact, always reaching full strength in the middle), so a foot never pops.

## src/ik.rs · the full-body IK
- refers-to: src/ik.rs :: solve_body, BodyIk, Effector, fit, structure
- kind: decision
- logged: v0.13.0 · 2026-12-20

Spec 2.5's position-based full-body IK in centimetres, made as plain iterative projection (see the patent check). The joints of the trunk, neck, head, clavicles and limbs, with their ancestors, become points in centimetres. Each iteration: effectors move their joints toward their goals by their weight; every bone length is restored, with each branching block (the hips with the spine base and both thighs, the chest with the neck and both clavicles) also held at its shape by its pairwise distances, the correction shared by a per-joint share (1 for limb joints, 0.35 for the trunk, 0 for a fully held effector); every free point is drawn 4 % back toward where the pose put it, so the solve changes only what the goals need. 32 iterations at most, stopping when nothing moves 0.005 cm. Then rotations are rebuilt parents first: each joint turns by the best-fit rotation taking its old child offsets to the new (the larger subtree's child exactly, the next one fixing the turn about it); held effector joints keep their world rotation (a planted foot keeps its angle); the root moves with its point. Centimetres keep the tolerance meaningful at body scale in f32. The raw transfer leaves planted soles 25 to 63 mm below the floor on the tested clips; the full-body IK moves the trunk so the legs can reach their holds, and the stance pass then makes them exact.

## src/ik.rs · the stance pass and the swing-foot lift
- refers-to: src/ik.rs :: stance; src/retarget.rs :: retarget
- kind: decision
- logged: v0.13.0 · 2026-12-20

After the full-body IK, each planted ankle is put exactly on its goal by a two-link solve of our own (`leg`, law of cosines) that keeps the knee's bend plane and holds the foot's world angle, so the ankle stays in the knee plane; a leg whose ankle is already within 0.1 mm is left alone. The first version used frg-pose's `two_link`, which bends a leg straighter than about 0.06 degrees about its hinge and any other about its own plane; after the full-body IK a standing leg is often bent only a degree or two, its own plane is then noise, and re-bending it to a planted ankle 20 degrees away twisted MPFB2's thigh 17.6 degrees in one frame at the end of a turn. `leg` takes the plane normal from the leg's own bend above 15 degrees, from the knee hinge (frg-pose's measured hinge) below 3, and a smoothstep blend between, and turns the thigh by the rotation that carries (thigh, plane normal) onto the new pair, which stays defined when the hip-to-ankle line runs along the thigh. After that no tested clip turns any joint more per frame than the source does. A goal beyond a leg's reach is never met by stretching: the root is first lowered until every planted leg reaches at 0.999 of its length (the frames where this happened are counted in the report). Then a foot that is not fully held and whose lowest sole point is below the floor (Rocketbox's own data has feet up to 3.3 cm under it, and a smaller target inherits more) is lifted onto it by the same two-link solve. Measured: ankle misses 1.4e-7 to 1.3e-4 m, planted soles at 0.0 mm (0.1 mm at worst), no sole below the floor on any frame, leg reach never above 1.0000 of the leg length.

## src/ik.rs · aim goals without Euler singularities
- refers-to: src/ik.rs :: Aim, aim, yaw_pitch; src/retarget.rs :: Options::look_at
- kind: decision
- logged: v0.13.0 · 2026-12-20

An aim turns a joint (the head, through `Options::look_at`) so its own forward axis points at a target. Yaw and pitch are measured in the body's facing frame (the pelvis's forward made horizontal, and world up) and the joint's world rotation is built from them with its own forward and up axes; nothing is ever read back as Euler angles. Within `snap_degrees` (3 in the retargeter) of straight up or down, where yaw stops meaning anything, the goal is taken as exactly plus or minus 90 degrees of pitch with no yaw and no roll, so the head does not spin as a target passes near vertical. Measured: a target raised from level to straight up in 1.5-degree steps while jittering 1 degree to the side turns the head at most 4.6 degrees between steps, and the last three steps snap. Passing beyond vertical to behind the head legitimately turns the yaw by 180 degrees; an app that wants a look over the shoulder limits its targets.

## src/retarget.rs · MHR's forearm twist
- refers-to: src/retarget.rs :: retarget (twist_split); src/map.rs :: MHR twist_l, twist_r
- kind: decision
- logged: v0.13.0 · 2026-12-20

Biped forearms carry the whole forearm roll; MHR has a wrist twist joint between the lower arm and the hand, which its procedural forearm twist joints follow. When the target maps a twist slot and the source does not, the lower arm's rotation relative to its calibration is split into swing and twist about its bone, the swing stays on the lower arm and the twist goes to the twist joint, with the hand's world rotation unchanged; then frg-pose's `Limits::follow` spreads it over MHR's twist joints as MHR's own parameters would.

## src/loops.rs · loop crossfade
- refers-to: src/loops.rs :: crossfade
- kind: decision
- logged: v0.13.0 · 2026-12-20

`crossfade(clip, window)` takes `window` frames off the front and blends them into the end on a smoothstep weight that reaches 1 on the last frame, so the last frame runs on into the new first. Rotations are slerped and translations lerped, except the root's horizontal travel: it is blended as per-frame velocity and integrated again from the new first frame, so a walk keeps advancing through the join instead of sliding back. The result is marked looping, and `Clip::travel` gives its advance per cycle. Measured on a retargeted walk (37 frames, window 8): the largest joint turn across the join is 4.3 degrees against 9.0 on the next step, and the root step across it 4.0 cm against 4.1 cm.

## src/idle.rs · the procedural idle
- refers-to: src/idle.rs :: idle, IdleOptions, Rng, Wave
- kind: decision
- logged: v0.13.0 · 2026-12-20

Spec 2.5's built-in idle, generated on the device: the chosen frg-pose stance (relaxed by default) solved on the skeleton, then per frame breathing (the spine extending by 1.4 degrees shared over its joints and the clavicles lifting 0.8 degrees, one breath every 3.6 to 5 s), a slow weight shift (pelvis 1.4 cm sideways and 2 degrees of roll, the spine leaning back over it), the head drifting 3 degrees in yaw and 1.8 in pitch, and the upper arms swinging 1.5 degrees with the shift; the stance pass keeps both ankles where the stance planted them, and MHR's twist joints follow. Each signal is a sum of sines with whole numbers of cycles over the clip, so the clip loops exactly; phases, cycle counts and weights come from a seeded SplitMix64 stream, never a clock. Our constants, set by eye. Measured on both bases (10 s, seed 7): the same seed gives identical bytes, another seed differs; the join turns 0.22 to 0.27 degrees against 0.23 to 0.28 for an ordinary step; ankles stay within 0.26 mm; the pelvis sways 23 mm.

## src/index.rs · the library index
- refers-to: src/index.rs :: Index, Entry, Performer
- kind: decision
- logged: v0.13.0 · 2026-12-20

F3MIDX, format 1: a category table, then per clip its name, its file in the pack, its name map file, root motion, category, performer, frame rate, frames and seconds, so an app can list and filter a library without opening every clip.

## src/poses.rs · a pose library onto a skeleton
- refers-to: src/poses.rs :: bake_poses, bind, seat_hinge, turn_out, limited
- kind: decision
- logged: v0.17.0 · 2026-12-21

`bake_poses` turns frg-pose's `PoseSource` (the form3d-poses pack's `neutral.json`) into rotations for one skeleton: each pose becomes a one-frame clip and goes through `retarget` with its floor passes off, since a pose is applied later to bodies of other shapes and `PoseLibrary::full` grounds it there. The source has directions and no lengths, so `bind` builds its skeleton at the target's lengths. The trunk, neck, head, clavicles, hip joints and feet of that bind stand exactly as the target stands at rest: both are upright at rest, and calibrating onto a straight source spine would iron out the target's own. Arms, fingers, thighs and shins take the source's T-pose directions. The head's end must be the end site `retarget` picks; taking the jaw joint for it first tilted every MHR head well down. The spine's end is the neck's base since `Skeleton::next` takes the centre child; it was MHR's right clavicle, which put its four spine joints up to 5 mm off. A skeleton without built-in limits gets its poses unlimited, and a source built in code with a joint before its parent is refused, as `PoseSource::from_bytes` refuses such a file.

Then, for full poses, on world rotations with the bone directions kept: an elbow or knee bent more than 18 degrees is rolled so it bends about its own hinge (blended from the transferred roll between 6 and 18 degrees), because `retarget` aligns arms by direction only; a foot turned out more than 18 degrees against its knee gives the rest to the hip by turning the leg about the hip to ankle line (the source turns a foot 54 degrees with the knee at 10); the roll left between forearm and hand goes to MHR's twist joint, or half of it to MPFB2's forearm, which has none. Last, each joint takes the rotation nearest its wanted world rotation that frg-pose's limits allow, parents first, so a child makes up for its parent; what a head or a thumb still misses is pushed to the neck or the thumb's base over six passes. The report lists what the limits took. Angles are ours, set by looking at the poses on both bases. Swing and twist, hinge frames and clamping are the textbook methods already logged above; nothing new was searched for patents.

## measured
- refers-to: src/**
- kind: rationale
- logged: v0.13.0 · 2026-12-20

A throwaway program outside the repository, on the form3d-bodies 0.2.0 MHR LOD 1 and MPFB2 bodies at 1.75 m and the form3d-motion clips: walks, a run, a sit down, a sitting gesture, turns, a turn into a walk and a talking clip, retargeted onto both bases and rendered with form3d-view, the images looked at. Scales 1.03 to 1.09 (target leg 0.85 to 0.87 m against Rocketbox's 0.79 to 0.82 m). The largest joint turn between frames is never more than the source's on any tested clip (no flip). Contacts at the clip's first or last frame hold fully to the edge: fading a hold out at the end of a clip whose foot is still planted dropped the ankle back to the raw transfer on the last frame. Retargeting costs about 0.07 s for 821 frames on MHR on this machine.

## what is not there yet
- refers-to: src/**
- kind: todo
- logged: v0.13.0 · 2026-12-20

Hand and prop effectors in the retargeter (the full-body IK takes any effector; the retargeter sets only the ankles), contacts that follow a slope or stairs (the floor is y = 0), seated contacts for the hips on a chair, joint limits during the transfer (motion capture is trusted), upper-arm roll alignment in the calibration (the arms are aligned by direction only, the hands by palm), the in-browser playback caches of spec 2.5 (frame blocks of compressed vertices) which are an app's, and reading glTF clips, which an app converts to `Clip`. The face joints of the Rocketbox clips are left out of the pack, so no facial animation transfers.
