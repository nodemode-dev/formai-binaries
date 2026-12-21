# HASHOUT_LOG · frg-mouth

Living context log for `form3d/crates/frg-mouth`. In-code comments stay near zero; the reasons, the choices, the constants and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
frg-mouth/
├── Cargo.toml          the crate, form3d's own, version 0.9.0
├── data/crowns.json    our crown templates, read with include_str!
├── README.md           what the crate does and how an app uses it
├── HASHOUT_LOG.md      this log
└── src/
    ├── lib.rs          the public surface
    ├── mesh.rs         Mesh: millimetres in the mouth frame, normals, volume, loft
    ├── crown.rs        ToothKind, FDI numbers, the templates and the crown builder
    ├── teeth.rs        TeethParams, the arch curves, placement by contact widths, Dentition, settle
    ├── gum.rs          the gingival cuff of each arch
    ├── occlusion.rs    the exact contact, by translation and on a hinge
    ├── tongue.rs       the lingual support lines, the corridor and the fitted tongue
    ├── bvh.rs          a bounding volume hierarchy for the shadow rays
    ├── shadow.rs       the per-vertex crown shadow from neighbouring teeth
    ├── tint.rs         tooth, gum and tongue vertex colours
    ├── rng.rs          SplitMix64, lattice hash, value noise, its fractal sum, cell distance
    ├── lips.rs         the two lip strips as RGBA8
    ├── contour.rs      the lip contour, its strip coordinates and the fit to a traced outline
    ├── opening.rs      MouthOpening: where a closed mouth's lips part, and the mouth bag (0.15.0)
    ├── place.rs        the mouth frame in a frg-body head, the jaw hinge and the ride, seat_inside (0.15.0)
    └── follow.rs       ArchMotion, seat_depth and control_motions: the mouth follows the face controls (0.16.0)
