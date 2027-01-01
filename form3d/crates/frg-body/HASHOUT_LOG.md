# HASHOUT_LOG · frg-body

The crate's own context log from form3d 0.5.0 on. Earlier entries (0.3.0, 0.4.0) are in `form3d/HASHOUT_LOG.md` under `crates/frg-body`. Newest entry first.

## Table of contents

- one tree of boxes for every crate that looks for a triangle (0.19.0)
- an old record never turns the correctives on (review)
- MHR pose correctives are off by default (patents)
- a digest of the body file (0.16.0)
- the joins for frg-layers and frg-facesolve
- the slider table: data, not code
- the MHR rows: tape transfer from MPFB2
- the narrow-shoulder limit and the abduction hint
- adults only
- MPFB2 joint rotations through the parameter transform
- the blend
- patents
- what is not there yet

## one tree of boxes for every crate that looks for a triangle (0.19.0)
- refers-to: src/tree.rs :: Tree, Tree::ray, Tree::ray_by, Tree::closest
- kind: performance
- logged: v0.19.0 · 2027-01-01

The distance fields of frg-groom, the crown shadow of frg-mouth and the light in the folds of an app each had a tree of their own. This is one for all three, in the crate they all depend on. Four boxes or four triangles are measured at once with glam's four-wide vectors, and the halves are chosen by what a ray would pay for them (surface times fours, sixteen bins an axis) and not by the median.

Measured on 165,000 triangles of a dressed body: 1,007 ns a ray with median halves, 813 with the chosen ones, 700 with `ray_by`, which starts from what the last ray the same way met. A closest point on a head went from 1,290 to 1,070 ns. Sorting the four children without branches gave a few percent. Following the light between a quarter of the vertices was tried and left out: it saved 40 percent and was wrong by a quarter of full scale at the edge of a garment.

A tag on each triangle lets one tree answer for a part (the head without the body) and leave a part out (a tooth that does not shade itself).

## an old record never turns the correctives on (review)
- refers-to: src/eval.rs :: Options
- kind: fix
- logged: v0.17.0 · 2026-12-21

From an independent review of 0.17.0. Until 0.16.0 `Options` was saved with `"correctives": true` because that was the default, not because anyone chose it, so every saved character would have loaded with the correctives on. The field is now saved as `mhr_correctives_opt_in`; the old name is an unknown key, which serde ignores, so an old record loads as off whatever it says. No alias, on purpose: true in an old record cannot be told from the old default, so a person who did choose it is asked once more. The Rust field keeps its name and only `with_correctives(true)`, a struct literal or a record saved by 0.17.0 sets it. A 0.16.0 app reading a 0.17.0 record finds no `correctives` and takes its own default, on. Checked in scratch: an old record with `"correctives": true` and an empty one read false, the new key reads true, and the default writes `"mhr_correctives_opt_in":false`.

## MHR pose correctives are off by default (patents)
- refers-to: src/eval.rs :: Options, Options::with_correctives, CORRECTIVES_WARNING, BodyModel::has_correctives, BodyModel::correctives
- kind: decision
- logged: v0.17.0 · 2026-12-21

