# frg-gnm

Google's GNM Head v4.0 (Apache-2.0, Google LLC) in form3d: a high-fidelity statistical model of the human head with skin, eyeballs, teeth, gums and tongue. The crate reads the F3GNM files of the form3d-gnm data pack, evaluates identity, expression, joint rotations and translation exactly as GNM's own reference does, and joins a GNM head onto an MHR or MPFB2 body from `frg-body`. Library code only: bytes in, values out, no I/O, no clock, no threads, so it builds and runs on `wasm32-unknown-unknown`. Its code includes parts ported from GNM's Python code (Apache-2.0; `NOTICE.md`), and the model's tongue was adapted by Google from Salvador Medina's MIT-licensed meshes. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Data

The model is not inside the crate: an app downloads the form3d-gnm pack (`formai-binaries/form3d-gnm`, its own tag and record), checks it, and hands the bytes of `gnm/gnm-head.f3gnm` (253 identity and 383 expression components, the semantic samplers) or `gnm/gnm-openxr-head.f3gnm` (126 identity components and the 68 OpenXR-named expressions) to `GnmModel::from_bytes`. Both share one topology: 17,821 vertices, 17,662 quads (35,324 triangles) with texture coordinates, four joints (`neck`, `head`, `left_eye`, `right_eye`), six mesh components (`skin`, `left_eye`, `right_eye`, `upper_teeth_and_gums`, `lower_teeth_and_gums`, `tongue`) and 46 vertex groups. Metres, x to the head's left, y up, z forward (frg-body's axes).

## Evaluation

