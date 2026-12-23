# HASHOUT_LOG · frg-hairsim

Living context log for `crates/frg-hairsim/`. Code comments stay near zero; the reasons, the choices, the sources, the patent record and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
frg-hairsim/
├── Cargo.toml        form3d's own crate, version 0.10.0
└── src/
    ├── lib.rs        the public surface
    ├── band.rs       a banded Cholesky factor
    ├── sim.rs        Params, HeadPose, Colliders, Report, Sim: the step
    └── shake.rs      the scripted shake test
```

## Table of contents

- form3d 0.17.1 · hair held by its length lets go where the body comes to it; what was tried and dropped; patents
- form3d 0.16.0 · the dynamics limits met (second pass), its patent record and measurements; stretch held in fast swings; colliders that move; the patent record for the changes; what was measured
- the crate as a whole · why a new crate; what it depends on
- patents · what was searched, what is in force, the method chosen and why it is clearly different
- src/sim.rs · the head frame and inertia; the forces and their constants; the implicit step; contact; hair-to-hair contact; hold, mass ramp, pin and balance; the clippy allowance
- src/band.rs · why banded and exact
- src/shake.rs · the test
- what was checked
- what is not there yet

## form3d 0.17.1

### hair held by its length lets go where the body comes to it
- refers-to: src/sim.rs :: Sim::advance, reached, clearance, touching, REACH, Strand::weigh
- kind: fix
- logged: v0.17.1 · 2026-12-22

The integrator's table found the blunt bob torn open on the nod: one span at 462 % on MPFB2 and 124 % on MHR, a style 0.16.0's table never ran. Five of 408 guides, all at the nape. A trace of one: it is 6.2 cm long, just past the length that is carried whole, so stations 0 to 21 of 24 rode with the head and two were free. When the head tips back the held part was driven up to 18 mm into the neck; the free tip collided as it should and stayed outside, and the span between them opened. `Report::penetration` reads free stations only, so it said 3 mm.

Now a guide lets go at the first held station the body comes to (inside the contact margin, and nearer than it was authored), back to its own hold or that station, whichever is lower, and stays free until `reset`; `set_rest` keeps the state. Gathered hair (a pin) never lets go below its own hold. A held end can still be inside the body, because a root at the low nape goes into the neck with the head, so a second rule: no station is asked to stand further off the body than the held end's own distance plus 0.8 of the strand between them (`REACH`). Without it the tear only moved to the root (883 %). `Report::penetration` still measures against the plain allowance, not the relaxed one.

Which guides may let go: those whose stations sit further apart than the contact margin, 3.5 cm and longer. Letting every guide go broke the shortest (buzz: 171 % on the shake, 107 ms a step); keeping everything up to 6 cm held left the bob's 4 to 6 cm nape hair 16 mm inside the neck. Shorter hair still rides with the head and can sink into the skin of the neck by up to its own length.

After, on the nod: the bob's worst span is 30 % on MPFB2, over 10 % in 4 steps of 1/120 s (34 before). Counting held stations too, which the report leaves out, 31 of its 408 guides went more than 2 mm into the neck and 25 more than 10 mm; now 6 and 2. The deepest is still about 21 mm, at the low nape where the root itself goes in with the head. On MHR the worst span is 20 %. The whole table is in the CHANGELOG.

### tried and dropped: the velocity guard inside the solve
- refers-to: src/sim.rs :: Sim::advance, GUARD_DEPTH
- kind: rationale
- logged: v0.17.1 · 2026-12-22

The first suspect was the guard against tunnelling, which sets one particle's speed after the solve, where its springs cannot answer. It did fire every substep on the caught stations. Holding those particles inside the solve instead, in up to four more solves, left the worst span at the same 462 %: the neighbour was a held station and could not move. With the release in place it made no difference either, so the guard is as it was.

### patents
- refers-to: src/sim.rs
- kind: decision
- logged: v0.17.1 · 2026-12-22

One web search on 22 December 2026 for a strand's rigid part released on contact. The nearest patent it gave, Disney's US 9,262,857 (a multi-linear hair or clothing model learned from simulations, with its collision handling), is a different thing: ours is the per-guide force solve recorded below, and which stations are held is a count. No constraint, no projection. A short search and an engineering record, not clearance.

## form3d 0.16.0

### short hair is carried, not simulated
- refers-to: src/sim.rs :: Sim::set_rest, RIGID_LENGTH, FREE_LENGTH
- kind: decision
- logged: v0.16.0 · 2026-12-22

The short coils (guides of 3 to 4 cm) were not among the seven styles measured first. Run later they failed: 3.5 % stretch still, 40 % and 12 mm on the nod, at 250 ms a step. A 4 cm guide has 24 stations 1.6 mm apart, as close as the contact margin, so the solver spends its substeps on spans too small to matter. The cause was not chased further, because hair that short is stiff for its length and visibly moves with the head: a guide up to 6 cm is held whole, and from 6 to 9 cm its hold draws back to its own value. The choice is per guide, so a cut with a long top and clipped sides changes over without a seam.

### the stretch spring and the substeps, tuned on the styles the first table missed
- refers-to: src/sim.rs :: K_STRETCH, MAX_SUBSTEPS, SUBSTEP_TRAVEL, SUBSTEP_SPAN, Sim::step
- kind: fix
- logged: v0.16.0 · 2026-12-22

Before the change: MPFB2 nod, locs 12 % and twists 15 %; MHR nod, pixie 17 %, slicked back 18 %, mullet 36 %. Two causes. The twists' worst span stretched the same 15.5 % at every step size, so it was the spring giving way: it is 1.8e7 now (was 6e6), which the implicit, exactly solved step carries without a smaller step. The locs and the partly free short strands did depend on the step: the split now allows 4 mm a substep (was 6), or two fifths of the strand's own span where that is less (a 7 cm strand's spans are 3 mm), and up to sixteen substeps (was eight). Measured with these final values: long straight and pixie in all five motions on both heads, mullet's shake and nod on MHR; worst 6.7 %. Twists' nod on MPFB2 (6.8 %) and the afro's fast turn and nod on MHR (3.9 %) were measured with the same spring and sixteen substeps but before the span rule. The other rows in the lane notes were measured with the older values and not run again: the round ended there, so they are not proof of the final values.

### the round's dynamics limits met: what was wrong and what changed (second pass)
- refers-to: src/sim.rs :: touching, Sim::advance, K_CONTACT, GUARD_DEPTH, CONTACT_PASSES; ../frg-groom/src/field.rs :: Field::in_box_closed, row_winding; ../frg-groom/src/head.rs :: Head::field, Head::body, Head::whole; ../frg-groom/src/recipe.rs :: tied
- kind: fix
- logged: v0.16.0 · 2026-12-21

The first pass left the bar failing: MHR high ponytail 5.7 % at rest and 31 to 64 % in motion, MHR long straight 46 % in the 60 degree swing, MHR long curls 43 % on the nod, MPFB2 long straight 14 to 20 % in the fast turn, and the two braids 108 % at rest. A scratch program (not committed) found the worst span of every run, its step, its station's distances to each collider, and ran each case with colliders, hair-to-hair contact or gravity switched off. The causes, in order of size:

1. The upper-body field was inside out under the shoulders. Its sign was the facing of the nearest triangle, and where MHR's relaxed arm sinks into the torso, or deeper than the triangles near the box reached, the nearest surface faced the wrong way: 4 to 6 cm inside the shoulder read 40 to 60 mm outside. Braids authored over the shoulder sat inside the body, and a strand crossing that sheet was thrown 2 cm in a step. frg-groom now signs both fields by counting the body's surfaces along each grid row, each by its facing (a winding number; a row whose crossings do not close keeps the old rule), from the whole closed mesh.
2. The body field held a copy of the head at rest, and the head field the shoulders. Particles below 2 cm under the head joint met the body field, whose face stays where it was while the head turns; MPFB2's mouth and chin are 3 to 5 cm under its head joint, so hair in front of a turned face hit the face of the unturned head (the MPFB2 fast-turn and nod cases). frg-groom now gives `Head::field` the head alone and `Head::body` the body without the head (each the closed body's field, called outside wherever the other part is nearer), and keeps the old whole field as `Head::whole` for growing. `touching` uses each field wherever its grid holds the point, with no height split.
3. The ponytail's band was not a station. Stations spread at equal arc length over the whole strand straddled the band, so the tail turned about a point short of it; and the strand was thinned as one path, which dropped the start of the tail where hair from the crown doubles back at the band, so its stations ran in a straight line through the head (rest stations 33 mm inside it, pushed out by the contact every step). frg-groom now gives a gathered strand a station exactly at its band, with the hold reaching it, and thins the way to the band and the tail apart.
4. The velocity guard. It set a particle's normal velocity after the solve, where the springs could not answer it in that step: a tip striking the head at 3 m/s was stopped while its neighbour went on (44 to 52 % on an afro tip in the 60 degree swing), and a station authored a few millimetres inside a rough collider was pushed out every step (the braids at rest). Contact now does that work inside the solve: the penalty spring is 1e6 per unit mass (was 4e4, which let a 3 m/s tip sink 15 mm before it acted), a particle whose velocity would carry it inside the margin within the step gets the same spring at its current depth (outside, so it only brakes a particle that would cross), and a strand whose solved velocities bring a new such particle is solved once more with it. The guard acts only past 4 mm under a station's allowance, against tunnelling.
5. Hair-to-hair contact ran after the solve; it now removes approaching velocity before it, so the springs answer it in the same step (long layers' fast turn 7 % to 3 %).
6. The body field's floor. Its grid ended 62 cm under the head joint, and MPFB2's 60 to 68 cm curls hang past that (MHR's head joint sits higher against the scalp, so the same style stayed inside). A tip leaving the grid met the spine and arm capsules instead, whose surface is not the field's: it found itself up to 2 cm inside one and was thrown (26 % stretch and 22 mm on the nod, 10 % and 10 mm on the shake). frg-groom's grid now reaches 96 cm under the head joint, 42 cm to each side and 36 cm behind, and `touching` takes capsules only where no body field is given, so a particle never changes from one surface to another. The same nod is now 2.4 % and 3.6 mm.

Kept: the force-based linearised backward Euler step per guide, solved exactly by the banded Cholesky factor, axial damping and substeps as below; positions still only advance by solved velocities.

### the patent record for the second pass
- refers-to: src/sim.rs; ../frg-groom/src/field.rs
- kind: decision
- logged: v0.16.0 · 2026-12-21

Searched on 21 December 2026 (Google Patents through web search and fetch). An engineering record, not legal clearance. Contact: EA US 10,984,573 B2 (priority 2018, listed active) claims predicting a collision between a point and a triangle from their displacements projected on the separating direction and, under a threshold, generating a collision constraint that prevents penetration; ours has no primitive pair and no constraint: a particle's distance-field value and its velocity along the field's gradient decide whether a penalty force enters the force-based solve. NVIDIA US 12,216,969 B2 (filed 2020) claims a preconditioned gradient descent on a primal energy with contact constraints; ours is one exact banded factor per guide. A penalty applied to particles whose velocity predicts contact within the step is the repulsion of Bridson, Fedkiw and Anderson ("Robust treatment of collisions, contact and friction for cloth animation", SIGGRAPH 2002). Field sign: Frantic Films US 7,098,907 B2 (rays cast from each voxel in several directions, the sign by majority vote) is listed expired; Sony US 7,555,163 B2 (priority 2004, listed active) claims storing intersection intervals along grid lines and computing signed distance values at a cell's corners from them; ours takes distances from the exact closest triangle (the closest point transform as before) and uses the row crossings only for a sign, by the winding number (Bærentzen and Aanæs, "Generating signed distance fields from triangle meshes", IMM technical report 2002-21; Jacobson, Kavan and Sorkine-Hornung, "Robust inside-outside segmentation using generalized winding numbers", SIGGRAPH 2013). No XPBD, no position projection, nothing from the patents listed below.

### what was measured, second pass
- refers-to: src/sim.rs; src/shake.rs
- kind: rationale
- logged: v0.16.0 · 2026-12-21

The scratch program ran the seven styles the round asked for (long straight, long curls, high ponytail, braids, high bun, afro, long layers) on both heads with `Head::field`, `Head::body` and the capsules at default settings: 2 s still (the worst span over the second second), the default shake, the fast turn, the violent turn and the nod (worst span over the whole run from the authored state, settling included). The table is in the lane notes; every case is within 2 % still and 10 % in motion. The high bun holds its whole length (hold 1), so it does not move.

### stretch held in fast swings
- refers-to: src/sim.rs :: Sim::step, Sim::advance, K_STRETCH, K_STRETCH_DAMP, MAX_SUBSTEPS, SUBSTEP_TRAVEL; Cargo.toml :: version
- kind: decision
- logged: v0.16.0 · 2026-12-21

Round 5's bar: stable at 1/120 s, at most 2 % stretch on a still head and 10 % in a fast swing. 0.10.0 measured 1.8 % at rest and 15 % (long hair) to 48 % (ponytail tail) in the shake. Three changes, all inside the same force-based, linearised backward Euler step: span-1 springs 6e6 instead of 2e6 per unit mass; an axial damping force on span-1 springs, -c ((v_i - v_j) . u) u with c = 1e4 per unit mass, with its h c u u^T term in the same banded matrix (the damping forces of Baraff and Witkin 1998, section 4), so stretching velocity is damped while bending and swinging are not; and substeps: a step of 1/120 s is split into 2, 4 or up to 8 equal substeps along the head's path (rotation by spherical interpolation) when the head turns faster than 3 rad/s or moves faster than 0.6 m/s, when any particle moved more than 6 mm a substep in the last step, or when the last step stretched a span more than 3 %; a calm step stays one. The step's contract (one call per 1/120 s, positions from solved velocities) is unchanged. The crate moves to version 0.16.0.

### colliders that move
- refers-to: src/sim.rs :: touching, HEAD_DOWN_TO, BODY_UP_TO, MAX_PUSH
- kind: fix
- logged: v0.16.0 · 2026-12-21

Measured with the shake test on a long straight groom: with no colliders the worst stretch was 2 %; with colliders 15 to 600 %. Three causes, each fixed: the upper body and capsules stay in the world while the particles live in the head frame, so in the head frame they move at -(w x x) - R^T v; contact damping, friction and the velocity guard now use the particle's velocity relative to the collider (it used the absolute one, so a turning head drove the shoulders through the hair). The head field's grid ends inside the shoulders, and a particle crossing that edge met a surface the other side did not have; the head field now counts only above 2 cm below the head joint and the upper-body field only below it, and capsules only outside both fields (they were rough and doubled the true surface). A station authored inside a rough collider carried that allowance wherever it swung; the allowance is now no deeper than 5 mm. The velocity guard may push up to 4 m/s (0.6 before) so a fast collider cannot pass through.

### the patent record for the changes
- refers-to: src/sim.rs
- kind: decision
- logged: v0.16.0 · 2026-12-21

Rechecked against the claims listed under "patents" (21 December 2026): the step is still a force-based implicit integration of velocities by one linear solve per guide per substep. No estimated position is projected (US 7,616,204), no constraint multiplier is accumulated (US 11,270,041, XPBD), no follow-the-leader correction (US 9,785,729), no projected Gauss-Seidel contact or preconditioner (US 9,443,341). Damping forces and substepping are textbook parts of implicit cloth and hair integration (Baraff and Witkin 1998). No XPBD.

### what was measured
- refers-to: src/sim.rs; src/shake.rs
- kind: rationale
- logged: v0.16.0 · 2026-12-21

A scratch program (not committed) ran library styles on both heads with the head field, upper-body field and capsules at default settings: 2 s at rest, the default shake (30 degrees, 1.6 Hz), a fast turn (45 degrees, 2 Hz, peak 565 degrees per second), a violent turn (60 degrees, 2.5 Hz) and a nod (25 degrees, 2 Hz). The numbers are in the lane notes. Cost on this shared two-core machine: 15 to 25 ms a calm step for 440 guides without hair-to-hair contact and about 50 ms with it (the contact grid is most of it), two to four times that while substeps run; on a desktop core about a fifth of that, so real time needs the guide count cut to about 150, hair-to-hair contact off, or the step run off the frame on its own thread through `frg_core::host`.

## the crate as a whole

### why a new crate
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-hairsim
- kind: decision
- logged: v0.10.0 · 2026-12-21

The full-scope plan (sections 3 and 5.1) puts hair dynamics in a new crate `frg-hairsim` for form3d 0.10.0, version 0.10.0 like the pack's other own crates. Behaviour from the clean-room spec section 5.3 (guides on the CPU at 1/120 s, stretch and bending at spans 1, 2 and 4, a rest-target pull rising toward the root and with stiffness, inverse mass ramping in from the hold point, wind, colliders of body proxies and a scalp field, follower contact, balance pins, the shake test, the exposed parameters and their ranges and defaults). The method is not the spec's: see patents.

### what it depends on
- refers-to: Cargo.toml :: dependencies
- kind: rationale
- logged: v0.10.0 · 2026-12-21

frg-groom (guides, fields, capsules), glam and serde: no new crates.io package. No I/O, no clock (time is a step count), no threads.

## patents

### what was searched, what is in force
- refers-to: src/sim.rs
- kind: decision
- logged: v0.10.0 · 2026-12-21

Searched on 21 December 2026 (Google Patents through web search and fetch), before the step was written. Claims read, and their status as Google Patents lists it (its status is an assumption, not a legal conclusion):

- US 11,270,041 B2, "Position-based dynamics simulation", NVIDIA, priority 2017-09-25, listed active to about 2040. Claim 1: particles with a current position and velocity, an estimated next position, an incremental constraint force magnitude computed from the constraint's total (accumulated) force, an incremental position change from it, both added to running totals, the estimate updated, then the next position and velocity, and rendering. This is extended position-based dynamics (XPBD, Macklin, Muller and Chentanez 2016). The spec's method is XPBD; the coordinator also relayed this finding from the tissue lane.
- US 7,616,204 B2 (from US 2007/0085851), "Method of simulating dynamic objects using position based dynamics", NVIDIA (from AGEIA), priority 2005-10-19, listed active to 2027-08-14. Claim 1 as summarised: an estimated next position from current position and velocity, the estimate adjusted by constraints, then the next position and velocity; claim 16 adds Gauss-Seidel projection onto stretching and bending constraints for cloth. This covers plain position-based dynamics broadly.
- US 9,785,729 B2, "Technique for simulating the dynamics of hair", NVIDIA, priority 2012-12-14, listed active to 2034-11-02: dynamic follow-the-leader (predict positions, adjust by constraints and the anchor, velocity from the particle's own and the next particle's correction).
- US 9,443,341 B2, "Efficient and stable approach to elasticity and collisions for hair animation", DreamWorks, priority 2014-02-03, listed active to 2034-11-04: bounding-box trees of kinematic and dynamic objects, an elasticity preconditioner, projected Gauss-Seidel for contact normal and friction force magnitudes, Cholesky back-substitution for positions, continuous collision from the second iteration.
- US 9,449,417 B1, "Artistic simulation of curly hair", Pixar, priority 2010-03-04, listed active to 2034-03-19: torsion reference vectors computed from a proxy (smoothed) curve pose, a target torsion direction, torsion force from it.
- US 8,803,887 B2, "Computer graphic system and method for simulating hair", Disney, priority 2009-05-04, listed active to 2032-01-28: hair as an incompressible fluid on a grid (divergence-free velocities, FLIP) with separate collisions.
- Implicit integration of springs (Baraff and Witkin, "Large Steps in Cloth Simulation", SIGGRAPH 1998) and the treatment of compressed springs (Choi and Ko, "Stable but Responsive Cloth", SIGGRAPH 2002): no patent in force was found; any from 1998 to 2002 would have run out by 2022.
- A Pixar talk, "Holding the Shape in Hair Simulation" (Iben et al. 2019), describes shape holding; no granted patent on a rest-target pull was found.

### the method chosen and why it is clearly different
- refers-to: src/sim.rs :: Sim::step
- kind: decision
- logged: v0.10.0 · 2026-12-21

A force-based mass-spring chain per guide integrated by linearised backward Euler for velocities (Baraff and Witkin 1998), springs at spans 1, 2 and 4 with the transverse stiffness of compressed springs dropped (Choi and Ko 2002) so the system stays symmetric positive definite, solved exactly once per step by a banded Cholesky factor; positions then move by the new velocity. Contact is a penalty spring with viscous tangential friction inside the same linear solve, with a velocity guard after it. It differs from each live claim in its required steps:

- XPBD (US 11,270,041): no constraint force or Lagrange multiplier is computed, accumulated or kept; there is no estimated position, no incremental position change and no running total. Velocities come from forces by one linear solve.
- PBD (US 7,616,204): no estimated next position is formed or adjusted by constraints; the new position is x + h v from the solved velocity, never a projected estimate, and velocity is never derived from a position difference; no Gauss-Seidel constraint projection.
- Follow-the-leader (US 9,785,729): no position prediction or anchor-constrained adjustment, no velocity correction from the next particle.
- DreamWorks (US 9,443,341): no bounding-box trees, no elasticity preconditioner, no projected Gauss-Seidel for contact force magnitudes, no continuous collision iterations; contact is a fixed penalty term in the one linear solve.
- Pixar curly hair (US 9,449,417): no torsion springs, no reference vectors, no proxy curve; bending is distance springs at spans 2 and 4.
- Disney (US 8,803,887): no grid, no fluid solve.

This is an engineering record, not legal clearance (plan section 6). If the owner or counsel wants XPBD itself, it waits for both NVIDIA patents; nothing here needs it.

## src/sim.rs

### the head frame and inertia
- refers-to: src/sim.rs :: Sim::step, HeadPose
- kind: decision
- logged: v0.10.0 · 2026-12-21

Particles live in the head frame, where the authored stations and the head field are fixed. The head's motion enters as inertial forces from the poses the app passes each step (finite differences of rotation and translation): minus the origin's acceleration, the angular acceleration term, Coriolis and centrifugal, all scaled by `inertia` (0 carries the hair rigidly, 1 is physical, up to 2.5 exaggerates), which is how the spec's inertia parameter acts. Gravity and wind are world directions turned into the head frame. Body capsules are in the world and the upper-body field is measured from where the head frame was at rest, so both are carried into the head frame each step.

### the forces and their constants
- refers-to: src/sim.rs :: K_STRETCH, K_BEND, K_TARGET, K_TARGET_FLOOR, K_BALANCE, WIND_ACCEL, Params
- kind: decision
- logged: v0.10.0 · 2026-12-21

Per unit mass: span-1 springs 2e6 s^-2 (stiff enough that the weight of a 50 cm strand stretches its first span under 1 %; 4e4 stretched it 25 %); spans 2 and 4 at 2.4 / ((1 - stiffness) 0.18 + 0.002), divided by the span (the spec's compliance law turned into a stiffness, scaled to our units); a zero-length pull to the authored station of 900 stiffness (1 - t)^2 + 1.5, times (1 + 4 pin); damping c = -ln(1 - damping) / dt, so the spec's per-step damping value means the same at 1/120 s; wind 6 m/s^2 times the wind value, gusting as 0.65 + 0.35 sin + 0.12 sin of two frequencies with a per-guide phase, stronger toward the tip. The spec's ranges and defaults are kept: inertia 0 to 2.5 (1.15), stiffness 0 to 1 (0.68), damping 0.01 to 0.3 (0.055), wind 0 to 1.5. Tuned with the shake test on library styles on both heads.

### the implicit step
- refers-to: src/sim.rs :: Sim::step, spring_hessian
- kind: rationale
- logged: v0.10.0 · 2026-12-21

(M (1 + h c) + h^2 H) dv = h (f - h H v), H the stiffness (springs, the target pull, contact), x' = x + h (v + dv). Stations up to the hold are kinematic (they stay at the authored station, which is fixed in the head frame) and drop out of the system; their springs still act on the free neighbours.

### contact
- refers-to: src/sim.rs :: Colliders, touching, K_CONTACT, FRICTION_DAMP, MARGIN
- kind: decision
- logged: v0.10.0 · 2026-12-21

Colliders are the head field (head frame), the upper-body field and body capsules (spec 5.3: scalp field and body proxies), each field used only inside its grid. A particle closer than 1.5 mm gets a penalty spring of 4e4 s^-2 along the outward direction and a viscous tangential friction of 60 times the friction value, both inside the implicit solve; a velocity guard afterward stops a particle from crossing half the margin in one step (at most 0.6 m/s of push). Contact applied only after the solve, the first version, left strands draped over a ridge stretched 20 to 40 % at rest, because the solve and the push undid each other every step. The margin never exceeds a station's authored clearance less 0.5 mm, so the authored groom is always a valid state: capsules are rough and some authored hair sits inside them, and a rest that the colliders reject made the rest pull and the contact fight forever.

### hair-to-hair contact
- refers-to: src/sim.rs :: Sim::hair_contact, CONTACT_RADIUS
- kind: decision
- logged: v0.10.0 · 2026-12-21

The spec's follower contact pairs, on guides: particles of different guides within 6 mm (found through a grid of that cell) lose their approaching relative velocity along the line between them, in proportion to the contact value and how close they are, averaged over each particle's pairs. Only approaching velocity is removed, so guides authored close together are not pushed apart at rest (a positional push distorted dense styles); without the averaging, a ponytail's tail, where every guide meets, gained energy and ran away.

### hold, mass ramp, pin and balance
- refers-to: src/sim.rs :: Sim::set_rest, Sim::rebuild, MASS_RAMP, K_BALANCE
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Spec 5.3: the inverse mass ramps from 0 at the hold point; here over 15 % of the length, floored at 0.05. A guide's pin raises its hold to at least 0.6 times the pin and its rest pull. Balance pins add support near the head (700 balance (1 - t / 0.45)^2 for t under 0.45) and leave the ends free. frg-groom gives an updo's strands a hold up to the band (a bun's whole length), so gathered hair does not swing.

### the clippy allowance
- refers-to: src/lib.rs
- kind: decision
- logged: v0.10.0 · 2026-12-21

`clippy::needless_range_loop` is allowed for this crate: the band factor and the assembly index several arrays by the same particle and degree of freedom, which reads plainer as index loops than zipped iterators.

## src/band.rs

### why banded and exact
- refers-to: src/band.rs :: Band
- kind: rationale
- logged: v0.10.0 · 2026-12-21

A guide is a chain of at most 23 free particles; springs at span 4 couple degrees of freedom at most 14 apart, so the system is a 69 by 69 band of half-width 14, and an exact Cholesky factor costs about 14,000 multiplications. Exact solves need no iteration count or tolerance and give the same answer on every target.

## src/shake.rs

### the test
- refers-to: src/shake.rs :: Shake
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.3: a scripted force over time. The head turns about an axis by an amplitude (30 degrees) at a frequency (1.6 Hz) under a sin^2 envelope for 1.5 s, with optional side-to-side travel, then holds still for 2 s; the hair feels it through the inertial forces. `run` returns every step's report: the largest span-1 stretch, penetration beyond the authored state, mean tip speed and mean tip distance from the authored station.

## what was checked

### the shake test on library styles
- refers-to: src/sim.rs; src/shake.rs
- kind: rationale
- logged: v0.10.0 · 2026-12-21

In a scratch program (not committed), on both heads with the head field, the upper-body field and the capsules, default settings. Long straight (440 guides): 2 s at rest leaves span-1 stretch at 1.8 % (MHR) and 1.0 % (MPFB2), tips 2.7 and 2.2 cm from the authored place; through the shake the worst stretch is 15 % and 14 %, the worst penetration beyond the authored state 1.9 and 1.8 cm, and the tips come back to rest (0.4 and 0.3 mm/s at the end). Long curls behave alike (11 to 14 % worst stretch). High ponytail: tips settle 6.0 and 3.9 cm from the authored place, worst stretch 48 % and 42 % in the tail during the swing; a low bun does not move. With no colliders the solver keeps stretch at 0.6 % under gravity and moves nothing without gravity. Frames before, during and after the shake were rendered with form3d-view and looked at: the hair swings to each side, stays on the shoulders and settles. A step costs about 25 to 55 ms for 420 to 440 guides on this shared 2-core machine.

## what is not there yet
- refers-to: frg-hairsim
- kind: todo
- logged: v0.10.0 · 2026-12-21

Real-time budgets: at 25 to 55 ms a step for 440 guides here, an app runs fewer guides, several steps per frame off the UI thread, or a coarser chain; a future version can run guides in parallel through `frg_core::host`. The ponytail tail stretches up to 48 % in the fastest swing; stiffer stretch springs near the band or substeps would hold it. Collisions with garments (FormFabric) and a GPU path (the spec's macro guides) are not here. Followers ride the simulated guides through `Sim::posed`; they do not collide on their own.

## porting settings (P-025)
- refers-to: src/sim.rs :: Params, Params::clamped
- kind: docs
- logged: v0.15.0 · 2026-12-21

Round 4's replay mapped the reference's hair settings (percentages) onto ours linearly; an app porting saved settings needs the same table. Our values are fractions and physical units, clamped by `Params::clamped`:

| Setting | Ours | A 0 to 100 % control maps to | Note |
| --- | --- | --- | --- |
| stiffness | 0 to 1 | percent / 100 | |
| damping | 0.01 to 0.3 | 0.01 + 0.29 x percent / 100 | below 0.01 the implicit step still damps |
| wind | 0 to 1.5 | percent / 100, up to 150 % | a strength, with `wind_direction` and `wind_frequency` (Hz) apart |
| inertia | 0 to 2.5 | percent / 40 | 0 carries the hair rigidly with the head |
| balance, friction, contact | 0 to 1 | percent / 100 | |
| gravity | m/s^2, world | not a percentage | default (0, -9.81, 0) |

The hair lane rebuilds this crate for 0.16.0; it should carry this table forward with its own ranges.