```

## Table of contents

- the crate as a whole · why a new crate, its name, version and dependencies; units and frame
- data/crowns.json, src/crown.rs · our crown templates; the crown builder
- src/teeth.rs · the arch form; placing teeth by contact width; the frame of a tooth; the default offsets; settle
- src/gum.rs · the cuff: stations, extents, scallop and walls
- src/occlusion.rs · the exact contact; the hinge closure; patents
- src/tongue.rs · the corridor; the tongue in it
- src/shadow.rs, src/bvh.rs · the crown shadow
- src/tint.rs · the tints
- src/rng.rs · determinism
- src/lips.rs · the strips and their channels; the furrows; chapping
- src/contour.rs · the contour model; strip coordinates; the fit
- src/follow.rs · the mouth follows the face controls (S-formrig-012); patents (0.16.0)
- src/opening.rs · MHR's mouth opens: the band where the lips part and the mouth bag (0.15.0)
- src/place.rs · teeth seated inside the skin of every expression (0.15.0); no lingual relief (P-026); the face rig's jaw drives the lower arch; the mouth frame in a head; the jaw and the ride; the first lip contour; why frg-body and frg-facesolve
- src/gnm.rs · GNM's own teeth when the head is GNM (0.17.0)
- the crate as a whole · what is not there yet

## src/gnm.rs

### GNM's own teeth when the head is GNM
- refers-to: src/gnm.rs :: TeethSource, GnmMouth, GnmPart; ../frg-gnm
- kind: decision
- logged: v0.17.0 · 2026-12-21

GNM's head comes with its own upper and lower teeth and gums and its tongue, statistical models of real dentitions (80 teeth identity components) moved by its expression basis: `jaw_drop` at 0.9 takes the lower arch 14 mm down and leaves the upper still, the tongue shapes move the tongue. Placing the procedural dentition in a GNM head would mean a second jaw model fighting GNM's, so when the head is GNM the app draws GNM's own parts: `TeethSource::for_head(true)` says which, `GnmMouth` cuts the three components out of GNM's mesh (each with its own compact vertex list and the GNM vertex behind each) and gives frg-mouth meshes at any GNM positions (an evaluation, or a joined head's GNM vertices) and vertex colours from frg-mouth's own `TeethLook`, `GumLook` and `TongueLook` (enamel on GNM's `teeth` group, warming toward the gum by height in the arch, gums and tongue in the same tones as the procedural ones). Nothing is placed or skinned here: the parts ride GNM's evaluation and, joined to a body, the body's head joint (frg-gnm's `GnmHead`). The procedural dentition, its occlusion and `Placement` are unchanged for MHR and MPFB2. Rendered with the jaw open and with the tongue out (`/home/claude/shots5/gnm/face_jaw_teeth_tongue_openxr.png`). Additive (law 7); frg-mouth now depends on frg-gnm (frg-gnm depends on neither frg-mouth nor frg-photofit).

## the crate as a whole

### why a new crate, its name, version and dependencies
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-mouth
- kind: decision
- logged: v0.9.0 · 2026-12-20

The full-scope plan (section 3 and 5.1) puts teeth, gingiva, occlusion, the tongue and the lips in a new crate, `frg-mouth`, shipped in form3d 0.9.0. It is form3d's own and starts at the pack version it first ships in (0.9.0), as frg-body, frg-measure and frg-facesolve did. Its dependencies are the workspace's own (glam, serde, serde_json): no new crates.io package, no new licence row. Behaviour is from the clean-room spec section 4.5 (teeth, lips); the code, the templates, the constants and the formats are ours. No Creator or MetaHuman data, landmark or mask is used.

### units and frame
- refers-to: src/mesh.rs :: Mesh
- kind: decision
- logged: v0.9.0 · 2026-12-20

Everything is in millimetres in one mouth frame: x to the body's left, y up along the bite normal, z forward, origin at the incisal point between the upper central incisors, the bite plane at y = 0. That is the frame dentists and the spec think in, it keeps tooth parameters readable, and a placement maps it to a body in metres with one matrix. Library code only (law 4): bytes and values in, meshes and values out, no I/O, no clock, no threads, deterministic.

## data/crowns.json, src/crown.rs

### our crown templates
- refers-to: data/crowns.json; src/crown.rs :: Template, template, templates
- kind: decision
- logged: v0.9.0 · 2026-12-20

Sixteen templates, one per position (central, lateral, canine, two premolars, three molars) and arch, authored here as data, not taken from any tooth library or scan. A template is a stack of cross-sections and an occlusal relief. Each section, at level t (0 at the occlusal rim, 1 at the gum line, 1.35 at the end of a hidden root stub), is a superellipse with its mesiodistal and buccolingual half-widths as fractions of the tooth's width and depth, an outward shift and an exponent: incisors are thin wedges shifted toward the lip at the edge (the lingual fossa) and full at the cingulum; premolars and molars are rounded boxes (exponent 2.4 to 3). The relief is a sum of Gaussian bumps on the occlusal cap in the same fractions, our cusp layout: premolars two cusps (the lower first premolar's lingual cusp small), upper molars four with the oblique ridge between, lower first molars five, marginal ridges as low bumps at the mesial and distal ends. Default sizes (contact width, exposed height, buccolingual depth) are rounded adult averages as dental anatomy texts give them, written in our own figures; torque and tip are our own rounded values. The file has a format number; the crate refuses another. The FDI two-digit numbering names teeth because it is the public standard every dental source uses.

### the crown builder
- refers-to: src/crown.rs :: crown
- kind: rationale
- logged: v0.9.0 · 2026-12-20

A crown is a loft: 16 wall rings from the rim down to the stub (denser near the rim, by t^1.35), 7 cap rings closing the top toward a centre pole, 40 segments round by default, a pole at the stub end, so every crown is closed and watertight. The cap height is the rim level minus the relief and a dome term; the wall rings near the rim follow the relief of the rim point above them, fading over 0.3 of the height, so the cusps' outer slopes run into the walls without a step. After the build the levels are renormalised so the highest point is the occlusal reference (h = 0) and the gum line is at exactly the exposed height, which is what `height` means. Level per vertex is kept for tints and the shadow.

## src/teeth.rs

### the arch form
- refers-to: src/teeth.rs :: ArchForm, curve, lower_curve
- kind: decision
- logged: v0.9.0 · 2026-12-20

The upper arch's occlusal centre line (through the incisal edges and the central fossae) is a superellipse quarter from the incisal point to `half_width` at `depth` behind it, exponent at least 2 so the front is flat at the midline, then a straight run back diverging by `divergence`. Defaults 22.5 mm, 20 mm, 2.3 and 3 degrees, tuned on renders so the canines sit in the turn (intercanine about 34 mm) and the molars on the straight. The lower line is the upper one moved inward along its normals by `overjet` at the front easing to `posterior_offset` from 6 to 24 mm of arc (smoothstep), then forward by `lower_forward`: a lower central fossa sits under the upper lingual cusps, and the lower incisors sit behind the upper ones. Defaults 3.0 and 2.4 mm. Both lines are resampled every 0.1 mm; a negative cosine at the quarter's end once made a NaN that stopped the resample, so the cosine is clamped at 0.

### placing teeth by contact width
- refers-to: src/teeth.rs :: slots, march
- kind: decision
- logged: v0.9.0 · 2026-12-20

From the midline (half the midline gap out), each tooth takes the chord of its contact width along its curve, so neighbours touch exactly at contact points on the line (checked: every chord equals its width to the hundredth). A tooth marked absent keeps its space when a tooth behind it is present (a gap) and takes none at the end of the row, so third molars, absent by default, leave no space.

### the frame of a tooth
- refers-to: src/teeth.rs :: frame, Frame
- kind: rationale
- logged: v0.9.0 · 2026-12-20

Distal along the chord, outward perpendicular to it in the bite plane, rootward up for the upper arch and down for the lower. Torque turns the rootward axis inward (the crown top toward the lip or cheek), tip turns it distally (the crown top toward the midline), rotation turns the crown about its axis, in that order, all about the occlusal reference so the bite does not move. Left and right are mirror images: the same template in a frame of the other handedness; the mesh winding is fixed by the sign of its enclosed volume. Checked: the two sides agree to 0.000000 mm after mirroring.

### the default offsets
- refers-to: src/teeth.rs :: UPPER_OFFSET, LOWER_OFFSET, ToothParams::default_for
- kind: decision
- logged: v0.9.0 · 2026-12-20

`offset` moves a crown along the bite normal toward the other arch. Our defaults hang the upper incisors 1 mm and raise the lower ones 1 mm past the bite plane (about 2 mm of overbite), and bend both arches up toward the back (upper second molar 0.3 mm away, third 0.8; lower second 0.3, third 0.8 toward), a gentle curve that the two arches share.

### settle
- refers-to: src/teeth.rs :: Dentition::settle, TeethParams::settle
- kind: decision
- logged: v0.9.0 · 2026-12-20

Seating the lower arch as one body touches at one place only (the defaults: the second molars). `settle` then lifts each lower tooth on its own to its own first contact with the upper arch where that is no more than `settle` mm (default 0.6), so the posterior teeth meet as a closed bite does; teeth further off (incisors, canines) are left where they are. Each lift is the same exact contact on one lower crown. Default dentition: six exact contacts (second molars, first molars, second premolars on both sides), gap 0.0000 mm each. The cuffs are built after seating and settling, from the final cervical sections, so gums follow their teeth.

## src/gum.rs

### the cuff: stations, extents, scallop and walls
- refers-to: src/gum.rs :: build, GumParams
- kind: decision
- logged: v0.9.0 · 2026-12-20

One closed tube per arch along its centre line, a station every 0.4 mm from behind the last tooth on the right (plus `retromolar`) to the same on the left, each station a 15-point section: a thin margin `margin` outside the crown, the free gum, the attached gum and the alveolar wall `thickness` thick, a fold at `vestibule` (0.8 of it on the lower arch), the lingual side the same, and a floor across the inside at the margin (hidden inside the crowns at a tooth's middle, the col between teeth). The crown's extent at a station is where the station's line through the arch crosses the tooth's cervical section; a tooth counts only within 1.15 half-widths along its own axis and within its half-width plus 8 mm in the plane (without the second test a molar across the arch passed the first, and the cuff strung webs across the palate). Where no crown crosses (between teeth) the extents are interpolated and held at least 2 mm either side of the line. The margin hugs the crowns (a 0.8 mm window), the deeper walls use a 4 mm window, so a molar's wider neck does not step the wall. The scallop: within a tooth the margin rises from the zenith (the cervical section's mean height, moved distally by `zenith`) toward the papilla at each contact, by the power 2.2 of the distance; the papilla tip sits `papilla` (front teeth, 0.4) or `papilla_posterior` (0.28) of the exposed height toward the bite, averaged between the two teeth that share the contact, half as high where a tooth has no neighbour. The fold line is the zenith line blurred over 2 mm twice. Level per vertex (0 at the margin, 1 at the fold) drives the tints. Checked: both cuffs closed, every edge shared by two consistently wound triangles.

## src/occlusion.rs

### the exact contact
- refers-to: src/occlusion.rs :: contact_meshes, contact, facets, clip
- kind: decision
- logged: v0.9.0 · 2026-12-20

The spec's method, written here: move the lower arch along the bite normal. Over the bite plane, each triangle's height is an affine function, so for an upper triangle facing down and a lower triangle facing up whose shadows overlap, the height difference is affine over the overlap polygon and its minimum lies at a corner of that polygon: a vertex of one triangle inside the other or a crossing of their edges. The overlap is found by clipping one triangle by the other (both turned counterclockwise), the difference is evaluated at every corner, and the smallest over all pairs is the lift: exact up to floating point (f64 throughout), with no sampling or tolerance in the minimum itself. Only facing triangles count because the lowest crossing of the upper arch at any point is a downward face (and the highest of the lower an upward one), so the minimum is the same as over all pairs; near-vertical faces (|n.y| under 1e-4 of |n|) carry no area and are skipped. Candidate pairs come from a 1 mm grid over the lower triangles' boxes. Contacts are reported per tooth pair whose own minimum is within 0.05 mm of the lift, with the point on the upper surface. Checked: after seating, a fresh contact reads 0.000000 mm; about 67,000 overlapping pairs on the default dentition, 16 ms in a release build.

### the hinge closure
- refers-to: src/occlusion.rs :: close_on_hinge, hinge
- kind: decision
- logged: v0.9.0 · 2026-12-20

A real jaw closes on a hinge, not a slide. `close_on_hinge` finds the rotation about the mouth-frame x axis through a pivot at which the lower arch first touches: the exact contact's lift is positive while the arches are apart and negative once they overlap, so 48 bisection steps on the angle bracket the first touch. Checked on the default dentition opened 2 mm, pivot 30 mm up and 90 mm back: the residual lift at the found angle is 0.000002 mm.

### patents
- refers-to: src/occlusion.rs; src/crown.rs
- kind: decision
- logged: v0.9.0 · 2026-12-20

Not one of the round's mandatory areas (no skinning, deformer, corrective, relaxation, hair or soft tissue method here; the arches move rigidly and law 9 is not engaged), but dental CAD is patent-dense, so we searched Google Patents before writing (20 December 2026). Found: US9848958B2 (Align Technology, active, adjusted expiry 2031-05-04), dynamic three-dimensional occlusograms from a patient's scanned teeth displayed with occlusal data, from recorded jaw motion; US12082987B2 (Align Technology, active, anticipated expiry 2028-03-25), fitting a scanned clinical crown mesh to a parametric tooth model averaged from reference teeth and morphing it; US7160110 (OraMetrix, expired 2020-04-23), occlusal and interproximal contact detection on virtual tooth models. Ours differs from both live ones: no patient scan or reference-tooth average, no fitting or morphing of a scanned crown, no recorded jaw motion or occlusogram; crowns are generated from our own templates and the contact is a static geometric minimum of two generated meshes under one translation or one hinge angle. This is an engineering record, not legal clearance.

## src/tongue.rs

### the corridor
- refers-to: src/tongue.rs :: supports, corridor, Support
- kind: decision
- logged: v0.9.0 · 2026-12-20

The spec's convex corridor bounded by lingual crown support lines, built as half-planes: each crown (both arches) contributes the line facing its own outward direction in the bite plane that touches its most lingual point within `band` (4 mm) of its occlusal reference, the band where a resting tongue's border meets the crowns. The corridor is a large box cut by every line, closed 14 mm behind the last lower tooth; cutting a convex polygon by half-planes keeps it convex, so the corridor is convex by construction. The upper arch's lines count too, so a tongue that rises above the bite plane still clears the upper palatal cusps.

### the tongue in it
- refers-to: src/tongue.rs :: Tongue::fit, TongueParams
- kind: decision
- logged: v0.9.0 · 2026-12-20

A loft of 48 stations from tip to root, 36 points round. At each station the half-width is the corridor's half-width at that depth less `clearance` (0.4 mm), so the lateral border lies along the lingual faces of the crowns; the border sits `border_drop` (1.5 mm) below the mean lower occlusal reference. The tip is an elliptic cap `tip_radius` long (13 mm) as wide as the corridor where it ends, clipped by the corridor where the incisors' lines meet at the front. An inscribed circle was tried first: it left the tip narrower than the corridor behind it and the outline stepped out to the corridor (a waist at the premolars); a cap pushed back until it fitted wholly inside could never fit the V of the incisors' lines and ran 40 mm back. The dorsum is a superellipse arch (exponent `flatness`, 2.6) `dorsum` (9 mm) high at its fullest, lower at the tip and the root, with a median groove `groove` deep; the underside is `underside` (8 mm) deep and slightly narrower, joined to the dorsum at the border without a step. `tip_lift` raises the tip, `root_drop` (7 mm) lowers the back toward the throat. Per vertex, `along` (tip 0 to root 1) and `dorsal` drive the tints. Checked on the default dentition: closed (no open edge), 0.399 mm kept from every support line at the border (0.4 asked), about 19.7 cm3. The tongue sits in the mouth frame like the lower arch and rides the jaw with it.

## src/shadow.rs, src/bvh.rs

### the crown shadow
- refers-to: src/shadow.rs :: shadow, ShadowParams; src/bvh.rs :: Bvh
- kind: decision
- logged: v0.9.0 · 2026-12-20

The spec's per-vertex crown shadow from neighbouring teeth, as an occlusion term: from each exposed crown vertex (level at most 1.02; the hidden stub gets 0) `rays` (48) directions over the hemisphere round its normal, cosine-distributed by a Fibonacci spiral and turned about the normal by a per-vertex hash so the pattern does not band; a ray blocked by another crown within `reach` (6 mm) counts 1 minus distance over reach, so near neighbours shade more than far ones; the shadow is 1 minus the mean (1 open, 0 closed in). A tooth never shadows itself (the spec's "from neighbouring teeth"); `gums` adds the cuffs as occluders for a deeper cervical shade. Rays start 0.02 mm off the surface. The rays run against a median-split bounding volume hierarchy (leaves of 4 triangles, owner per triangle), single-threaded under law 4. Deterministic: no random source but the hash of the tooth id and vertex index. Measured on the default dentition: 25,816 vertices, about 1 s in a release build on one core; values from 0.005 (interproximal, under contacts) to 1, mean 0.82.

## src/tint.rs

### the tints
- refers-to: src/tint.rs :: tints, tongue_tint, TeethLook, GumLook, TongueLook, Tints
- kind: decision
- logged: v0.9.0 · 2026-12-20

Vertex colours as sRGB bytes with alpha, worked in linear light and encoded once. Teeth: a body colour between a cool white and a warm yellow by `yellow`, scaled by `lightness`, deeper and warmer toward the gum line by `cervical` (smoothstep over the last half of the crown), canines warmer by `canine`, back teeth 4 % darker, a seeded per-tooth jitter of `variation`, the thin incisal edge of incisors greyed toward blue by `translucency` (also the alpha, for a renderer's transmission), then darkened toward `shadow_floor` by the crown shadow. Gums: coral pink toward red by `redness`, the lining toward the fold darker and redder by `mucosa`, the free margin paler by `margin`, and `pigment` as patchy melanin in the attached gum (a band of levels, broken by value noise), for darker gums. Tongue: pink toward red, the tip redder, a pale coat toward the back of the dorsum by `coating`, speckled by `mottle`. Our colours and ranges, set by eye on our renders; no shade guide or product's names or values are used.

## src/rng.rs

### determinism
- refers-to: src/rng.rs :: Rng, hash, value, fbm
- kind: rationale
- logged: v0.9.0 · 2026-12-20

SplitMix64 for sequences and a SplitMix finaliser over the seed and lattice coordinates for hashes, both plain integer arithmetic, so the same seed gives the same bytes on every target, wasm32 included. Value noise with a quintic fade, summed in octaves for the fractal noise; `cells` is the distance to the nearest jittered lattice point, for the lips' dry flakes. No wall clock anywhere.

## src/lips.rs

### the strips and their channels
- refers-to: src/lips.rs :: lip_maps, LipMaps, LipParams, Strip
- kind: decision
- logged: v0.9.0 · 2026-12-20

The spec's two neutral-space strips, upper (rim to opening) and lower (opening to rim), RGBA8 with R height (128 level), G pigment variation (128 the base), B roughness, A wetness; row 0 is v = 0, column 0 is the right mouth corner. Both strips are worked in one coordinate, the distance from the opening (0) to the rim (1), so the two lips match where they meet. Noise is evaluated in millimetres of a typical lip (50 by 9 mm) so features keep their size whatever the pixel count. Pigment: value-noise mottle, a paler roll at the rim (`border_light`), a deeper tone at the opening (`inner_dark`), darker in the furrows. Roughness: a base, drier toward the rim (`dryness`), rougher in furrows and flakes, smoother where wet. Wetness: a band at the opening whose edge wanders (`wet_extent`, eased over 0.35 to 1.15 of it), plus a film (`gloss`). Checked: the same parameters give the same bytes twice; the wet band falls from 179 at the opening to 13 by the middle of each strip; 512 by 128 in about 90 ms.

### the furrows
- refers-to: src/lips.rs :: furrows, Furrow
- kind: decision
- logged: v0.9.0 · 2026-12-20

Lip lines run from the opening toward the rim, roughly across the lip. `furrows` main lines across the width, spacing jittered by `irregularity`, each with its own length (from `furrow_length`), start near the opening, depth, Gaussian width, slant, bend, a small sine wiggle, depth varying along its length by value noise, and with probability `branching` a fork at 30 to 60 % of its length; then 1.5 times as many fine, short, shallow lines anywhere. Each line fades in at its start and out over its last 35 %, and all fade toward the corners. A first version without the bend, wiggle, along-line depth and fine lines read as a barcode on our preview renders.

### chapping
- refers-to: src/lips.rs :: strip
- kind: decision
- logged: v0.9.0 · 2026-12-20

Dry flakes where a low-frequency patch noise allows: near the jittered cell points of a domain-warped cell field (warped by value noise so flakes are irregular, not discs), raised slightly, rougher and dry, away from the opening. Off at the default.

## src/contour.rs

### the contour model
- refers-to: src/contour.rs :: LipContour
- kind: decision
- logged: v0.9.0 · 2026-12-20

Our own model, eleven numbers in a frontal plane (millimetres): centre and roll, the corners at plus and minus `half_width`; the upper rim rises to the bow peaks `upper` above the corner line at `bow` of the half-width, dips `notch` at the midline (a squared-bump fall, flat at the peaks and the notch), and falls to the corners as upper times (1 - s^2) to the `upper_fullness`; the lower rim is lower times (1 - x^2) to the `lower_fullness`; the opening line bows by `opening` times (1 - x^2). Every curve is a function of x, which holds for lips seen from the front, and `clamp` keeps the curves ordered (notch at most 0.8 of the peak, the opening between the rims).

### strip coordinates
- refers-to: src/contour.rs :: strip_coords, strip_point
- kind: decision
- logged: v0.9.0 · 2026-12-20

u is the normalised x from the right corner to the left; v is the fraction of the way between rim and opening along the vertical, upper rim to opening on the upper strip and opening to lower rim on the lower, so the strips join along the opening line and the corners pinch both. `strip_point` is the inverse; a round trip returns u and v to within 5e-8. A renderer maps a lip vertex by taking its rest position into the lip frame and asking `strip_coords`.

### the fit
- refers-to: src/contour.rs :: LipContour::fit, guess, LipTrace, LipFit
- kind: decision
- logged: v0.9.0 · 2026-12-20

Damped Gauss-Newton (Levenberg-Marquardt) on the point-to-curve offsets: every traced rim point is matched to its closest point on the current outer rim (96 samples a side, cosine-spaced so the corners are dense) and every opening point to the opening line, each evaluation, with central-difference derivatives (steps 0.01 mm, 0.001 for shape exponents, fractions and roll), the damping scaled to the normal matrix's diagonal, divided by 3 on success and multiplied by 4 on failure, parameters clamped after each step, stopping when the cost falls by less than 1e-10 relatively. The start is `guess`: corners at the trace's extreme points, heights from the highest and lowest. Checked on a synthetic trace (a known contour, 120 rim and 21 opening points, each jittered by up to 0.15 mm): recovered every parameter to within the noise (half-width 25.497 against 25.5, notch 2.084 against 2.1, opening -0.913 against -0.9), RMS 0.081 mm, 6 iterations. Without opening points the opening stays where it starts, as it should: the rim does not constrain it.

## src/follow.rs

### a control or pose left short is an error; what the linear blend does (review)
- refers-to: src/follow.rs :: Placement::control_motions, ArchMotion::apply
- kind: fix
- logged: v0.16.0 · 2026-12-21

`control_motions` raised the set-backs for up to 16 passes and returned `Ok` whatever was left. One pass is enough and is now what runs: a pose still short is covered exactly by its own raise, weights are positive and set-backs only grow, so no later raise can uncover it. Every control and every pose is then checked, and one short by more than a micrometre (a depth that is not a number counts) is an `Err` naming its controls, so an app can never ship teeth through a lip on a quiet `Ok`. The result on MHR is the same to within that micrometre.

The motions blend linearly in position, as morph targets do in every engine, so a turned lower arch is slightly smaller about its hinge at part weight: cos(angle / 2) at half weight, 0.990 for `jaw_open`'s 16.1 degrees, about 0.9 mm over the 90 mm from hinge to incisors. Inside the skin is proven at full weight of each control and at the built-in poses' weights, not at every mix.

### the mouth follows the face controls (S-formrig-012)
- refers-to: src/follow.rs :: ArchMotion, Placement::seat_depth, Placement::control_motions; ../form3d-export/src/mouth.rs :: add_mouth_morphs
- kind: fix
- logged: v0.16.0 · 2026-12-21

FormRig drove MHR's 72 face controls as morph targets on the skin; the teeth and gums, skinned rigidly to `c_jaw` and the head, stayed put, so at Grin the upper crowns showed through the upper lip and a lower crown through the lower lip, and at Wide open the lower arch stayed shut behind the dropped chin. The cause: on MHR every expression control, `jaw_open` included, is a blend shape; the jaw joint never turns for one, so nothing a joint carries can follow, and a GLB has no way to say that the teeth should. `jaw_from` (0.9.0) already turned the lower arch from the face rig's jaw motion for an app that draws live, and `seat_inside` (0.15.0) pushes both arches back once for a list of skins; neither reaches an exported character, and one static set-back for every expression sets the teeth back up to 8 mm at rest. Now the mouth's motion is given per control, the way the skin's is: `control_motions` evaluates each control at full weight, takes the lower arch's rigid motion from the face rig through `jaw_from`, and gives each arch a straight set-back (world -z) so it stays inside the skin plus `SKIN_CLEARANCE_MM`. `seat_depth` is `seat_inside`'s test for one skin, without moving the placement, on the frontmost arch vertex per 0.5 mm cell (only the frontmost can be the worst) against a 2 mm grid of the skin's triangles, so all 72 controls and 18 poses take about 1.4 s at opt-level 2 on this machine. Set-backs add linearly, as morph targets blend, but the depth a pose needs does not (Grin needs 1.9 mm upper where its controls alone need 0.6 between them), so the set-backs are solved: each control starts at its own need, then every built-in pose (frg-facesolve's `pose`, weights clamped to 1) still short raises its controls by the smallest change that covers it (the minimum-norm step along the pose's weights), repeated until none is short (two passes here); set-backs only grow, so a covered pose stays covered. `ArchMotion::apply` is the linear blend for apps drawing live, and form3d-export's `add_mouth_morphs` writes the motions as morph targets on the teeth, gums and tongue, named like the skin's.

Numbers (MHR LOD 1 at 1.75 m, default teeth, rest seat from `seat_inside` on the rest face; furthest crown or cuff point out of the skin, negative inside, the mouth band not counting): before, Grin upper +0.90 mm, lower -1.66; Wide open +0.27 and +4.67; Frown -0.18; Fear -0.46. After, every one of the 18 poses is at -1.00 mm or deeper in both arches (Grin -1.00 and -3.29, Wide open -1.05 and -6.55); the rest face is unchanged (-1.90 and -6.92). 20 of the 72 controls move the mouth: `jaw_open` turns the lower arch 16.1 degrees (incisal point 20.0 mm down, 12.7 back) and sets the upper back 1.33 mm, `jaw_forward` and the two shifts move it 8.7, 4.5 and 4.1 mm, the lip and corner controls set the upper arch back 0.1 to 1.1 mm. Through a GLB (form3d-export, 72 skin targets and 20 on each mouth part), applying Grin by the targets alone gives the same -1.00 and -3.29 mm. Renders: shots5/engine/S-formrig-012-before-closed-grin.png and -after-closed-grin.png (MHR's closed mouth, as FormRig drew it: crown tips through the lip before, none after), -before-wide_open.png and -after-wide_open.png (opened mouth with the bag: the lower arch shut against the upper and gum specks beside the nostrils before, the lower teeth down with the jaw after), -before-grin.png and -after-grin.png.

### patents
- refers-to: src/follow.rs
- kind: decision
- logged: v0.16.0 · 2026-12-21

The teeth stay rigid (one rigid motion per arch per control), so nothing here skins or deforms a surface and law 9 is not engaged; the per-control offsets act like correctives for the mouth, so a search was made (Google Patents and the web, 21 December 2026) for teeth following a blend-shape face or teeth positioned against the lips. Found: US 10,055,874 B2 (Lucasfilm, "Lip synchronization between rigs", active to 2036), whose claim 1 is retargeting a captured performance to a second character's model and synchronising its lips with the subject's, with visible-teeth matching by lip controls only in dependent claims; we capture nothing, retarget nothing and adjust no lip control, we move the teeth of one rig from a depth test against its own skin. The rest were academic rigging papers (inner-mouth-aware auto-rigging), not claims.

## src/opening.rs

### MHR's mouth opens: the band where the lips part and the mouth bag
- refers-to: src/opening.rs :: MouthOpening::find, MouthOpening::open, MouthOpening::open_render, MouthOpening::bag, BAG_DEPTH_MM, BAG_HALF_HEIGHT_MM
- kind: fix
- logged: v0.15.0 · 2026-12-21

The engine side of S-formsculpt-014 and the round's "MHR mouth cavity" item: an open mouth on MHR showed a closed skin cup and no teeth. Measured on form3d-bodies 0.3.0 (rays along -z through the mouth line, at rest and in `wide_open`): MHR's LOD 1 head has no slit at all; the only surfaces there are the front skin (9 to 13 mm ahead of the incisal point) and the back of the head; its jaw-opening shape pulls a band of skin between the lips into a cup. So the earlier assumption in the entry "the mouth frame in a head" (a lip's thickness of solid head) was right about depth and wrong about what an app needs: teeth can never show. `MouthOpening::find` opens the jaw fully through the face rig (`jaw_open` 1) and measures how far every vertex moves: the upper lip's contact row barely moves (about 2.5 mm), the lower lip's row moves with the chin (about 34 mm), and the rows are neighbours, so the triangles that join a vertex moving less than half way to one moving more (half way: the mean of the `lip_upper` and `lip_lower` landmarks' moves) are exactly the band that stretches into the cup. Those triangles between the mouth corners, within 35 % of the mouth's width above and below the mouth line and the connected piece nearest the `mouth` landmark, are left out (55 on MHR LOD 1 at 1.75 m); the edge of that hole is one closed loop (57 vertices), each vertex marked upper or lower lip by its move. A first try cut a slit along an edge path through vertices that move half way; on MHR the two rows sit side by side with no vertex between them, the path zigzagged between them and the slit opened as hanging spikes, so it was dropped for the band. `bag` hangs a mouth bag from the loop: ten rings back to a rounded end 62 mm behind (scaled by the mouth's width over 47 mm), at least 22 mm above and below the middle, built in the head's posed frame each evaluation, its lower half starting on the lower lip so it follows the jaw. `open` and `open_render` (the seam-split render mesh, whose triangles are the body's in order) leave the band out and give the bag as its own mesh for a dark interior material. Display only: the body's evaluation, vertex count and skinning are untouched. Renders (scratch program, MHR at 1.75 m, form3d-view): /home/claude/shots5/engine/mouth-before-0.png and -1.png (wide_open: a skin cup, gum points through the skin under the nose), mouth-after-0.png and -1.png (the lips parted over the lower teeth and the bag), mouth-after-rest-0.png and mouth-after-smile-0.png (closed and smiling: a thin dark lip line, no hole). Left: small specks at the mouth corners where the band's edge meets the corner in wide_open. MPFB2 keeps its own pocket (`find` refuses a body with no expression basis). No skinning, deformer or relaxation method: a mesh cut and a generated surface; law 9 not engaged.

## src/place.rs

### teeth seated inside the skin of every expression
- refers-to: src/place.rs :: Placement::seat_inside, near_triangles, front_at, SKIN_CLEARANCE_MM, SEAT_LIMIT_MM, SKIN_WINDOW_M
- kind: fix
- logged: v0.15.0 · 2026-12-21

S-formsculpt-014's gum points under the nose: at rest no crown or cuff vertex is outside MHR's skin (the 0.9.0 check), but expressions draw the skin under the nose back over the upper cuff's fold (`wide_open` by 1.3 mm, `grin` by 1.9 mm). `seat_inside` takes evaluations of the face in the rest pose (the rest face and the expressions an app offers, each with the `Jaw` its lower arch takes) and moves the mouth frame straight back until no arch vertex is in front of any of them by more than minus 1 mm (`SKIN_CLEARANCE_MM`), at most 8 mm, keeping the hinge where it was; skin more than 12 mm behind a vertex does not count (otherwise the back of the head showed through a parted mouth and every vertex looked outside), nor does a `MouthOpening`'s band. On MHR with the 18 built-in expressions: 1.9 mm (grin decides; fear 0.5, frown 0.8, sadness 0.3, wide_open 1.3, the rest 0), 23 to 30 s on this machine for all 19 faces, so an app runs it once per shape; the gum points are gone in the renders above.

### no lingual relief (P-026)
- refers-to: src/occlusion.rs :: contact_meshes; src/teeth.rs :: Dentition::settle
- kind: decision
- logged: v0.15.0 · 2026-12-21

Round 4's replay (unit teeth-occlusion-and-lips) agreed with the reference's contact to 0.002 mm in 9 of 10 cases once its constant clearance is added; in case 5 (taller cusps) the reference moves each lower crown 2.57 to 2.70 mm after up to three lingual relief passes, ours the full intrusion plus clearance, 3.105 mm. Kept on purpose: our arches are seated by exact first contact and then `settle` lets each lower tooth rise on its own to its first contact within 0.6 mm, so no crown is left standing proud of its neighbours, which is what a relief pass corrects; our crown templates have no cusp that reaches past the opposing fossa, and a relief that leaves a crown intruding would put two crowns through each other. If a later template needs it, a relief belongs in `settle`.

### the face rig's jaw drives the lower arch
- refers-to: src/place.rs :: Placement::rest_map, Placement::jaw_from; ../frg-facesolve/src/jaw.rs :: JawMotion
- kind: decision
- logged: v0.9.0 · 2026-12-20

The join with the face lane, made on the integration branch once frg-facesolve 0.8.0 sat under this crate. MHR opens its jaw through the `jawDrop` expression shape, not `c_jaw`, and MPFB2 has no jaw joint, so without it a jaw opened by an expression or a jaw edit left the teeth shut. frg-facesolve's `FaceRig::jaw_motion` already gives the mandible's rigid motion (`total`: the edit's rigid part, then the best rigid fit of the jaw controls), in the model's rest space and units. `rest_map` fits a uniform scale and translation from that space to the rest body `fit` placed the mouth in, by least squares over the vertices the head joint carries (measured residual 3.9e-6 m on MHR LOD 1, 5.1e-7 m on MPFB2), so it holds whatever the height pin and grounding did. `jaw_from` takes `total` into the mouth frame through it and reads off a `Jaw`: the turn about the frame's x axis (the axis both crates open about) is `open`, and where the motion carries this placement's hinge is `forward` and `side`, so the arch lands where the fitted mandible goes even when the fit's pivot is not our hinge (MPFB2's hinge is ours, the face rig's is its own; MHR's is `c_jaw` on both sides). Turns about other axes and a vertical shift of the hinge have no slot in `Jaw` and are dropped. On MHR the skinned opening (`FaceInput::jaw_joint_deg`) turns `c_jaw`, which `lower` already rides; `jaw_motion` does not include it, so nothing is counted twice. `Jaw`'s millimetres are mouth-frame millimetres (the placement's `scale` applies). Checked with a scratch program on form3d-bodies 0.3.0 at 1.75 m: a neutral face gives a zero `Jaw` on both bases; `jaw_open` 1 on MHR gives 16.09 degrees (the face lane's measured 16.1) with the hinge carried 10.7 mm back; a jaw edit of 10 degrees gives 10.00 on both; a 3 mm forward edit gives 3.11 mouth-frame mm on MHR and 3.22 on MPFB2 (3 mm at their scales).

### why frg-body and frg-facesolve
- refers-to: Cargo.toml :: dependencies
- kind: decision
- logged: v0.9.0 · 2026-12-20

Placement needs a head: frg-body evaluates the rest body and its joints, and frg-facesolve already finds our landmarks on both bases (mouth line, corners, lips, nose base, chin, ears), so the mouth reuses them rather than finding its own. Both are on main; neither changes.

### the mouth frame in a head
- refers-to: src/place.rs :: Placement::fit, PlacementParams, hits
- kind: decision
- logged: v0.9.0 · 2026-12-20

The frame's origin is the incisal point: on the midline between the mouth corners, `incisal_drop` (2 mm) below the mouth line, so the lower lip covers the upper incisal edges with the lips closed. Depth comes from the head itself: rays along -z at 2, 4, 6 and 8 mm above the mouth line find the upper lip's front and, where the head has a mouth cavity (MPFB2's mouth pocket: a backward-facing surface within 25 mm behind the front), its inner face; the labial faces go `lip_gap` (0.8 mm) behind the deepest inner face found, and the incisal point `labial_reach` behind them (1.4 mm, which `Dentition::labial_reach` measures on the default dentition). MHR's head is closed at the mouth (no cavity), so there the faces go `lip_thickness` (12.5 mm) behind the lip's front. The bite plane tilts up toward the back by `occlusal_tilt` (8 degrees). The dentition keeps its millimetre sizes; `scale` is the mouth width over 47 mm, held within 0.88 to 1.12, so a small head gets slightly smaller teeth and a large one larger, but never toy or giant ones. Checked at 1.75 m: on MHR no crown, cuff or tongue vertex lies outside the skin, at rest or with the jaw open 14 degrees; on MPFB2 the only ones outside are 272 vertices in a 1.3 mm band at the parted lips' slit, seen through the opening, which is right. On MPFB2 parts of the incisors, canines and first premolars (11 to 85 vertices a tooth) and the cuffs' folds sit inside the lip and cheek tissue, hidden; MPFB2's pocket is shallower than a real mouth.

### the jaw and the ride
- refers-to: src/place.rs :: Placement::upper, lower, jaw_motion, Jaw, lips_world
- kind: decision
- logged: v0.9.0 · 2026-12-20

The upper arch rides the head joint: its matrix is the posed head joint times the inverse of its rest frame times the mouth frame. The lower arch and the tongue ride MHR's `c_jaw` the same way where the base has it, so an app (or the face rig) that turns `c_jaw` carries the lower teeth with the chin; checked: vertices weighted wholly to `c_jaw` move exactly as the lower matrix says (0.0002 mm at 14 degrees), and the lower incisal point drops 18.2 mm. MPFB2's game-engine rig has no jaw joint, so its lower arch rides the head and a `Jaw` turns it about our hinge, set from the ear landmarks (0.15 of the ear-to-mouth height below the ears, 0.2 of the way from the ears to the lips), near where the condyle sits; at 14 degrees the lower incisal point drops 20 mm and moves back, as a hinge opening does. `Jaw` (open degrees, then forward and side millimetres) also adds to MHR's joint for apps that drive the mouth directly. The lips' frame rides the head. Law 9 is not engaged: every part moves rigidly with a joint; nothing is skinned here.

### the first lip contour
- refers-to: src/place.rs :: Placement::fit (lips), CORNER_REACH, LOWER_REACH
- kind: decision
- logged: v0.9.0 · 2026-12-20

A first contour in the lip frame (origin at the mouth line, body axes) from the landmarks, for apps to start from before a photo trace or a hand edit: corners at frg-facesolve's mouth corners widened by 10 % (its corner probe sits inside the commissure on both heads, seen on our renders), the bow peaks 0.42 of the nose-to-mouth height above the mouth line, the lower rim 1.3 times the mouth-to-lower-lip height below it (the landmark is the lip's fullest point, about the middle of the vermilion), capped at 0.45 of the mouth-to-chin height. Checked by mapping the default strips onto both heads: the patch covers the visible lips from corner to corner on MPFB2; on MHR it sits slightly high. It is an estimate, not a fit; `LipContour::fit` on a trace is the fit.

## the crate as a whole

### what is not there yet
- refers-to: frg-mouth
- kind: todo
- logged: v0.9.0 · 2026-12-20

Deciduous and mixed dentitions (the crate builds adult teeth only, and no body below 18 is reachable anyway); per-tooth wear, chips and restorations; a palate surface and the floor of the mouth (the cuffs end at their folds); tongue posing beyond `tip_lift` (protrusion, curl, the MHR tongue joints); lips as geometry (the strips are maps for the face mesh's own lips); a lip contour found from the mesh itself rather than landmarks; driving MPFB2's lower face from `Jaw` (the face rig's work); textures from the tints (they are vertex colours).