`GnmModel::evaluate(&Params)`: the template plus the identity and expression bases, the bind-pose joints from the joint identity basis, forward kinematics from axis-angle rotations (Rodrigues' formula with GNM's 1e-8 floor; the root's translation added), and GNM's linear blend skinning. `Evaluated` holds the posed vertices, area-weighted normals, the bind pose, the bind-pose joints and each joint's world transform. `evaluate_with` adds rest-space offsets (a sculpted layer) before skinning and refuses a layer that takes the head out of the adult range (below). GNM's pose corrective regressor is not applied and not carried: it is zero in v4.0 and the method is claimed by live patents (`HASHOUT_LOG.md`).

Checked against GNM's own NumPy backend at commit 84f17b6 on 24 random parameter sets per variant (identity and expression drawn from a unit normal, every joint turned up to 0.35 rad on each axis, translation up to 15 cm): the largest vertex difference is 3.0e-8 m and the largest landmark difference 4.4e-8 m, float rounding. (Five of those 48 random identities lie outside the adult range below and are refused now.)

## Adults only

form3d makes no person under 18. GNM publishes no youngest age for the people it learned from and measures itself on subjects from 13 years up, so its identity space reaches faces that are not adult. This crate keeps every head to adult proportions:

- The range: six facial proportions that growth changes (the eye line's height and the face's height over the head's, the face's height, the eye's width, the nose's length and projection over the face's width; `ADULT_MEASURES`). None may lie more than 2 spreads (standard deviations of GNM's identity space) toward a child's from GNM's mean face, and their average no more than 0.75. `adult_score` gives the numbers.
- `evaluate` and `evaluate_with` refuse an identity outside it. `adult_identity` brings one inside: every coefficient to -3..3, then the whole identity toward the mean face only as far as needed. Pass sliders and stored identities through it before evaluating; sculpting (`GnmFace::identity`), the identity sampler and frg-photofit's `fit_gnm` already do.
- The skin as a whole is read as well: at points spread over the face and skull, how far the surface has moved the way growing younger moves it, in the same units (`AdultScore::skin`, at most `ADULT_SKIN_LIMIT`, 1.5; the largest of 4,000 sampled adults is 1.4).
- A sculpted layer is measured with the identity under it. Each proportion is taken at its landmarks and from the skin 3 to 10 and 10 to 20 mm around them, and the worst counts, so a layer that leaves the landmarks where they are and changes the face between them is refused too. This is no complete answer: a layer made on purpose can keep an adult's proportions and a wide ring of adult skin at every landmark and still look young in the rest, and no measure of shape sees age. `evaluate_with` refuses one that takes the head outside; `adult_layer(&identity, &offsets)` gives the part the identity can carry (`AdultLayer`: the offsets, and `share`, 1 when nothing was held back). Pass the layer through it after every stroke, after every change of identity under it and on load. `adult_score_with` and `check_adult_with` give the numbers and the verdict.
- The expression is not measured: a smile or a closed eye is not a proportion. An evaluation changed afterwards is refused by `render_mesh` and `GnmHead::evaluate`, and `GnmHead::fit` refuses a head scale outside 0.85 to 1.15 of the one that fits the body's face (`SCALE_RANGE`), since a head too large for its body is a child's proportion too. For the same reason `GnmHead::evaluate` refuses a body more than 1 percent taller or shorter than the one the head was fitted to, or whose own head has another size, and an identity or layer that makes the head larger or smaller than that range: call `fit` again whenever the body's height or shape or the identity changes. None of this can be switched off. A `Joined` or `RenderMesh` is a finished mesh: an app that deforms one afterwards must hold the same rule itself.
- There is no age control, and an app must not add or label one, nor describe a GNM head as a minor. Proportions cannot part a 16 year old from an 18 year old: names, texts and textures around the head are the app's to keep adult.

## What else it gives

| Call | What it is |
| --- | --- |
| `triangles`, `quads`, `quad_uvs`, `triangle_uvs` | GNM's topology and per-region texture coordinates (triangles are each quad's (0, 1, 2) then (2, 3, 0), as GNM publishes them) |
| `quad_tiles`, `quad_uvs_udim`, `triangle_uvs_udim`, `render_mesh` | the UDIM layout (tiles 1001 skin to 1007 tongue, GNM's table) and a mesh split at texture seams |
| `group`, `group_mask`, `group_vertices`, `group_triangles` | the 46 vertex groups and GNM's group expressions (`|` union, `&` intersect, `-` subtract, `~` negate, threshold 1e-4) |
| `component_vertices`, `vertex_components` | the six mesh components |
| `landmarks`, `landmark_weights` | GNM's head_sparse_68 landmarks (68 barycentric points) |
| `mirror_indices` | the vertex on the other side, as GNM publishes it |
| `expression_names`, `is_openxr`, `OpenXrToHead` | the 68 OpenXR names directly on the OpenXR head, and GNM's least-squares conversion from them to the full head's 383 coefficients (equal to GNM's converter to 1e-4 mm on 20 random weight sets) |
| `IdentitySampler`, `ExpressionSampler`, `Normal` | GNM's semantic sampler decoders (identity from gender and ethnicity classes or blends, expression from 20 classes or blends) with a seeded latent draw (equal to GNM's decoders to 5e-6 on the same latents; about 1 identity in 36 is drawn toward the mean to stay in the adult range) |
| `markers`, `face`, `GnmFace` | our 23 face markers on GNM and a `frg_facesolve::Face` (face mask, markers, GNM's 170 head identity components as the basis) for marker sculpting and the precision layer; `GnmFace::identity` places the solved coefficients |
| `GnmRig` | frg-facesolve's 72 named face controls through form3d's table onto the OpenXR expressions (66 drive GNM; nostril flare and narrow and the nasolabial fold have no OpenXR shape: a pose that asks for them applies without them, and `undriven` names what it lost, as with `smile` and `anger`), the OpenXR names directly, the gaze on GNM's eye joints, the eye motion generator's channels |
| `GnmMouth`, `TeethSource` | GNM's own teeth with their gums and its tongue, drawn in place of frg-mouth's procedural dentition when the head is GNM: `meshes(&positions)` as frg-mouth meshes, `tints(..)` their vertex colours from frg-mouth's looks |
| `GnmHead`, `AttachOptions`, `Joined` | a GNM head joined onto an MHR or MPFB2 body's neck (below) |

## A GNM head on a body

`GnmHead::fit(model, shape, options, gnm, params, attach)` places the GNM head on the body's rest pose by the similarity (rotation, translation and uniform scale) that best fits GNM's face markers to the body's (frg-facesolve's markers, 19 shared names), cuts both meshes by one plane in the neck (6.5 cm above the plane of GNM's open neck loop by default), clips the triangles the plane crosses, blends GNM's neck over a 3 cm band onto the body's neck cross-section (radially, per angle and height around the neck axis, from the body's radius at the cut to GNM's own shape at the band's top), lays GNM's cut loop on the body's own neck surface 2 mm above the body's cut, and closes the two loops with a strip. `evaluate(&body_evaluated, &gnm_evaluated)` joins a posed body of the same model, shape and height and a GNM evaluation of the fitted identity (any expression and eye rotations; neck and head rotations zero): the head rides the body's head joint, the band follows the body's skinned neck surface (each band vertex bound to the nearest body triangle and blended to the rigid head by height), GNM's eyes, teeth and tongue ride its own joints and expressions, and seam normals match the body's. `Joined` gives welded positions, normals, triangles, each vertex's part (body, GNM skin, eyes, teeth and gums, tongue), its source and the seam vertices.

```rust
let gnm = frg_gnm::GnmModel::from_bytes(&gnm_bytes)?;
let body_model = frg_body::BodyModel::from_bytes(&body_bytes)?;
let params = frg_gnm::Params { identity: gnm.adult_identity(&sliders), ..Default::default() };
let head = frg_gnm::GnmHead::fit(&body_model, &shape, &options, &gnm, &params, &Default::default())?;
let rig = frg_gnm::GnmRig::head(&gnm, &openxr_gnm)?;
let face = rig.params(&params.identity, &face_input)?;           // controls, gaze
let joined = head.evaluate(&body_model.evaluate(&shape, &pose, &options)?, &gnm.evaluate(&face)?)?;
```

Measured on form3d-bodies 0.3.0 at 1.72 m (default shapes, GNM's mean identity): MHR LOD 1 marker fit 5.4 mm rms, scale 0.98, GNM's cut loop within 1.3 mm of the body's neck before it is laid on it; MPFB2 7.2 mm, 0.94, 0.15 mm. The fit takes about 0.2 s and a join a few milliseconds on two cores. No open edge along the seam and no seam triangle facing against its normals on MHR, rest or posed; 3 of 828 on MPFB2 (not visible in renders); GNM's own mesh has 32 such triangles in the teeth and tongue folds.
