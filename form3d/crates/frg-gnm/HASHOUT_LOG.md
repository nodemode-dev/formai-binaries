# HASHOUT_LOG · frg-gnm

Living context log for `crates/frg-gnm/`. In-code comments stay near zero; the reasons, the choices and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
crates/frg-gnm/
├── src/lib.rs        the public surface
├── src/adult.rs      the adult range of an identity and of a sculpted layer on it: six proportions, the checks, the pull back
├── src/mouth.rs      GNM's own teeth, gums and tongue as frg-mouth meshes with its tints
├── src/pack.rs       the F3GNM reader, sparse components, the sampler decoders
├── src/eval.rs       bind pose, joints, forward kinematics, skinning, normals, landmarks
├── src/mesh.rs       triangles, texture coordinates, UDIM tiles, vertex groups, components, the render mesh
├── src/openxr.rs     the OpenXR head to full head conversion
├── src/sampler.rs    the identity and expression samplers, the seeded normal generator
├── src/geom.rs       boundary loops, the neck plane
├── src/face.rs       face markers, the face for frg-facesolve, the face rig
├── src/attach.rs     a GNM head joined onto a body's neck
├── data/controls.json  our face controls on the OpenXR names
├── NOTICE.md         Google's notice for the ported code
```

## Table of contents

- src/adult.rs · the skin between the landmarks, and the body a head is used on (second review); sculpted layers and head sizes are held to the adult range too (review); adults only: what is known of the ages, the six proportions, the limits, where it is held
- the crate as a whole · inputs that do not fit are errors (review); the mouth lives here, not in frg-mouth
- src/mouth.rs · GNM's own teeth when the head is GNM
- patents · the pose correctives regressor: not applied, not carried
- src/eval.rs · exactly the reference; how it was checked; what the v4.0 weights do not use
- src/pack.rs · F3GNM, read whole, no quantization
- src/mesh.rs · triangles, UDIM, groups
- src/openxr.rs · the conversion, in double precision from sparse bases
- src/sampler.rs · GNM's decoders, our latent draw
- src/face.rs · the markers; the face mask; the basis; the rig table
- src/attach.rs · the placement; the cut; the band; the seam; posing; the constants
- what is not there yet

## src/adult.rs

### the skin between the landmarks, and the body a head is used on (second review)
- refers-to: src/adult.rs :: Measured, AdultPoints, without_similarity, RINGS, ADULT_SKIN_LIMIT, AdultScore::skin; src/eval.rs :: Evaluated; src/attach.rs :: BODY_SLACK, SKULL, GnmHead::fit, evaluate
- kind: fix
- logged: v0.17.0 · 2026-12-21

Two gaps. First, a childlike layer faded out within 3 to 10 mm of the ten landmarks passed with a score below the mean face's. Two readings were added. Each proportion is also taken with the landmark moved by the mean move of the outer skin 3 to 10 and 10 to 20 mm around it, and the worst counts. And the whole surface is read: the direction in which the identity space lowers the proportions fastest gives a move for every skin point; the parts of it that shift, turn or scale the head are taken out, and a head's own move is projected on it, at points on a 6 mm grid over the face and skull. It is scaled so that going that way by one unit of `score` reads one. The limit of 1.5 is above every one of 4,000 sampler draws (largest 1.37) and refuses about 1 in 500 of the unit-normal identities the proportions alone let through. In scratch, childlike layers of 6, 4 and 3 spreads (the first is the review's) are refused at every fade from 0 to 20 mm, the first two at 40 mm as well; one of 3 spreads passes from a 30 mm fade on, where little of it is left. Ordinary work passes: one sampled adult's whole shape sculpted onto another's is refused in 6 of 400 pairs, single strokes of up to 8 mm in 14 of 600, on heads that were at the edge already.

This is still no complete answer. Someone who means to can leave more adult skin around each landmark and use what lies between, and shape does not show age. The README says so.

Second, only `fit` held the head's size: a head fitted at 1.9 m and used on the body at 1.4 m made a figure 6.2 heads tall. `GnmHead` keeps the fitted body's height and the size of its own head (five markers on the skull, which no pose moves against each other) and refuses a body more than 1 or 3 percent off. A height slider therefore needs a new fit, 0.2 s. It also keeps the smallest and largest head that `SCALE_RANGE` allows and measures the evaluation given (chin to top, layer included), since a layer that scales the whole head has adult proportions. The range is taken from the identity without its expression: one that drew the markers together widened it. A fit at 1.4, 1.6, 1.75 and 2.0 m gives 8.05 heads on MHR and 8.35 on MPFB2, and 20 poses each evaluate.

`Evaluated` carries a sum over the bits of its vertices, joints and transforms in place of what was needed to measure it again. Any change since is refused, by `GnmHead::evaluate` as by `render_mesh`; before, `GnmHead::evaluate` took changes that stayed inside the range. The entry below describes the first version.

### sculpted layers and head sizes are held to the adult range too (review)
- refers-to: src/adult.rs :: Measured, Shape, AdultLayer, GnmModel::adult_score_with, check_adult_with, check_layer, adult_layer; src/eval.rs :: evaluate_with, check_evaluated, Evaluated; src/mesh.rs :: render_mesh; src/attach.rs :: SCALE_RANGE, GnmHead
- kind: fix
- logged: v0.17.0 · 2026-12-21

From an independent review of 0.17.0: only the identity was measured, so the offsets of an extreme identity, given to `evaluate_with` as a sculpted layer on the mean face, made a head scoring 3.78 where 0.75 is the limit, with no offset over 22.3 mm. Now the same six proportions are taken from identity and layer together, on the neutral rest head. The expression is left out (a dropped jaw or a closed eye would read as a proportion), and the head's top is the highest outer skin vertex once the layer is on, so raising the skull beside the crown vertex counts.

Refuse or bring back, as for identities: `evaluate_with` refuses, `adult_layer` scales the whole layer by the largest share that passes (bisection). Scaling the whole layer keeps the shape the person sculpted; cutting single vertices would tear it. On an identity already at the edge of the range the share can be 0 for a layer that goes further toward a child's proportions, and a layer that goes the other way passes whole. An unsculpted head takes none of this path, so evaluation without a layer is unchanged.

Three ways round it are closed. `Evaluated` carries what the check needs in a field of the crate's own and cannot be built outside it; `render_mesh` takes the `Evaluated` rather than loose positions and refuses one whose rest shape, transforms or positions were changed; `GnmHead::evaluate` measures the positions again. The re-checks allow 0.001 of slack for float32 rounding. `GnmHead`'s placement is read through functions, since a public scale could be raised after `fit`. `fit` refuses a scale outside 0.85 to 1.15 of the one all shared face markers give, whether it was asked for or came from a chosen subset of markers.

Checked in scratch on the gnm-head file: an identity 6 spreads along the steepest direction, given as offsets, is refused on the mean identity, on one at the edge of the range and on a sampler draw, uncapped and capped at 20 mm; 12 percent of it passes on the mean identity (0.31, share 1) and is refused on the other two (1.07 and 0.93), so the pair is what is measured. A 30 mm rise of the skull around the crown vertex is refused on all three. After `adult_layer` every one evaluates and renders. A precision layer from frg-facesolve (nose, chin and bridge strokes toward a child's face) scores 2.47 and is held to a 0.30 share. 600 posed, smiling sampler heads all pass `render_mesh`; an edge identity joins both bodies; altered evaluations and a scale of 1.5 are refused. 43 of the 48 reference sets are still bit for bit and 5 refused, as before. `adult_layer` and `evaluate_with` cost about 13 and 15 ms each.

Limits, honestly: ten landmarks and the top of the skull are what is measured, so a sculpt that keeps those points still and moves the skin between them is not seen, and `Joined` and `RenderMesh` are finished meshes an app can deform. frg-gnm's README tells apps to hold the rule there.

### adults only
- refers-to: src/adult.rs :: ADULT_MEASURES, ADULT_MEASURE_LIMIT, ADULT_SCORE_LIMIT, GnmModel::adult_score, check_adult, adult_identity, toward_adult; src/eval.rs :: GnmModel::check; src/sampler.rs :: IdentitySampler::decode; src/face.rs :: GnmFace::identity; ../frg-photofit/src/gnm.rs :: fit_gnm
- kind: decision
- logged: v0.17.0 · 2026-12-21

The round's rule: no body, preset or slider may produce a person under 18 (frg-body's log, "adults only", holds it for MHR and MPFB2 by an age floor). GNM has no age axis to floor. What is known: the model card and README say nothing of ages; the technical report (arXiv:2607.23687) gives about 5,000 captured people and shows their ages only as a figure, with no youngest age in the text; and GNM's own evaluation cards at the pinned commit group held-out subjects as 13-19, 20-35, 36-55 and 56+. So teenagers are part of what the model is measured on, and its identity space, a Gaussian over proportions, runs on past them: with every coefficient inside the published range of -3 to 3, the worst corner puts the eye line, the face's share of the head and the nose's length 7 to 14 spreads toward a child's. A coefficient limit alone is no protection.

So the limit is on what a face looks like. Growth from child to adult lengthens and deepens the face under a skull that is nearly full size early: a child's eyes sit lower on the head and are wider for the face, the face is short against the head and against its own width, the nose short and flat. `ADULT_MEASURES` is six such proportions on GNM's own landmarks and highest skin vertex, each with its value on GNM's mean face and its spread, one standard deviation of the identity space (from the basis, checked on 4,000 unit-normal identities). Published means for scale (Romanian children, Ogodescu et al., IJERPH 2021, PMC8156684): face height over width 0.75 at 3.5 to 6 years, 0.79 to 0.81 at 10 to 13, 0.81 at 13 to 14.5, against about 0.87 for adults, and nose length over width 0.30 at 3.5 to 5 and 0.35 at 11.5 to 14.5 against about 0.38 (the two adult figures are common anthropometry, not that paper's, and its landmarks are not quite GNM's, so read these as sizes, not limits): as shares of our spreads, a 4 year old is 2.4 and 3 away in those two and a 12 year old about 1.3 and 1.1. An identity is in range when no proportion is more than 2 spreads toward a child's and their mean is at most 0.75. Growth moves them together and adults vary them apart, which is why the mean carries most of the weight: an ordinary adult with large eyes or a short nose passes, a face with a 12 year old's means in all of them does not. GNM's own sampler gives a mean above 0.75 in 111 of 4,000 draws.

Held everywhere an identity enters: `evaluate` and `evaluate_with` refuse one outside (so nothing downstream, joined heads included, can draw it), `adult_identity` brings one inside (coefficients to -3..3, then the whole identity drawn along the line to the mean by the smallest amount that passes, found by bisection), and `GnmFace::identity` (sculpting), `IdentitySampler` and frg-photofit's `fit_gnm` go through it, the fit after every step. The sampler skips the -3..3 step, because the decoder's own coefficients reach 9 and clamping them would change two draws in three. The unchecked steps of the evaluation (`bind_pose`, `joints_bind`, `joint_transforms`, `skin_vertices`) are no longer public. There is no age control, no class or parameter that lowers age, and none may be added.

Checked: the corner of the coefficient box in the child's direction, the steepest direction, six random identities pushed 3.5 spreads along it and the two nearest sampler draws, all after `adult_identity`, rendered front and three-quarter beside the mean face: every one reads as an adult (shots5/gnm/adult-range-extremes.png; from left: the mean, the corner, the steepest direction, the steepest direction the other way; then the six; then the two draws). No proportion there is more than 1.8 spreads from the mean toward a child's. All 4,000 sampler draws evaluate. Limits, honestly: a 16 year old and an 18 year old overlap in every proportion, so no measure of shape can part them; this keeps heads to proportions adults have, and the app's wording and textures must do the rest. A layer sculpted on top is measured with the identity (the entry above). The spreads and limits are ours and can be tightened; loosening them is the owner's decision.

## the crate as a whole

### inputs that do not fit are errors (review)
- refers-to: src/eval.rs :: covers, normals, landmarks; src/mesh.rs :: render_mesh; src/geom.rs :: neck_plane; src/pack.rs :: product, Component, Rows; src/attach.rs :: AttachOptions::check, GnmHead::evaluate; src/face.rs :: undriven, markers, read_table; src/mouth.rs :: covers
- kind: fix
- logged: v0.17.0 · 2026-12-21

From an independent review. Functions that index arrays the caller supplies (`normals`, `landmarks`, `render_mesh`, `neck_plane`, `GnmMouth::meshes` and `tints`, `fit_gnm`'s points) panicked on a short one; they return errors now, and accessors asked for a vertex or joint there is not give an empty slice. `Component` and `Rows` keep their arrays to themselves, so only the checked reader can make one. The reader multiplies counts read from a file with overflow checks and no longer reserves memory by them, which matters on wasm32. `AttachOptions` with a zero band, a negative radius or a zero scale is refused instead of giving positions that are not numbers. `GnmHead::evaluate` refuses a GNM evaluation whose neck, head or translation moved, which would have turned the head twice. `markers` fails if two markers fall on one vertex, and the rig fails if its control table cannot be read, where both used to go on with less.

Built-in poses: `smile` carries `fold_deepen` and `anger` carries `nostril_flare`, which GNM's OpenXR set has no shape for, and the rig refused the whole pose. It now applies what exists and `GnmRig::undriven` names what a set of controls lost, so an app can say so; an unknown control name is still an error. All 18 poses apply on both heads. The evaluation itself did not change: of the 24 parameter sets per variant that were compared with GNM's own code, those inside the adult range (21 and 22) evaluate bit for bit as they did then.

The files that carry ported code say so at the top (`eval.rs`, `mesh.rs`, `openxr.rs`, `sampler.rs`, and `pack.rs` at the decoder), with Google's copyright and that they were changed, beside the list in NOTICE.md.

### the mouth lives here, not in frg-mouth
- refers-to: src/mouth.rs; Cargo.toml
- kind: decision
- logged: v0.17.0 · 2026-12-21

`GnmMouth` was first written in frg-mouth, which made frg-mouth depend on this crate, so form3d-export and every app that draws teeth built the GNM reader for an optional head. It only needs frg-mouth's mesh and tint types, so it moved here and the arrow turned round: frg-gnm depends on frg-mouth, and frg-mouth is as it was. frg-photofit still depends on this crate for `fit_gnm`; only apps that fit photographs link it.

## src/mouth.rs

### GNM's own teeth when the head is GNM
- refers-to: src/mouth.rs :: TeethSource, GnmMouth, GnmPart
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM's head comes with its own upper and lower teeth and gums and its tongue, statistical models of real dentitions (80 teeth identity components) moved by its expression basis: `jaw_drop` at 0.9 takes the lower arch 14 mm down and leaves the upper still, the tongue shapes move the tongue. Placing the procedural dentition in a GNM head would mean a second jaw model fighting GNM's, so when the head is GNM the app draws GNM's own parts: `TeethSource::for_head(true)` says which, `GnmMouth` cuts the three components out of GNM's mesh (each with its own compact vertex list and the GNM vertex behind each) and gives frg-mouth meshes at any GNM positions (an evaluation, or a joined head's GNM vertices) and vertex colours from frg-mouth's own `TeethLook`, `GumLook` and `TongueLook` (enamel on GNM's `teeth` group, warming toward the gum by height in the arch, gums and tongue in the same tones as the procedural ones). Nothing is placed or skinned here: the parts ride GNM's evaluation and, joined to a body, the body's head joint (`GnmHead`). Rendered with the jaw open and with the tongue out (shots5/gnm/face_jaw_teeth_tongue_openxr.png). The tongue is adapted from Salvador Medina's MIT-licensed meshes (NOTICE.md).

## patents

### the pose correctives regressor: not applied, not carried
- refers-to: src/eval.rs :: GnmModel::evaluate; ../../../form3d-gnm/convert.py :: LEFT_OUT
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM's `pose_correctives_regressor` (36 by 53,463) maps the joint rotation matrices minus the identity linearly to vertex offsets added to the bind pose before linear blend skinning. Checked first, before any code, as the lane brief asks. US 10,395,411 B2 (Max-Planck-Gesellschaft, priority 24 June 2015, active, anticipated expiry 12 August 2036) claims in independent claim 1 a method that obtains a template, applies a shape-dependent blend shape, applies a pose-dependent blend shape for static soft-tissue deformation and applies a blend skinning function; claim 22 the same on a medium; claim 12 adds rotation matrix elements, claim 3 learning from scans. US 11,017,577 B2 (same family, active, anticipated expiry 23 June 2036): claim 1 a system that applies a pose-dependent blend shape learned from body poses to a shape-specific template and generates the posed model, claim 14 the method with rotation about a rig joint; claims 7, 11 and 18 add linearity in the pose. EP 3314577 B1 is the European member of the family. None of these claims is limited to a full body. Applying GNM's regressor (a learned, linear, pose-dependent offset before skinning) would fall inside claim 1 of both US patents, so frg-gnm never applies it, has no code for it, and form3d-gnm does not carry the array (`convert.py` lists it as left out and records how many of its values are non-zero: none, in both v4.0 files). The loss is nothing: every value of the published regressor is zero, and the comparison with GNM's reference below includes its (zero) correctives. Identity and expression blend shapes and plain linear blend skinning are not pose-dependent correctives and are what GNM evaluates with the regressor off. Sources read: Google Patents pages of both US patents (claims and legal status, read 21 December 2026). form3d law 9 is not engaged: no delta mush, no dual quaternion.

For the owner (not this lane's code): frg-body has applied MHR's pose corrective network since form3d 0.3.0. Claim 1 of both patents does not require linearity or a particular network; whether MHR's non-linear correctives fall under them is a question for counsel. Recorded in the lane notes.

## src/eval.rs

### exactly the reference; how it was checked
- refers-to: src/eval.rs :: axis_angle, GnmModel::bind_pose, joints_bind, joint_transforms, skin_vertices, evaluate, normals, landmarks
- kind: decision
- logged: v0.17.0 · 2026-12-21

Ported from GNM's `gnm_common.py` and `gnm_xnp.py` (Apache-2.0, NOTICE.md): template plus the identity and expression bases; joints from the template joints plus the joint identity basis; Rodrigues' formula with the angle floored at sqrt(1e-8), as GNM does, so a zero rotation is exactly the identity; local transforms with the root's translation its position plus the global translation and every other joint's its offset from its parent; world transforms parent times local; linear blend skinning with per-vertex blended rotation and translation (R = sum w R_j, t = sum w (t_j - R_j p_j)). Sums run in double precision over the published float32 data, and positions are returned as float32. Checked in scratch against GNM's own NumPy backend (`gnm_numpy.GNM.from_custom_file` on the two v4.0 files, commit 84f17b6, run in a virtual environment outside the repository) on 24 parameter sets per variant: identity and expression from a unit normal (expression at half scale on the OpenXR head), every joint turned uniformly up to 0.35 rad per axis, translation up to 0.15 m, displacements from the template up to 0.25 m. Largest vertex difference 2.98e-8 m and largest head_sparse_68 landmark difference 4.39e-8 m on the full head; 2.98e-8 m and 4.23e-8 m on the OpenXR head. The reference applied its own (all zero) pose correctives in those runs. 24 evaluations take 0.7 s in a debug build.

### what the v4.0 weights do not use
- refers-to: src/pack.rs :: GnmModel::from_bytes
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM's code also supports a bone-aligned rotation frame, a deformation rig with helper joints and twist drivers (`gnm_deformation_rig.py`, read) and a skeletal identity mapping. Neither v4.0 file carries any of them (no `rotation_frame`, no `deformation_rig/` keys, no mapping; the bone orientations are identities), so GNM evaluates them world-aligned with plain skinning over the four control joints, and so does frg-gnm. `convert.py` refuses a file that carries them and the reader refuses a rotation frame other than world-aligned, so a later GNM release with a rig needs a new F3GNM format and code, not a silent difference.

## src/pack.rs

### F3GNM, read whole, no quantization
- refers-to: src/pack.rs; ../../../form3d-gnm/convert.py
- kind: decision
- logged: v0.17.0 · 2026-12-21

Every float is the published float32, bit for bit, so the evaluation can be exact; 16-bit quantization (as form3d-bodies does) was estimated at about 2e-6 m typical and 1e-5 m worst over 636 components, too close to the brief's 1e-5 m bar. Compactness comes from leaving out what is zero or derived: each basis component stores runs of the vertices it moves (zeros of either sign are dropped; adding a signed zero changes no sum), the triangles and their texture coordinates are derived from the quads by GNM's split (checked equal by the converter), the groups and the joint regressor are sparse. The full head is 64 MB (the published archive 54 MB compressed), the OpenXR head 40 MB. The reader checks every count, run and index against the META counts and returns an error, never a panic.

## src/mesh.rs

### triangles, UDIM, groups
- refers-to: src/mesh.rs
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM's triangles are every quad's (0, 1, 2) followed by every quad's (2, 3, 0) (found on the data, checked by the converter on both files). The UDIM table and the rule (a face takes the tile of the region all its corners lie in; overlaps and orphans are errors) are GNM's `gnm_udim.py`; GNM uses a fixed table so a region keeps its tile across variants. Group expressions follow `vertex_group_mask`: operators apply in order without precedence, threshold 1e-4. `render_mesh` splits at UDIM coordinates, so eye interiors and exteriors and both arches get their own vertices.

## src/openxr.rs

### the conversion, in double precision from sparse bases
- refers-to: src/openxr.rs :: OpenXrToHead::new
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM's converter solves t = (T'T + lambda I)^-1 T'S s with T the full head's and S the OpenXR head's expression bases restricted to the skin, the lower teeth and gums and the tongue without the upper teeth (its default when there is no `head` group), lambda 1e-4. We build T'T and T'S per vertex from the sparse components (each vertex adds the outer products of the components that move it), in double precision, and solve with frg-facesolve's Cholesky. 0.9 s in a debug build. Checked against GNM's `OpenXRToPCAConverter` on 20 random OpenXR weight vectors: the full head evaluated at our coefficients and at GNM's agree to below 1e-4 mm. The conversion itself is GNM's least squares: the converted full head differs from the OpenXR head by up to 16 mm at some vertex for those random weights (1.2 mm rms on the skin for the smile pose); it is a projection between two different bases, not exact.

## src/sampler.rs

### GNM's decoders, our latent draw
- refers-to: src/sampler.rs; src/pack.rs :: Decoder::predict
- kind: decision
- logged: v0.17.0 · 2026-12-21

The decoders are GNM's (five dense layers, ReLU but the last; identity: 64 latent plus 2 gender and 4 ethnicity values to 253; expression: 64 latent plus 20 classes to 383), run as GNM's `_MlpDecoder` does. On the same latent and condition vectors they agree with GNM's NumPy decoder to 4.8e-6 (identity) and 1.4e-6 (expression), float rounding (20 sets each). The latent is drawn by our seeded generator (SplitMix64 and Box-Muller), so a seed gives the same face everywhere, but not the face NumPy's generator gives for that seed; `decode` takes an explicit latent for anyone who needs GNM's draw. Class labels and the blend rules (weights normalised per list; an expression blend draws one latent per class and mixes them by the weights) are GNM's. The decoders were trained for the full head (GNM's README: the bases are unchanged from v3 to v4), so only `gnm-head.f3gnm` carries them. GNM's model card notes that the identity classes are binary gender and four broad groups that do not cover every identity or population; the README says so too.

## src/face.rs

### the markers
- refers-to: src/face.rs :: GnmModel::markers
- kind: decision
- logged: v0.17.0 · 2026-12-21

frg-facesolve finds its 23 markers on MHR and MPFB2 from the midline profile and width probes. On GNM the published head_sparse_68 landmarks (iBUG 68-point order: jaw 0 to 16, brows 17 to 26, nose 27 to 35, eyes 36 to 47, mouth 48 to 67) already name most of them, so we take the nearest outer-skin vertex (`skin_exterior`) of: nose bridge 27, nose tip 30, nose base 33, upper lip 51, mouth line the mean of 62 and 66, lower lip 57, eye the mean of the lid points 43, 44, 46, 47, brow 24, nostril 35, mouth corner 54, jaw 13. The forehead is the frontmost midline vertex 25 to 70 mm above the bridge landmark, the chin the frontmost midline vertex between landmark 8 and 12 mm below the lower lip (our chin is the prominence, landmark 8 the underside), the cheek the skin vertex nearest the centre of `left_zygomatic_region`, the ear the outermost vertex of `ears`, the head top the highest skin vertex. Left is +x (checked: landmark 0, the subject's right jaw, is at x = -0.075); the right side comes from GNM's own mirror indices. On the template the pairs mirror to within 0.2 mm.

### the face mask
- refers-to: src/face.rs :: GnmModel::face_mask, MASK_START_M, MASK_BAND_M
- kind: decision
- logged: v0.17.0 · 2026-12-21

The precision layer fades by frg-facesolve's `mask_factor` (full from 0.9). GNM's head joint weight was rejected as the mask: it is 0.6 to 0.8 along the jaw line, which would weaken sculpting there. The mask is a smoothstep of the height above the plane of GNM's open neck loop (Newell normal of the skin's bottom boundary), rising from 12 mm over 40 mm: every vertex from the jaw up is at 1 and 1,137 neck vertices are below 0.9, so the neck join (which a body attachment blends) is left alone.

### the basis
- refers-to: src/face.rs :: GnmModel::face, GnmFace
- kind: decision
- logged: v0.17.0 · 2026-12-21

The marker solve's basis is GNM's 170 head identity components (`head_000` on; 113 on the OpenXR head), unfaded over every vertex with a mask above 0, limit 3 (GNM's typical range). Unfaded, the solved coefficients are GNM identity coefficients, so an app adds them to its identity (`GnmFace::identity`) and the eyes, teeth and joints follow the identity as GNM defines it, instead of a rest-space offset layer. Measured: dragging the nose tip 4 mm forward and 2 mm down with the forehead, chin, bridge and both ears pinned moves it (0.01, -1.99, 4.00) mm, the pins 0.000 mm, every other marker at most 0.02 mm, largest coefficient 1.55; the solve sets up in 1.9 s in a debug build. A precision handle on the left cheek with offset (3, 0, 4) mm lands at (3.000, 0.000, 4.000) mm, moves 144 vertices, and leaves the mirror vertex still.

### the rig table
- refers-to: data/controls.json; src/face.rs :: GnmRig
- kind: decision
- logged: v0.17.0 · 2026-12-21

Our 72 controls drive MHR's expression shapes, whose names are the XR_ANDROID_face_tracking set in camel case; GNM's OpenXR head names the same set in snake case. The table is ours, one row per control, generated once from frg-facesolve's `controls.json` by that renaming and checked by hand: 66 controls map one to one; the four `lip_close_*` controls (MHR's `lipsToward_LT` and siblings) share OpenXR's single `lips_toward` at 0.25 each; nostril flare, nostril narrow and the nasolabial fold have no OpenXR shape and are reported by `unmapped_controls` (a value on them is left out and named by `undriven`; see "inputs that do not fit" above). Sides checked on the data: `eyes_closed_l` acts at x = +0.034, `mouth_left` moves +x 17 mm, so `_l` is the character's left as in frg-facesolve. The five tongue shapes are reached by their OpenXR names directly. Opposed pairs and the eye channel table are frg-facesolve's (read through `opposed_controls` and `eye_channel_controls`, added there for this). On the full head the OpenXR weights go through `OpenXrToHead`; measured for the built-in poses, the full head differs from the OpenXR head by 0.5 to 1.2 mm rms on the skin (at most 9.4 mm, at the lip corners in the smile). The gaze turns GNM's eye joints (yaw about +y, pitch about -x, in the head's rest frame): asked yaw 20 and pitch 10 degrees, the left pupil points at 20.1 and 9.7. `jaw_open` (`jaw_drop` 0.9) moves the lower teeth 15.5 mm (14.1 down) and the upper teeth 0.00 mm. frg-facesolve's millimetre jaw edits need a jaw joint GNM does not have, so `GnmRig::params` refuses a non-zero one.

## src/attach.rs

### the placement
- refers-to: src/attach.rs :: similarity, top_eigenvector, GnmHead::fit
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM replaces the body's head where the body's face was: the least-squares similarity (Horn's closed-form quaternion, the largest eigenvector of his 4 by 4 matrix by cyclic Jacobi rotations; the scale as the ratio of the rotated cross term to the source spread) from GNM's markers to frg-facesolve's markers on the rest body, over the 19 names both have (eyes, brows, mouth corners, jaw angles, ears, the midline points; not cheeks or nostrils, which sit differently on the three meshes). The scale is fitted by default (MHR 0.98, MPFB2 0.94 at 1.72 m) so the head keeps the body's proportions; `AttachOptions::scale` fixes it, for GNM's own metric size. Residual 5.4 mm rms on MHR and 7.2 mm on MPFB2: the faces differ, which is the point.

### the cut
- refers-to: src/attach.rs :: clip, AttachOptions
- kind: decision
- logged: v0.17.0 · 2026-12-21

One plane cuts both meshes: GNM's neck plane moved 65 mm up its normal, placed on the body. GNM's open neck reaches the shoulders (its bottom loop spans 26 cm across), and cuts at 30 and 50 mm ran into the trapezius, where the body's cross-section is not a neck (a cut at 30 mm left torn shoulder tops; the GNM loop landed 38 to 43 mm from the body's surface); at 65 mm the cut is in the mid neck on both bases (GNM's loop within 1.3 mm of the body's neck on MHR, 0.15 mm on MPFB2, before it is laid on it). Body triangles above the plane within 13 cm of the neck axis are removed (the head with its eyes, teeth and tongue, which are separate shells), those the plane crosses are clipped at the plane (new vertices interpolate their edge, so they pose with it); GNM's skin triangles below the plane are removed and crossing ones clipped; GNM's eyes, teeth and tongue are never cut.

### the band
- refers-to: src/attach.rs :: radii, lookup, GnmHead::fit
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM's neck and the body's neck have different sections. Around the body's neck axis (the plane normal through the body loop's centre, the forward direction from +z), the radius of both surfaces is sampled on 9 levels by 96 angles over the seam and band (the outermost hit of a ray from the axis on each slice). Each GNM band vertex keeps its angle and height and has its radius scaled by the body-to-GNM ratio there, fading with a smoothstep from 1 at the seam to none 30 mm up. Slopes match too, since the ratio is applied per height. The scale is radial only, so GNM's shape, its larynx and its skin flow survive, just sized to the body.

### the seam
- refers-to: src/attach.rs :: GnmHead::zip, GnmHead::evaluate
- kind: decision
- logged: v0.17.0 · 2026-12-21

First the GNM loop was snapped onto the body's cut loop exactly; the strip between them was then degenerate (zero width), which closed the T-junctions but left about 170 slivers whose facing was numerical noise. Now GNM is cut 2 mm above the body (`seam_m`) and each of its loop vertices is laid exactly on the body's own neck surface at that height (a ray on the body's slice there), so the strip is a real 2 mm band on the body's surface; the zipper merges the two loops by angle, and its winding is set against the kept body triangles' boundary direction. Seam normals: the body's vertices and cut vertices keep the body's own evaluated normals, GNM band vertices blend from the body surface normal at their binding to their own by the band weight, so the shading is continuous (a close-up at 0.3 m shows no line). Measured on the joined mesh: no open edge along the seam, no seam triangle facing against its vertex normals on MHR (rest and posed) and 3 of 828 on MPFB2 (sub-pixel, not visible); the other 32 such triangles are GNM's own (its template has the same 32, in the teeth and tongue folds).

### posing
- refers-to: src/attach.rs :: Binding, GnmHead::evaluate
- kind: decision
- logged: v0.17.0 · 2026-12-21

Every GNM vertex up to the band's top is bound to its nearest body triangle near the neck (barycentric point plus normal offset) on the rest body. Posed, it is the bound point on the posed body (positions and normals interpolated) blended by the band weight to the rigid head, which is the rest placement followed by the body's head joint (posed world matrix times the rest one's inverse). The seam follows the body's skinned neck exactly; above the band the head, eyes, teeth and tongue are rigid with the body's head joint, and GNM's own eye rotations and expressions ride inside it (expression changes fade out toward the seam with the band weight). No skinning code here: the body is skinned by frg-body, GNM by its own linear blend skinning; form3d law 9 is not engaged. Fit about 0.2 s, join 3 to 7 ms. Rendered front, side and three-quarter on both bases at rest and with the neck turned 26 degrees, tilted 14 and rolled 7 under the relaxed preset (`/home/claude/shots5/gnm/`), and with a sampled identity: no seam, gap or dark band.

### the constants
- refers-to: src/attach.rs :: AttachOptions::default, ANGLES, LEVELS
- kind: decision
- logged: v0.17.0 · 2026-12-21

`cut_m` 0.065, `seam_m` 0.002, `band_m` 0.03, `remove_radius_m` 0.13 were chosen on renders of both bases at 1.72 m (above). 96 angles (3.75 degrees, under 5 mm of arc on a neck) and 9 levels (one per 4 mm) keep the radius lookup within the GNM loop's measured 1.3 mm.

## what is not there yet

- refers-to: crates/frg-gnm
- kind: todo
- logged: v0.17.0 · 2026-12-21

UV-carrying output of the joined mesh (`Joined::sources` gives each vertex's origin, so an app maps GNM's texture coordinates and the body's itself); a joined `frg_core::Document` for skinned export; GNM's PCA-to-OpenXR mapper (a LiteRT model, not in the pack) and its eye-look converter; GNM's prediction models (image to parameters, `gnm/prediction`), which frg-photofit's landmark fit stands in for.