The owner's decision of 21 December 2026 (option a), until counsel has reviewed: MHR's pose corrective network (`BodyModel::correctives`: each joint's rotation relative to rest through a sparse first layer, ReLU and sparse vertex deltas added to the rest shape before skinning) may fall under the SMPL patents US 10,395,411 B2 and US 11,017,577 B2, both active to 2036, which may cover linear or learned pose-corrective shapes driven by joint rotations. This is a precaution, not a legal opinion: we did not compare the claims with the network and we do not claim it is clear of them; the option is off so that nothing ships using it without a person asking. The network itself is MHR's own published data (Apache-2.0, in the form3d-bodies pack); we did not write or change it.

What changed. `Options::correctives` defaults to false (`Default` and the serde default, so an options record saved without the field reads as off; before 0.17.0 it read as on). The field keeps its type and name, so every struct literal and every function signature is unchanged (law 7); this is a behaviour change in a default and the CHANGELOG says so. `Options::with_correctives(bool)` is the explicit switch, `BodyModel::has_correctives()` tells an app whether the model has a network (MPFB2 does not, so the setting is shown only for MHR), and `CORRECTIVES_WARNING` is the exact text an app shows once per session when a person turns the option on: "MHR pose correctives may be covered by third-party patents. Turn them on only if you have the right to use them."

Other crates. A search of every crate for anything that applies the network found one path only: `BodyModel::evaluate_moved` when `opts.correctives` is set. frg-pose's `evaluate` and `evaluate_layered` take the flag from their caller (signatures kept) and build their `Options` with the caller's value; frg-pose's `Skeleton::from_body`, frg-facesolve's `rest_rotations` and the slider height pass already used false. frg-facesolve's `FaceRig::evaluate`, frg-mouth and frg-layers pass the caller's `Options` through; form3d-export's clip sampling passes false. No crate in the workspace sets the flag to true by itself, and the one example that built options with `..Default::default()` (form3d-view `studio`) now gets none. frg-drive's `correctives` (user-authored morph correctives for an artist's rig, `generate`, `remove_corrective`) are a different feature: a morph the user sculpts, not MHR's network; they are not changed here and their patent position is outside this decision.

Checked on the form3d-bodies 0.3.0 MHR LOD 1 body with a scratch program outside the repository (an elbow bend of 100 degrees and a shoulder raise of 80 degrees, unpinned and at 1.78 m): with the default options the posed mesh equals the same evaluation with correctives off bit for bit; with the opt-in the posed mesh equals form3d 0.15.0's default evaluation bit for bit. Hash lines are in the lane's notes.

Left as it is: the network's data stays in the F3BODY file, so a body file still carries it; whether a later pack should omit it is for the owner and counsel. MPFB2 bodies were never affected. A saved `Options` with `correctives: true` from before 0.17.0 does not count as an opt-in (the entry above).

## a digest of the body file
- refers-to: src/pack.rs :: digest, BodyModel::digest
- kind: decision
- logged: v0.16.0 · 2026-12-21

frg-photofit's calibration holds for the body file it was measured on, and nothing in a `BodyModel` said which file that was (F3BODY has no pack version in its META). `digest` mixes the file's bytes, eight at a time with their length, into 64 bits (an FNV-1a style mix with a shift, our own few lines, integer only so every platform agrees): 0.14 s for the 98 MB LOD 0 in a debug build at opt-level 3, 0.03 s for LOD 1. It says whether two files are the same bytes, nothing more; whether a file is the right one is still the app's check of the pack record's SHA-256. frg-photofit uses the same function for the landmark model.

## the joins for frg-layers and frg-facesolve
- refers-to: src/eval.rs :: evaluate_layered, evaluate_moved; src/pack.rs :: seam_map
- kind: decision
- logged: v0.5.0 · 2026-12-21

Asked for by the integrator for two finished lanes. frg-layers' proportion layers move joints (`Applied::joints`), but `evaluate_with` adds offsets to the skinned document after the skeleton is built, so a lengthened thigh still bent at the old knee. `evaluate_layered` adds the vertex and joint offsets to the shaped rest body before `standing`, so the rest locals, the inverse binds, the MHR proportion channels and the height pin all see the layered body. `evaluate_with` now calls the same private function with no joint offsets and takes exactly the old path (checked: identical positions on both bases, contrapposto, pinned at 1.7 m). The height pin measuring the layered body is on purpose: a layer that lengthens the legs is part of the body, and the pinned height stays exact. frg-facesolve's `write_morphs` matched rigged vertices to body vertices by position bits; `seam_map` exposes the existing render map read-only (render vertex to body vertex and texture coordinate), in the order `render_mesh` and `rigged` use.

## the slider table: data, not code
- refers-to: src/sliders.rs; ../../../form3d-bodies/sliders.json
- kind: decision
- logged: v0.5.0 · 2026-12-21

The 30 sliders of the clean-room `SLIDERS.md` ship as data in form3d-bodies 0.3.0, read with `SliderTable::from_bytes`, so names and hints can be translated and the mapping retuned without a crate release. A row is a piecewise-linear function of one slider into one target, summed with the other rows; macros start from the model's default. A grouped row (many targets, shared knots) keeps the 19 fitted MHR rows readable (one row per slider instead of up to 45) and is expanded on reading. Sides: a row with a side reads `<id>.left` or `<id>.right`; a row without one reads the mean, so a one-sided edit of a symmetric drive moves it half as much. Stored units are the spec's: -1..1 shown as -100..100, height in centimetres, age in years (`display` converts). Every MPFB2 constant was chosen on our renders of both bases at 173 cm, aiming at the same change on both bases: torso and leg length about 4 cm, arm length about 4 cm, neck 2 cm, shoulder width 4 cm, shoulder slope about 8 degrees, knee offset about 3 cm, foot length 2.5 cm, hand length 1.8 cm, fingers 1 cm. Calibrations measured on the bases: MHR's `scale_*` channels add centimetres to joint translations (`scale_uparms` 10 cm per unit at the elbow; finger `*_length` 1 cm per unit with a negative sign on both sides; `scale_foot_length` is negative for a longer foot), `scale_knee_knock` 0.1 moves the knee out 2.1 cm, `l_clavicle_ry` and `r_clavicle_ry` +0.2 raise the shoulder line 11 degrees; MPFB2's `clavicle_l_rz` +0.2 squares the left shoulder 8 degrees and `clavicle_r_rz` mirrors it. The belly slider first used MPFB2's pregnancy target alone, which read as pregnancy; it now mixes a little of it with waist girth. The height slider also moves MPFB2's height macro by 0.2 each way (taller bodies get relatively longer legs, as MakeHuman's targets give), and pins the height exactly.

## the MHR rows: tape transfer from MPFB2
- refers-to: ../../../form3d-bodies/sliders.json :: rows with base mhr and drive component
- kind: decision
- logged: v0.5.0 · 2026-12-21

MHR's identity is a 45-component PCA with no named meaning, so the soft-tissue sliders (height, age, form, frame, fullness, muscle, chest, bust, waist, hips, belly, thighs, calves, glutes, upper arms, head size, neck girth, face length, jaw) were mapped by transfer, so one set of slider values gives the same kind of body on both bases. For each slider end, the MPFB2 body was measured (frg-measure's 14 tapes plus two face paths, brow to chin and jaw angle to jaw angle, all at 173 cm), each tape's ratio to MPFB2's default was applied to MHR's default tapes, and frg-measure solved MHR's identity to those pins from a prior that already holds the slider's MHR bone rows (noise 0.7 cm, staged, prior sigma 1). The identity at each end, minus zero at the default, is the row; components that never reach 0.02 are left out. Residuals are within 1 cm for most ends; the worst are age 90 (2.3 cm, MHR identity cannot shorten arms), height (2.1 cm, inseam), calves (2.1 cm) and upper arms (2 cm). With 0.4 cm noise the fit drove components to the 3-sigma clamp (calves, muscle) and was dropped. The wrist tape is left out of the transfer: matching it pushed one hand component to the clamp. Forearms have no MHR identity row for the same reason (MHR has no local forearm column); on MHR that slider does nothing yet. The masculine end of `form` also lengthens MHR's arms and legs by bone rows, as MPFB2's male corners do; identity cannot. MHR's face sliders are weak (face length reaches about half of MPFB2's change, jaw little) because the identity is global, as frg-facesolve's log already found. The rows were fitted on LOD 1; LOD 0 shares the identity basis.

## the narrow-shoulder limit and the abduction hint
- refers-to: src/sliders.rs :: Limit, SliderTable::apply; src/eval.rs :: clearance
- kind: decision
- logged: v0.5.0 · 2026-12-21

The spec's asymmetric limit is geometric here: `clearance` is the torso's half-width over the shoulder joints' half-spacing on the standing body (proportion channels applied), divided by the default body's. While `shoulders` is below zero it is raised by bisection (12 steps, never past zero) until clearance is at most 1.15. Measured: MHR at shoulders -1 reaches 1.23 (its channel moves only the sockets) and is held at about -0.70; MPFB2's shoulder target narrows the rib cage with the sockets, so its clearance hardly moves and the limit does not bind. The abduction hint is data rows: arms 3 degrees at frame +1, 8 at fullness +1, 5 at muscle +1; legs 5 at fullness, 2 at muscle, 3 at thighs; never negative. frg-body's own presets keep their measured widening; the hint is for frg-pose's stances.

## adults only
- refers-to: src/shape.rs :: ADULT_YEARS, age_macro, macro_value, macro_range, check, coefficients
- kind: decision
- logged: v0.5.0 · 2026-12-21

The round's rule: nothing below 18 years from any input. MPFB's age axis runs 1 year at 0, 11 at 0.1875, 25 at 0.5 and 90 at 1 (MakeHuman's published scale; our conversion is linear between those points), so 18 years is 0.34375. The floor is applied where the macro is read, so a shape, a solve, a blend or a slider cannot go under it; a direct weight on a child corner component is refused by `check` and ignored by `coefficients`; the slider table refuses an age slider starting below 18. form3d-bodies 0.3.0 drops the baby corners from the data. Child corners stay because an 18 to 24 year old is MakeHuman's blend of its child and young corners. MHR has no age axis; its identity is an adult PCA and heights start at 145 cm through the slider. A raw `Options::height_m` is not floored: an adult proportioned body at any scale is not a minor.

## MPFB2 joint rotations through the parameter transform
- refers-to: src/eval.rs :: standing, posed_locals
- kind: decision
- logged: v0.5.0 · 2026-12-21

The shoulder slope needs a rest rotation of the clavicles on MPFB2, which has no target for it. Rather than a new field on `Shape` (a breaking change for struct literals), the data pack gives MPFB2 a parameter transform with one rotation channel per joint and axis, and frg-body uses any body's transform instead of only MHR's. With a 0.2.0 pack nothing changes (MPFB2 has no transform there); with 0.3.0, `Pose::parameters` also work on MPFB2, a channel the pose lane can use.

## the blend

### rest offsets close what the global values cannot (P-015)
- refers-to: src/blend.rs :: Blended::offsets, Blended::joints, BodyModel::blend, normalised_joints, OFFSET_FLOOR_MM
- kind: fix
- logged: v0.15.0 · 2026-12-21

Round 4's replay (unit region-blend, MHR, a donor with five identity components moved) found that an arms blend at 1.0 moved the arms 0.84 of the donor's 1.8 mm while the torso moved 2.4 mm, and a head blend moved the head 0.21 mm and the rest 0.24 mm. Root cause: MHR's 45 identity components each act across the whole body, so no setting of them changes one region alone; the least-squares fit can only trade the region against the rest. The fit stays as it was (the shape is still the best the model's own values can do), and `blend` now also returns the remainder as rest-space offsets: per mesh vertex, the region-masked target minus the fitted body, both at the default stature, divided by the fitted body's scale into model units; per joint, the same with each joint's region weights (from `region_of_joint`), so a region that grows moves its pivots too and skinning bends at the right place. `evaluate_layered(shape, pose, options, offsets, joints)` applies them (the path frg-layers already uses). Additive: two new fields; `shape`, `rms_mm` and `max_mm` mean what they did; both lists are empty when the shape meets the target within 0.05 mm (MPFB2's regional controls usually do). Replay with the offsets applied: 41 of 51 before, 51 of 51 after; at ratio 1.0 the arms blend now moves the arms 1.73 of 1.8 mm and every other region at most 0.27 mm (before 2.4 mm); the head blend moves the head 0.12 mm (to the donor's 0.13) and the rest at most 0.05 mm; whole-body blends are unchanged. An app must store the offsets with the blended shape (a shape alone does not carry them): a join for FormCharacter and FormSculpt. No new method (a residual layer), so the patent entry is unaffected.

### clippy at the pinned toolchain
- refers-to: src/pack.rs :: Block::add_to, Reader::u32s, Reader::f32s, Reader::block, BodyModel::from_bytes
- kind: fix
- logged: v0.15.0 · 2026-12-21

The integrator ran `cargo clippy -- -D warnings` (Rust 1.99.1, `rust-toolchain.toml`) on every crate 0.15.0 changed. Clippy 1.99's `chunks_exact_to_as_chunks` names the sixteen `chunks_exact(n)` reads of the F3BODY pack; they are `as_chunks::<n>()` now (stable since 1.88, the workspace's `rust-version`), which gives the same whole chunks and drops the same remainder, as arrays, so the byte reads take `from_le_bytes(*c)` without the fallible conversion and vectors come from `Vec3::from_array`. Same values from the same bytes. CI does not run clippy; the release does.

### the fit
- refers-to: src/blend.rs
- kind: decision
- logged: v0.5.0 · 2026-12-21

Spec 1.3 describes Creator coefficients blended by region and projected to the global basis; ours have no per-region coefficients, so the projection works on surfaces. Regions come from each vertex's strongest influence (neck and head, arms from the upper arm down, legs from the thigh down, the rest torso), softened by 8 passes of neighbour averaging. A value whose displacement energy is at least 90 % in one region is mixed with that region's weights; the global values are fitted by Gauss-Newton (6 steps, damping 0.02 of each column's diagonal towards the weighted mean, step halving up to 8 times when the cost does not fall). Bodies are compared at the default body's stature with the floor at zero: MPFB2's macros change the stature in native units, and mixing raw positions left the donors themselves 78 mm from the target. Measured with two slider bodies (full and feminine against muscular, masculine, large head): one donor returns itself exactly; 50/50 is within 2.4 mm rms on MPFB2 and 0.15 mm on MHR; head and legs from one, torso and arms from the other, 13 mm rms on MPFB2 (its shape space is mostly global macros) and 3.2 mm on MHR.

## patents
- refers-to: src/eval.rs, src/blend.rs, src/sliders.rs
- kind: rationale
- logged: v0.5.0 · 2026-12-21

Nothing in this version is a skinning, deformer, corrective, relaxation, hair or soft-tissue method: skinning still goes through `frg_drive::lbs` unchanged, `evaluate_layered` only moves the rest body and joints before it, and sliders and blending produce shape values. No patent search was needed under the round's rule; form3d law 9 is not engaged. (0.17.0: MHR's own pose corrective network, which this crate only evaluates, is now off by default for a patent reason; see the first entry.)

## what is not there yet
- refers-to: crates/frg-body
- kind: todo
- logged: v0.5.0 · 2026-12-21

A local MHR forearm and face response (region masks over the identity, or MHR expression shapes as columns); per-region coefficients for MPFB2's blend beyond its regional controls; the four-influence weight reduction and pose limits (frg-pose and frg-weights' lanes); a slider for MPFB2's breast firmness (the table drives cup size, point, and pectorals).
