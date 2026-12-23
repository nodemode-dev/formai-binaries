# HASHOUT_LOG · frg-tissue

Living context log for `crates/frg-tissue/`. In-code comments stay near zero; the reasons, the choices and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
crates/frg-tissue/
├── src/lib.rs       the public surface
├── src/fem.rs       materials, linear tetrahedra, our Neo-Hookean energy, small-strain stiffness blocks
├── src/sparse.rs    3x3 block sparse matrix, block Jacobi preconditioned conjugate gradients
├── src/prism.rs     two layers of prism tetrahedra under a surface patch, vertex normals
├── src/body.rs      body soft-tissue regions and the implicit Euler solver
├── src/atlas.rs     the F3ANAT reader (form3d-anatomy's skull, landmarks, cables)
├── src/register.rs  skull registration: similarity by Horn's quaternion method, then a thin-plate warp
├── src/face.rs      the facial cage, linear elasticity, tension-only cables, the quasi-static solve
├── src/brow.rs      the reduced brow model
```

## Table of contents

- patents · what was searched, what is in force, and how each method here differs
- the crate · why a new crate; its dependencies; no I/O
- src/body.rs · implicit Euler, not XPBD; the energy; the regions; the constants; what is not there yet
- src/register.rs · landmark pairs with tissue depths; similarity then warp; the back and sides of the head
- src/face.rs · the cage; the sliding layer; cables spread over an area; the solve; fading outside the cage; constants
- src/brow.rs · the reduced model
- what is not there yet

## patents

### what was searched, what is in force, and how each method here differs
- refers-to: src/body.rs :: SoftTissue::step; src/fem.rs :: neo_hookean; src/face.rs :: FaceTissue::solve; src/brow.rs; src/register.rs
- kind: decision
- logged: v0.12.0 · 2026-12-20

Searched Google Patents and the web on 20 December 2026 (EST) for granted claims on soft-tissue simulation with Neo-Hookean energies, position-based and XPBD solvers, facial tissue over a skull with muscles, and anatomy transfer. Statuses and expiry dates are Google Patents' own estimates, not legal conclusions; this is an engineering record, not clearance (PLAN_full_scope.md section 6).

- US 11,270,041 B2, Nvidia, "Position-based dynamics simulation" (Macklin, Mueller, Chentanez; priority 2017-09-25; active, expiry about 2040-04-06). Claim 1 is the XPBD loop on particles: predict a position, compute an incremental constraint force from the constraint's accumulated force (the Lagrange multiplier), the incremental position change from it, add both to running totals, update the estimate, derive the next position and velocity, render. The lane brief and the spec name "stable Neo-Hookean XPBD per Macklin and Muller 2021", which runs exactly that loop, so XPBD is not used. Body tissue here is implicit Euler: each step minimises the incremental potential (inertia plus elastic energy) by Gauss-Newton iterations with conjugate gradients and a line search on the true energy. There are no per-constraint multipliers, no accumulated or incremental constraint forces and no constraint projection. Implicit Euler by energy minimisation is the textbook method (Baraff and Witkin 1998; Martin et al. 2011 "Example-based elastic materials" for the variational form; Sifakis and Barbic 2012 course notes for FEM).
- US 10,366,184 B1, Pixar, "Stable neo-hookean flesh simulation" (Kim, de Goes, Smith; priority 2018-03-30; active, expiry about 2038-03-30). Independent claims 1, 11 and 20 require an energy that includes a length-preserving term, volume-preserving terms without singularities, and an origin barrier term (claim 5 gives the log(I_C + 1) barrier), minimised to pose a surface mesh that is rendered; claim 6 adds clamping the Hessian's negative eigenvalues per iteration. Our energy is mu/2 (I_C - 3) + lambda/2 (J - alpha)^2 with alpha = 1 + mu/lambda (the rest-stable shift that makes F = I stress-free; derived here from P(I) = 0), with no origin barrier term, so it lacks an element every independent claim requires. The solver takes no eigen-decomposition: the Hessian is the Gauss-Newton one (the constant mu term plus lambda times the outer product of the volume gradient), positive semidefinite by construction, which is also clearly different from claim 6.
- US 9,251,618 B2, Pixar, skin and flesh with finite elements, biphasic materials and rest state retargeting (active, expiry about 2034-01-30). Claim 1 simulates skin sliding over an animated target with two constraint forces per node. Nothing here slides skin over a target with node constraint forces; body tissue holds its deep layer to the skinned body, and facial tissue is quasi-static.
- US 10,297,065 B2, Disney and ETH, enriching blendshape rigs with physical simulation (active, expiry about 2037-03-03). Claims need a blendvolume rig complementing a blendshape rig with per-sample shape and material properties. No blendvolume rig or per-sample material here.
- US 11,875,504 B2 and US 11,393,150 B2, Weta Digital and Unity (active, to about 2041 and 2040): muscle strain caches from an actor's facial scans fed to a learned muscle-to-skin model, and a rig built from scans and a muscle model. Our cables are physical tension-only springs in a finite element cage, driven by activations; nothing is learned and no scans are used.
- US 2020/0302687 A1, Ziva Dynamics, animation-ready anatomy by interpolating several template anatomies in skin correspondence: an application, not granted when checked. Our registration fits one atlas to one head by a similarity and a thin-plate warp through landmark pairs; there is no interpolation between templates, no skinning weights and no pose data.
- Searches for granted claims on tension-only muscle cables, quasi-static facial muscle activation (Sifakis et al. 2005 is a paper, no patent found) and reduced brow models found none in force.

Methods are from published sources: Macklin and Mueller 2021 and Smith, de Goes and Kim 2018 for why an energy without a log barrier stays stable under inversion (we keep only the polynomial terms, which is the published "stable" form minus the patented barrier); Bonet and Wood, Nonlinear Continuum Mechanics, for the stiffness blocks; Horn 1987 for the quaternion absolute orientation; Bookstein 1989 and Duchon for thin-plate splines (the 3D kernel r); Murty and Yu, and Cottle et al., for the linear complementarity problem the brow model solves with projected Gauss-Seidel. Law 9's deformer guardrails are untouched: nothing here skins, blends dual quaternions or runs delta mush.

## the crate

### why a new crate; its dependencies; no I/O
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-tissue
- kind: decision
- logged: v0.12.0 · 2026-12-20

The plan (PLAN_full_scope.md, form3d 0.12.0) names `frg-tissue` for body and facial soft tissue. It starts at the pack version it first ships in, 0.12.0, like the other crates form3d wrote itself. Dependencies are the workspace's: frg-body (the bodies, regions by joint role, `rest_standing`), frg-facesolve (the head, its skin and markers; its `Lu` for the warp), glam, serde and serde_json. No new crates.io dependency and no licence row. Bytes in (`SkullAtlas::from_bytes` takes form3d-anatomy's F3ANAT), values out; no clock, no threads, no randomness, so the same input gives the same output on every target, wasm32 included.

## src/body.rs

### an external load input, one way, and the garment-fit patent (round 5's tissue load item)
- refers-to: src/body.rs :: SoftTissue::step_loaded, SoftTissue::pressure_forces, SoftTissue::advance, LOAD_SHARE
- kind: decision
- logged: v0.15.0 · 2026-12-21

The round asked for a garment pressure input to the body tissue only if a method clearly different from US 11,675,935 B2 exists. Read on Google Patents on 21 December 2026 (EST): Vital Mechanics Research Inc, "Methods and systems for computer-based prediction of fit and function of garments on soft bodies", priority 2018-06-13, granted 2023-06-13, active, anticipated expiry 2039-06-13. Its independent claims (1, 4, 8, 16) all obtain a body model and a garment representation and simulate their interaction so that the body is deformed by the garment and the garment by the body, then display both; claim 1 optimises an energy over both with non-penetration constraints through an intermediate implicit surface built from the body's outer surface; claims 4 and 16 constrain the body mesh against an inner implicit body surface with interior vertices sliding under a coupling energy; claim 8 adds a frictional pseudo-potential and a per-contact frictional impulse bounded by the friction coefficient times the contact multiplier. Ours is clearly different: frg-tissue never holds or sees a garment, solves no contact, builds no implicit surface, has no friction and optimises only its own tissue energy; the load is a given external force per skin node, held constant over a step exactly like gravity (it enters the implicit Euler inertial target, y = x + h v + h^2 (g + f / m)), and the deep layer is carried by the posed body (held, no sliding). `step_loaded` takes forces in newtons per body vertex of the region; `pressure_forces` turns pascals into those forces from each vertex's share of the current skin triangles' area along the inward normal. It is one way: an app computes the pressure from its own garment solve (FormFabric's) and passes it in; feeding the tissue's result back into a joint garment-and-body optimisation with contact constraints is what the patent claims, and no form3d crate does it (apps must not either; noted for the integrator). Safeguard: our energy has no inversion barrier (the stable Neo-Hookean form, see the patent entry above), so a large constant load could press a node through the deep layer; each skin node's load is capped at what its own stiffness (the diagonal block of the linear stiffness along the load) would yield to over its tissue depth (`LOAD_SHARE` 1). Checked on MHR's belly at 1.75 m, one second at 1/60 s: 0, 1, 2 and 4 kPa (a tight waistband is about 2 to 4 kPa) give a mean inward skin offset of 0.03, 1.54, 2.68 and 2.91 mm and a deepest of 0.65, 4.4, 8.9 and 13.6 mm (tissue depth 35 mm); 8 and 20 kPa stay at the cap; without the cap 4 kPa had collapsed a node by 0.4 m. `step` is unchanged (it is `step_loaded` with no load). This is an engineering record, not legal clearance.

### implicit Euler, not XPBD
- refers-to: src/body.rs :: SoftTissue::step
- kind: decision
- logged: v0.12.0 · 2026-12-20

See patents: XPBD's accumulated-multiplier loop is claimed until about 2040, so each step minimises E(x) = sum m/(2h^2) |x - y|^2 + sum V psi(F) over the free nodes, y = x + h v + h^2 g. Three Gauss-Newton iterations, each a block Jacobi conjugate gradient solve (60 iterations at most, relative residual 1e-4) and a backtracking line search on E (halving up to ten times; a step that cannot lower E ends the step). Velocity is (x_new - x_old) / h, damped by 1 / (1 + c h) with c = 6 per second. Implicit Euler damps on its own; the extra rate stops slow wobble after a jump. Measured on both default bodies at 1.7 m: a region settles under gravity in about 10 steps with the conjugate gradient work falling to a few iterations once still; after a jump from rest to the stride pose, peaks of 16 to 70 mm (thigh largest) die to 2 to 6 mm within half a second. 30 steps of the largest region (thigh, 3,906 tetrahedra) take about 0.07 s in a release build.

### the energy
- refers-to: src/fem.rs :: neo_hookean, cofactor
- kind: decision
- logged: v0.12.0 · 2026-12-20

psi = mu/2 (I_C - 3) + lambda/2 (J - alpha)^2, alpha = 1 + mu/lambda: stress-free at rest, finite and smooth for every F including inverted ones (no 1/J or log J), so a collapsed tetrahedron pushes back instead of blowing up. The I_C part's Hessian is constant (mu V g_a . g_b), assembled once as a block matrix; the volume part's Gauss-Newton Hessian is lambda V c c^T per element with c the cofactor times the shape gradients, applied matrix-free.

### the regions
- refers-to: src/body.rs :: region, REGIONS
- kind: decision
- logged: v0.12.0 · 2026-12-20

Nine regions (breasts, glutes, belly, thighs, upper arms) as smooth bells of weight, found on each body from its joint roles and its own spacings, so they work on MHR and MPFB2 and on any shape: breasts round the frontmost chest point of each side (radius half the shoulder half-span), glutes round the backmost seat point (1.1 hip half-spans), belly round the frontmost midline point below the ribs (1.2), thighs and upper arms along their segment (bell on the axial coordinate, the upper arm on its back half). The weight sets the tissue depth (depth times floor + (1 - floor) w, floor 0.25 so no element is flat) and, under 0.12, holds the skin to the body; the patch border is held too, so the tissue fades into the body with no step. Deep nodes always ride the posed body (skin position minus the posed normal times the depth).

### the constants
- refers-to: src/body.rs :: TissueSpec::for_region
- kind: decision
- logged: v0.12.0 · 2026-12-20

Ours, chosen from published adipose and glandular stiffness ranges (about 0.5 to 25 kPa) and tuned on renders and numbers of both default bodies: depths 4.5 cm breast, 4 cm glute, 3.5 cm belly, 3 cm thigh, 2 cm upper arm; outer layer 1.5 kPa, inner 4 kPa, Poisson 0.45, density 1000 kg/m^3; layers meet at 45 % of the depth. Rest sag under gravity comes out 2 to 5 mm. The body's rest shape already includes gravity, so an app that wants no rest sag runs a few steps at rest and treats that as its zero, or passes zero gravity.

## src/register.rs

### sanity limits on a registration (P-027)
- refers-to: src/register.rs :: similarity_checked, SCALE_RANGE, register
- kind: fix
- logged: v0.15.0 · 2026-12-21

`similarity` (Horn's closed form) answers any point sets, so degenerate or extreme input registered silently: round 4's replay (unit photo-fit-core) gave a scale of 1000 where the reference refuses with a message an app can show (case 7), and a far-shifted view (case 8). `similarity` is unchanged (law 7); `similarity_checked` refuses fewer than three matched points, non-finite points, a source or destination that is one point or one line (its largest distance off the line through its centroid and farthest point below a millionth of its size), a scale outside the caller's range (default `SCALE_RANGE`, 0.2 to 5, for point sets in the same units) and, when the caller gives one, a translation longer than a limit. `register` now uses it for both of its fits, so a skull atlas that does not fit a head is an error naming the body; checked on form3d-bodies 0.3.0 with form3d-anatomy 0.1.0: MHR registers at scale 0.949 and MPFB2 at 0.903, as before. Replay with the checked form (same units, translation limit 10 frame units for normalised photo coordinates): 4 of 4 before (cases 7 and 8 were not comparable), 6 of 6 after (both refused). Our words, not the reference's.

### landmark pairs with tissue depths
- refers-to: src/register.rs :: register
- kind: decision
- logged: v0.12.0 · 2026-12-20

Each atlas landmark (form3d-anatomy) names the `frg-facesolve` marker it lies under and the soft-tissue depth there; its target is the marker's skin vertex moved inward along the skin normal by that depth. The markers are found on each base's default body, so the pairs need no authoring per base and follow a shaped head (positions come from `rest_standing` of the shape in use).

### similarity then warp
- refers-to: src/register.rs :: similarity, Registration::map
- kind: decision
- logged: v0.12.0 · 2026-12-20

Horn's closed form gives the best rotation (largest eigenvector of the 4x4 matrix, by Jacobi sweeps), then the least-squares scale and translation. The rest of the misfit goes to a thin-plate warp in 3D (kernel r, with an affine part) through the similarity-mapped landmarks, smoothed by 0.004 on the kernel diagonal so 16 points cannot fold the vault; it is solved by frg-facesolve's `Lu`. Measured: the warp brings every pair within 0.3 to 2.6 mm on both bases (1 to 15 mm after the similarity alone).

### the back and sides of the head
- refers-to: src/register.rs :: register
- kind: decision
- logged: v0.12.0 · 2026-12-20

Opisthocranion and the euryons have no face marker; after a first similarity from the face pairs, each takes the head skin vertex nearest the ray out of its roughly placed point (backwards, or sideways), then all pairs are fitted again. Without them the warp leaves the vault free and the skull can poke out of the back of the head. On MHR the back of the head did not yield a vertex (its head skin set ends before the occiput in that direction), so MHR registers on 15 pairs.

## src/face.rs

### the jaw: mandible nodes follow the face rig's lower jaw, counted once
- refers-to: src/face.rs :: FaceTissue::mandible, rest_map, jaw_displacement, solve_jaw, solve_from, JawCount
- kind: decision
- logged: v0.14.0 · 2026-12-20

The integrator's join for 0.14.0 (made in the export lane): the cage held its bone-attached deep nodes at zero, so an opening jaw did not move the tissue over the mandible. Additive: `FaceTissue::new` now records which held deep nodes are attached to the atlas bone named `mandible` (the closest skull vertex lies in that bone's run) and a map from the model's rest space and units, where frg-facesolve's `JawMotion` lives, to the cage's metres (a uniform scale and translation fitted by least squares over the cage's skin vertices, the same construction frg-mouth's `Placement::rest_map` uses), so `JawMotion::total` reaches the cage as it reaches the lower teeth. `solve_jaw` prescribes those nodes' displacement as non-zero held values (the Newton solve starts from them and the conjugate gradients never move held nodes, so they stay exactly where the jaw puts them). The rule against counting the jaw twice: with `JawCount::Rig` (the default; MHR's expressions and frg-facesolve's jaw edits already move the skin with the jaw) the cage first follows the jaw elastically with every cable slack (one linear solve with the held values on the right), the cables take their lengths in that state as their rest (the rig's jaw pose already holds the muscles' state, so the jaw's stretch of a cable is not a pull), and the offsets returned are only the change from that follow; with `JawCount::Tissue` the whole displacement is returned with cables measured from the neutral face, for a skin nothing else moves with the jaw. `solve` is unchanged: it is `solve_from` from zero with the neutral lengths. Checked in scratch on form3d-bodies 0.3.0 with the form3d-anatomy 0.1.0 skull and a 12 degree jaw edit: MHR LOD 1 has 506 of 3,761 held nodes on the mandible (moved up to 16.5 mm), MPFB2 256 of 2,665 (24.0 mm); `solve_jaw` with an identity jaw equals `solve` exactly; the tissue-counted opening moves the skin up to 17.2 mm (MHR) and 26.2 mm (MPFB2); rig-counted with no activation returns 0.0000 mm, and a brow cable at 0.8 gives the same offsets with and without the open jaw (9.18 and 5.07 mm). A first version kept the neutral cable lengths under `JawCount::Rig` and returned 5.4 and 17.9 mm with no activation, the passive stretch of the lower-face cables by the jaw, which is the double counting the rule is there to remove.

### the cage
- refers-to: src/face.rs :: FaceTissue::new, CageSpec
- kind: decision
- logged: v0.12.0 · 2026-12-20

Columns are the head skin vertices in front of the head joint less 0.15 head heights, whose closest skull point lies within 40 mm and behind the skin (the skin normal points away from it), and that are not inside the mouth (behind the mouth corners by more than 3 mm, between the nose base and chin markers, within 1.15 times the mouth's half-width); that leaves out the mouth bag, the back of the skull and the ears. The mouth rule came from a check that found an inner-cheek vertex 17 mm behind the lips moving 31 mm under a frown. Each column runs from the skin to 92 % of the way to its bone point, two layers meeting at 40 %. Deep nodes within 18 mm of bone are held; farther ones (nose, lips, cheeks over the buccal space) are free and move with their neighbours. Small-strain linear elasticity (outer 10 kPa, inner 25 kPa, Poisson 0.45), assembled once; a tiny anchor (1e-4 of the mean diagonal) keeps islands with no held node from drifting. On the default heads: MPFB2 2,912 columns and 30,349 tetrahedra, MHR 4,271 and 47,197, built in about 0.15 s.

### the sliding layer
- refers-to: src/face.rs :: CageSpec::areolar, areolar_from_m
- kind: decision
- logged: v0.12.0 · 2026-12-20

With every deep layer stiff and held, frontalis only sheared a few millimetres of forehead and the brow did not move (a render showed the lift stopping above the brow). Anatomically the scalp, forehead and brow slide on the loose areolar layer under the galea, down over the brow ridge. Inner elements whose columns all lie over the cranial vault (frontal, parietal, occipital, temporal bones of the atlas) and above 8 mm below the registered supraorbital points take a 1.5 kPa areolar material, from 8 mm below the bony brow points up. With it (and the spread and fairing below), full frontalis lifts the brow markers 9.1 mm on MPFB2 and 11.3 mm on MHR.

### cables spread over an area
- refers-to: src/face.rs :: Embedded, FaceTissue::new
- kind: decision
- logged: v0.12.0 · 2026-12-20

A cable point attached to one tetrahedron gave a pin-prick pull. Each point now picks the column its registered position lies nearest (distance to the column's segment), takes its depth fraction in that column (interpolating the skin, middle and deep nodes), and spreads over every column within 13 mm (scaled by the registration) with weights (1 - r^2)^2, normalised. At 9 mm a form3d-view render showed the skin crumpling round the brow and mouth-corner insertions. The point is the weighted mean of those nodes, so the force lands on a patch the size of a muscle insertion. Cable stiffness 25 N per unit strain at relative stiffness 1 gives about 1 to 4 N at full activation, the right order for facial muscles.

### the solve
- refers-to: src/face.rs :: FaceTissue::solve, Cable
- kind: decision
- logged: v0.12.0 · 2026-12-20

Quasi-static: minimise 1/2 u^T K u + sum k/(2 L0) max(0, L - L0 (1 - c a))^2 over the free nodes. Tension-only: a slack cable adds nothing, a stretched one pulls whether or not it is activated, so a passive muscle resists being stretched by its neighbours. Newton iterations with the exact cable Hessian (the k/L0 outer product of the length gradient plus the tension's geometric term per segment, both positive semidefinite) and conjugate gradients, line search on the energy, stopping when a step moves less than 1e-8 m (4 to 6 iterations, 0.2 to 1.6 s on the default heads in a release build). Checked on both heads: zygomaticus major lifts, widens and draws back the mouth corners (about 9 mm at the marker on MPFB2, 7 mm on MHR), corrugator pulls the brows in and down and the forehead marker down 2.3 and 4.7 mm, one side's frontalis leaves the other brow within 0.04 mm, symmetric activations give symmetric results within the atlas's own asymmetry. A form3d-view render of neutral, brows up, frown (corrugator, procerus, depressor anguli oris) and smile (zygomaticus, levator labii, risorius) on both heads reads as those expressions; on MPFB2, whose lips have few vertices, all six smile cables at full activation together stretch the lips unevenly (activations near 0.5 are the working range).

### fading outside the cage
- refers-to: src/face.rs :: FaceTissue::offsets
- kind: decision
- logged: v0.12.0 · 2026-12-20

Offsets are rest-space, in model units, for `BodyModel::evaluate_with`, so tissue edits pose with the body like frg-facesolve's layers. Vertices outside the cage next to it take the mean of their set neighbours times (R - r)/(R - r + 1) per ring r over R = 4 rings, a linear fade to zero, so the cage's edge leaves no step. Then 8 passes of frg-facesolve's `fair` (strength 0.5, hinge-weighted so lid and lip creases smooth along themselves) over every vertex the solve or the fade set: the tetrahedra carry no bending stiffness of the skin, and without it the render showed ridges at cable insertions. It smooths the displacement layer only, never posed positions, so law 9's delta mush rule is not engaged.

## src/brow.rs

### the reduced model
- refers-to: src/brow.rs :: BrowModel
- kind: decision
- logged: v0.12.0 · 2026-12-20

The brow cables (frontalis medial and lateral, corrugator, procerus, upper orbicularis oculi: 9) linearised at rest: per cable one solve of K U = -dL/dx (conjugate gradients to 1e-7), the cable compliance matrix C_ji = dL_j/dx . (-U_i), and per call the tension-only problem t = kappa max(0, s - C t) (kappa = k / L0, s the activated shortening) by projected Gauss-Seidel, then the brow is sum t_i U_i. Building takes about 1 s (MPFB2) to 3 s (MHR); a call is microseconds plus the sum. Against the full solve for full frontalis the brow markers agree within 0.4 mm on MPFB2 (9.0 to 9.3 against 9.1 to 9.3 mm up) and 1.5 mm on MHR (12.7 against 11.2 to 11.5); the full solve stays the reference for large activations, where the linearisation drifts.

## what is not there yet

- refers-to: crates/frg-tissue
- kind: todo
- logged: v0.12.0 · 2026-12-20

Collision of body tissue with the body or garments (the skin layer can pass inside the body under a large jump); tissue on the jaw (the mandible's deep nodes are held at the neutral jaw, so jaw opening from the face lane does not drag the cage yet: join with the face lane's jaw rotation by moving the mandible's held nodes); per-region material maps from the body's fullness (the body lane's sliders could scale depth and stiffness); a GPU path. Rest sag is not pre-compensated.
