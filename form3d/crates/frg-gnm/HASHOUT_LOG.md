# HASHOUT_LOG · frg-gnm

Living context log for `crates/frg-gnm/`. In-code comments stay near zero; the reasons, the choices and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
crates/frg-gnm/
├── src/lib.rs        the public surface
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

- patents · the pose correctives regressor: not applied, not carried
- src/eval.rs · exactly the reference; how it was checked; what the v4.0 weights do not use
- src/pack.rs · F3GNM, read whole, no quantization
- src/mesh.rs · triangles, UDIM, groups
- src/openxr.rs · the conversion, in double precision from sparse bases
- src/sampler.rs · GNM's decoders, our latent draw
- src/face.rs · the markers; the face mask; the basis; the rig table
- src/attach.rs · the placement; the cut; the band; the seam; posing; the constants
- what is not there yet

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

Our 72 controls drive MHR's expression shapes, whose names are the XR_ANDROID_face_tracking set in camel case; GNM's OpenXR head names the same set in snake case. The table is ours, one row per control, generated once from frg-facesolve's `controls.json` by that renaming and checked by hand: 66 controls map one to one; the four `lip_close_*` controls (MHR's `lipsToward_LT` and siblings) share OpenXR's single `lips_toward` at 0.25 each; nostril flare, nostril narrow and the nasolabial fold have no OpenXR shape and are reported by `unmapped_controls` (a non-zero value on them is an error, as on a base without the shape). Sides checked on the data: `eyes_closed_l` acts at x = +0.034, `mouth_left` moves +x 17 mm, so `_l` is the character's left as in frg-facesolve. The five tongue shapes are reached by their OpenXR names directly. Opposed pairs and the eye channel table are frg-facesolve's (read through `opposed_controls` and `eye_channel_controls`, added there for this). On the full head the OpenXR weights go through `OpenXrToHead`; measured for the built-in poses, the full head differs from the OpenXR head by 0.5 to 1.2 mm rms on the skin (at most 9.4 mm, at the lip corners in the smile). The gaze turns GNM's eye joints (yaw about +y, pitch about -x, in the head's rest frame): asked yaw 20 and pitch 10 degrees, the left pupil points at 20.1 and 9.7. `jaw_open` (`jaw_drop` 0.9) moves the lower teeth 15.5 mm (14.1 down) and the upper teeth 0.00 mm. frg-facesolve's millimetre jaw edits need a jaw joint GNM does not have, so `GnmRig::params` refuses a non-zero one.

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
