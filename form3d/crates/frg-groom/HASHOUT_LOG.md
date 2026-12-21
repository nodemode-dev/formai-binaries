# HASHOUT_LOG · frg-groom

Living context log for `crates/frg-groom/`. Code comments stay near zero; the reasons, the choices, the sources and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
frg-groom/
├── Cargo.toml        form3d's own crate, version 0.10.0 (the pack version it first ships in)
└── src/
    ├── lib.rs        SAMPLES = 24, MAX_GUIDES = 480, the public surface
    ├── rng.rs        SplitMix64 and a seed mixer
    ├── curve.rs      arc length, resampling, centripetal Catmull-Rom, rotation-minimising frames, softening
    ├── scalp.rs      bindings, density-weighted blue-noise roots, nearest point, chart, Horn's rigid fit
    ├── field.rs      signed distance fields by closest-point transform, capsules
    ├── pigment.rs    melanin, redness and dye to absorption and a preview colour
    ├── groom.rs      guides, followers settings, lock groups, sweeps, selections, the screen view
    ├── head.rs       the grooming head of a frg-body body: anchors, hairline, scalp, fields, capsules
    ├── recipe.rs     hairstyle recipes: the procedural cut, then edit records
    ├── edit.rs       every edit as a replayable record, the brush and stroke generators, refit
    └── fibre.rs      followers: the rendered fibres
```

## Table of contents

- the crate as a whole · why a new crate, its name and version; what it depends on; units and frames; determinism
- src/head.rs · anchors from frg-facesolve's markers; the hairline; the skin it grows on; the two fields from the closed body; the capsules
- src/scalp.rs · bindings; root sampling; Horn's fit
- src/field.rs · the closest-point transform; values outside the grid
- src/recipe.rs · the six-region length map; combing; holding hair off the head and body; fringe and hem; updos; texture
- src/edit.rs · records rather than commands; units of the records; each edit's meaning; refit
- src/fibre.rs · followers in the guide's frame; curl (the GroomLab-style lock curl and its licence check); taper and colour
- src/pigment.rs · the absorption coefficients and where they come from
- src/brow.rs · the brow chart; hairs and their binding; ribbons
- src/lash.rs · lid lines from the opening or a fitted curve; cards; coverage maps
- src/mesh.rs · our mesh-to-groom method; its settings; what it was checked on
- src/file.rs · our own `.fgroom` format, not the reference app's; the layout; what was checked
- what is not there yet

## the crate as a whole

### why a new crate, its name and version
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-groom
- kind: decision
- logged: v0.10.0 · 2026-12-21

The full-scope plan (sections 3 and 5.1) puts guides, followers, every grooming edit, mesh-to-groom, brows and lashes in a new crate `frg-groom` for form3d 0.10.0. Like `frg-body` it is form3d's own and carries the pack version it first ships in, 0.10.0; the FormRig crates keep 0.17.1. Behaviour comes from the clean-room spec sections 5.1, 5.2, 5.4 (mesh-to-groom) and 4.5 (brows and lashes), described there in the analyst's words; the code, the formats, the constants and the library are ours.

### what it depends on
- refers-to: Cargo.toml :: dependencies
- kind: decision
- logged: v0.10.0 · 2026-12-21

frg-body (a body to groom on), frg-facesolve (its face markers give the anchors), glam, serde and serde_json, all already in the workspace: no new crates.io package, no licence row. The grooming itself does not need a body: `Scalp`, `Field`, `Recipe::grow` on any `Head`, the edits, followers and the file all work on plain meshes; `Head::from_body` is the bridge to MHR and MPFB2.

### units and frames
- refers-to: src/head.rs :: Head; src/groom.rs :: Guide
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Everything is in metres in the head frame: the origin at the head joint of the body the head came from, the body's axes (+y up, +z front, +x the body's left). Guides are stored there (spec 5.1: metres in a head frame), so a groom moves with the head by one rigid transform (`Head::follow`, Horn's fit of the scalp) and onto a reshaped head of the same model by its root bindings.

### determinism
- refers-to: src/rng.rs
- kind: decision
- logged: v0.10.0 · 2026-12-21

No wall clock, no threads, no hash maps whose order matters (BTreeMap wherever order shows). Every random choice comes from SplitMix64 (Steele, Lea and Flood 2014) seeded by a recipe seed mixed with an item index (`Rng::derive`), so one fibre's numbers do not depend on how many another drew. The same recipe on the same head gives the same groom bit for bit; the scratch checks compared two replays and a file round trip for equality.

## src/head.rs

### anchors from frg-facesolve's markers
- refers-to: src/head.rs :: Head::from_body, Anchors
- kind: decision
- logged: v0.10.0 · 2026-12-21

frg-facesolve already finds 23 markers on both bases' default heads (head top, forehead, bridge, nose base, mouth, chin, eyes, brows, ears, jaw). Their vertices, read on the evaluated body, give the anchors in the head frame, so a reshaped body moves them. The brows and lashes and the hairline are placed from them; no landmark data is shipped.

### the hairline
- refers-to: src/head.rs :: hairline_density, chart_centre
- kind: decision
- logged: v0.10.0 · 2026-12-21

A growth density per skin vertex. Our table of hairline heights by azimuth round the chart centre (degrees from the front: 0, 28, 46, 60, 70, 78, 96, 112, 130, 180), in head-relative heights: the front hairline one lower face (nose base to chin) times 0.95 above the brows (the face in thirds), a slight temple recess, the sideburn dipping below the ear marker, a band over the ear, and the nape at the mouth less 0.15 lower faces; soft over 5 mm. The ears are cleared within 3.5 cm of the ear marker. Two filters keep it on the outer scalp: the vertex normal must face away from the chart centre (smoothstep 0.1 to 0.4 of the cosine), and only the hair region joined over the skin to the top of the head is kept (`connected_to_top`). The second was needed on MPFB2, whose head skin includes the inside of the mouth: its roof faces away from the centre and sits at nape azimuths, and grew hair until the connected-region rule removed it. The chart centre sits between the ears and the top, 45 % of the way from the ears toward the forehead. Tuned by eye on renders of both default heads; scalp hair area comes out 561 cm2 (MHR) and 652 cm2 (MPFB2).

### the skin it grows on
- refers-to: src/head.rs :: head_and_neck_skin
- kind: decision
- logged: v0.10.0 · 2026-12-21

The connected skin at least half weighted to the neck joint or below, holding frg-facesolve's head skin. Head weight alone (frg-facesolve's mask) stops above the nape on MPFB2, whose neck joint owns that skin; with it the MPFB2 nape had 66 rooted fibres in a test style against 1,313 on MHR, with the neck included 543.

### the two fields from the closed body
- refers-to: src/head.rs :: Head::field, Head::body, FIELD_CELL, BODY_CELL, BODY_BOX
- kind: decision
- logged: v0.10.0 · 2026-12-21

Hair is kept off the character by signed distance fields, not by the head skin alone: the head skin is open at the neck, and a field of an open mesh has no clear inside (strands below the head read 11 cm "inside"). Capping the hole fixed the sign only partly, so both fields are built from the whole closed body's triangles near their box: a fine one (4 mm cells) over the head skin's bounds plus 5 cm, and a coarse one (8 mm) over the neck, shoulders, chest and back (x within 34 cm, y from 62 cm below to 8 cm above the head joint, z from 24 cm behind to 26 cm in front). Triangles within 6 cm of a box are used, which keeps every distance inside the box right. Building both takes about 0.8 s per head on this machine.

### the capsules
- refers-to: src/head.rs :: Head::from_body (capsules), low_quartile
- kind: decision
- logged: v0.10.0 · 2026-12-21

Body proxies for frg-hairsim (spec 5.3): neck to head, two chest capsules side by side, each shoulder (clavicle to upper arm) and each upper arm. Radii are the lower quartile of the distances from the segment to the skin vertices that bone owns (times 0.9 to 0.95), and the chest uses the 10th percentile as its radius with the two capsules set apart by 0.8 of the gap to the median, because one round capsule round a flat torso held authored hair 5 to 8 cm inside it. Capsules sit inside the body by design; the fields are the accurate colliders.

## src/scalp.rs

### bindings
- refers-to: src/scalp.rs :: Binding, Scalp::point_on
- kind: rationale
- logged: v0.10.0 · 2026-12-21

A root is a scalp triangle and barycentric weights (spec 5.1: a root binding on the scalp), so it follows the scalp through shape and expression changes; `point_on` reads it on another placement of the same vertices.

### root sampling
- refers-to: src/scalp.rs :: Scalp::sample, Scalp::candidates
- kind: decision
- logged: v0.10.0 · 2026-12-21

Candidates six times the wanted count, by triangle area times its largest vertex density, each kept with probability density over that largest density (so the hairline thins), then farthest-point selection with distances scaled by the square root of the candidate's density. Even spacing matters more than exact density for guides; followers carry the density. 400 to 460 guides give about 1 cm spacing on both heads.

### Horn's fit
- refers-to: src/scalp.rs :: rigid_fit
- kind: rationale
- logged: v0.10.0 · 2026-12-21

The rotation and translation between two placements of the scalp by Horn's closed form with unit quaternions (J. Opt. Soc. Am. A 4(4), 1987): the largest eigenvector of the 4 by 4 matrix from the weighted cross-covariance, found by power iteration with a shift so it converges to the largest eigenvalue. `Head::follow` uses it to carry a groom with the head.

## src/field.rs

### the closest-point transform
- refers-to: src/field.rs :: Field::in_box
- kind: decision
- logged: v0.10.0 · 2026-12-21

Exact distances to each triangle in the cells round it (Ericson's closest point on a triangle, Real-Time Collision Detection 5.1.5), then two raster sweeps, forward and backward, that offer each cell its 26 neighbours' closest triangles: a closest-point transform in the manner of Mauch's CPT and of fast sweeping (Zhao 2005), far cheaper than a brute search. The sign is the side of the closest point's interpolated vertex normal, which needs a closed mesh. Distances are sampled trilinearly; the gradient is central differences at half a cell.

### values outside the grid
- refers-to: src/field.rs :: Field::distance, Field::contains
- kind: decision
- logged: v0.10.0 · 2026-12-21

Outside the grid the value is the nearest border value plus the distance to the grid, which is continuous. An earlier version took the larger of the border value and zero, which jumped where the body crosses a face of the grid and made a false surface that held simulated strands stretched by 20 to 40 %. Users that care (frg-hairsim) only trust a field inside it (`contains`).

## src/recipe.rs

### the six-region length map
- refers-to: src/recipe.rs :: Lengths::at
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.1: styles are recipes. A length at front, top, crown, side, back and nape, blended by Gaussian weights of the angle between the root's chart direction and each region's centre (0.6 radian width). Fades, undercuts, layers and mullets are written as length differences between regions; the blend makes them smooth.

### combing
- refers-to: src/recipe.rs :: Grower::comb, Grower::strand
- kind: decision
- logged: v0.10.0 · 2026-12-21

Each strand starts along its root normal (lifted by `lift`) and is steered in 4 mm steps by a combing direction on the surface's tangent plane and by gravity, which grows over the first 6 cm. The combing direction is the flow (down, back, forward, up, out) with a term that wraps it over the head where the plain direction has no tangent part: "back" on the forehead goes up, "down" on the crown spreads outward, "forward" at the back goes up. A part (centre, or a side part at an angle, as an x offset of a vertical plane) adds a push away from the part line that fades over 0.6 of the head half-width, on the top and front only. Down and out flows also push front strands sideways and back off the face. Constants are ours, tuned on renders of all 26 library styles on both heads.

### holding hair off the head and body
- refers-to: src/recipe.rs :: Grower::push_out, BODY_SKIN
- kind: decision
- logged: v0.10.0 · 2026-12-21

Each step is pushed out of the head field to a clearance (1.2 mm plus the recipe's volume, growing in over the first 2 cm, more for roots higher on the head so crown hair lies outermost, plus the texture's curl radius so curls have room) and out of the body field to 4 mm plus the curl radius, two passes. After growing, `Fibres::refit` pushes followers out the same way. Across all 26 library styles on both heads, at most 21 of up to 1.3 million fibre points sat more than 1 mm inside the head or body (most styles none).

### fringe and hem
- refers-to: src/recipe.rs :: Fringe, Hem, Grower::below_hem, Grower::in_fringe
- kind: decision
- logged: v0.10.0 · 2026-12-21

A fringe takes the roots within a width (degrees of azimuth) of the front and a depth (degrees of elevation) behind the hairline, combs them forward (swept to one side, or for a curtain split at the middle and swept out) and ends them a set distance below the brow line. A hem is a blunt cut: a plane a height above the chin, tilted front to back; strands end where they pass below it.

### updos
- refers-to: src/recipe.rs :: Updo, Grower::updo, Grower::anchor, advancing
- kind: decision
- logged: v0.10.0 · 2026-12-21

All hair walks over the surface toward a band at a chart azimuth and elevation (each step along the tangent toward the band, pushed out to 2.5 mm), then a ponytail hangs from the band with each strand at its own spot in an 11 mm band fanning to 3 cm, or a bun coils round the band's axis. The band is found by marching in from outside along its direction (from inside, MPFB2's head centre reads as outside because the nearest surface there is internal, and the band landed in the skull). The hold of an updo strand is the share of its length up to the band (all of it for a bun), so dynamics leaves the gathered part alone. Paths keep only points that advance at least 2 mm and do not turn back, so no station collapses.

### texture
- refers-to: src/recipe.rs :: Texture; src/groom.rs :: Curl
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Straight, wavy, curly, coily and loc textures are one helix per lock (radius, turns per metre, ramp from the root, variance per lock), drawn when fibres are made (see fibre.rs); 24 stations per guide cannot carry a tight curl, so the guide stays the lock's axis.

## src/edit.rs

### records rather than commands
- refers-to: src/edit.rs :: Edit, apply, replay
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.2: every edit is a record, and replaying the records in order on the same grown groom gives the same groom. Screen-space tools (sculpt, scissors, root-length trace) record their result, not the gesture, through generator functions (`sculpt`, `scissors`, `root_length_trace`) that take a `View` (a column-major view-projection matrix of the head frame and a viewport size), so a record replays without a camera. The records are serde enums tagged by `op`, which is the form the `.fgroom` file and the library use.

### units of the records
- refers-to: src/edit.rs :: Station, UNIT_M, ROOT_LENGTH_LIMIT_MM
- kind: decision
- logged: v0.10.0 · 2026-12-21

As the spec gives: sculpt displacements per guide from the first moved station, in hundredths of a millimetre as integers; scissors ends per fibre id in thousandths of the fibre's length; root length offsets in hundredths of a millimetre, held within 120 mm.

### each edit's meaning
- refers-to: src/edit.rs :: apply
- kind: decision
- logged: v0.10.0 · 2026-12-21

Sculpt moves stations by a smooth screen falloff (1 - d^2)^2, never the root. Part spreads, closes or lifts both sides of a part line by rotating each segment about an axis through the root, the angle fading to 30 % along the lock and over the part's width. Shape resamples a traced path at the guide's own arc fractions, scaled to keep the guide's length, root fixed. Cut sweeps spheres along a path and ends guides and fibres at their first station inside. Trim and refine's stagger shorten fibre ends by up to a fifth of the length, at random per fibre. Curl sets each lock's helix, varied per lock. Tint and untint paint a key colour's weight onto root, middle, tip or accent fibres. Pin and hold paint the values dynamics reads. Root length adds length at the root (the lock slides out) or removes it there. Refine scales thickness, gathers followers to the guide (negative spreads), softens bends (Laplacian smoothing that keeps span lengths) and staggers tips. Blend moves guides toward another version's stations except protected lock groups. Fit is the silhouette box: width and lower width scale offsets from the midline, crown height lifts top locks, hanging ends drop the lower ends, back depth pushes the back out, forehead clearance moves front hair forward, extend ends lengthens or shortens at the tip, ends forward brings the tips forward; then refit. Group sets, adds to, removes from or deletes a named lock group. Followers and colour replace those settings.

### refit
- refers-to: src/edit.rs :: refit; src/fibre.rs :: Fibres::refit
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Pushes stations out of the head and body fields and capsules to 1.5 mm, three passes, then restores each span's length from the previous station, so a lock keeps its length. Spec 5.2's "refit followers against the character on release".

## src/fibre.rs

### followers in the guide's frame
- refers-to: src/fibre.rs :: fibres
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.1: followers ride the guide in its tangent frame. The guide is resampled smoothly (centripetal Catmull-Rom, Yuksel, Schaefer and Keyser 2011) and given rotation-minimising frames by the double reflection method (Wang, Juttler, Zheng and Liu, ACM TOG 27(1) 2008). Each follower's root is a random point of a disc on the scalp's tangent plane at the guide root (radius 0.6 times the mean root spacing times `spread`), flattened along the strand direction by `fill` (the fan across the lock), and carried along the guide in its frame, drawn toward the axis toward the tip by clump and gather. Roots are then seated on the nearest scalp triangle near the guide. Strays (`flyaways`), frizz (a small fast helix per fibre) and per-fibre ends (trim stagger, cuts, scissors) follow. Fibre ids are guide times 1024 plus child, so a scissors record names the same fibre after a replay; the followers settings must not change between the cut and its use, which the record order guarantees.

### curl (the GroomLab-style lock curl and its licence check)
- refers-to: src/fibre.rs :: fibres (curled); src/groom.rs :: Curl; ../../NOTICE.md
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.2 says the reference app's lock curl is adapted from GroomLab (Apache-2.0): a helical offset along the lock with radius, frequency and phase, using travelled distance as well as chord for continuity. Licence check, 21 December 2026: GroomLab (github.com/thekesslereffect/groomlab) is Apache-2.0, Copyright 2026 Nick Rutlinh, with a NOTICE file; its Blender add-on under `hosts/blender/addon/` is GPL-3.0-or-later and was not opened; the GroomLab name and logo are its author's trademarks. No GroomLab code was read or copied: the curl here is the textbook helix about a curve's rotation-minimising frame, offset = r(s) (n cos a + b sin a) with a = 2 pi (f s + phase), the angle by the travelled arc length s and the radius growing in by the chord from the root (so a lock that curves back near its root does not jump). Because the behaviour is credited to GroomLab in the spec, NOTICE.md gains an attribution row naming GroomLab, its licence and its author, and stating that no code was taken; the integrator writes it from this lane's notes.

### taper and colour
- refers-to: src/fibre.rs :: fibres
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Spec 5.1's taper: radius = width times radius scale times thickness times (1 - 0.92 t^4). Colour: the pigment's preview colour at the root moving to the tip-lightened pigment by t^1.5, grey fibres at the groom's grey share, then the four tint zones (root fading out over t 0.1 to 0.35, tip fading in over 0.6 to 0.9, middle between, accent on a quarter of the fibres).

## src/pigment.rs

### the absorption coefficients and where they come from
- refers-to: src/pigment.rs :: EUMELANIN, PHEOMELANIN, Pigment::absorption
- kind: decision
- logged: v0.10.0 · 2026-12-21

Fibre colour from melanin amount, redness and dye (spec 4.5 for lashes, used for all hair). The absorption per unit concentration of eumelanin (0.419, 0.697, 1.37) and pheomelanin (0.187, 0.4, 1.05) are the published values of d'Eon, Francois, Hill, Letteri and Aubry, "An Energy-Conserving Hair Reflectance Model" (EGSR 2011), used the same way in PBRT's hair model: measured physical constants, not code. Our mapping: total concentration 8 m^2 for melanin m, split by redness; the dye adds -1.6 a ln(dye colour). The preview colour is the transmittance through a depth of 1.6 times 0.92, tuned so 0.25 reads blond, 0.55 brown and 0.9 near black; a renderer takes `concentrations()` and `absorption()` instead.

## src/brow.rs

### the brow chart
- refers-to: src/brow.rs :: BrowStyle
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: brows are individual hairs from guide fields per side in a neutral skin millimetre frame. Our chart per side: u lateral (millimetres from the eye marker's vertical line, mirrored for the right), v up from the brow marker's height. A style is three points (inner end, arch peak, tail) joined by a centripetal Catmull-Rom spline, a thickness at each (the last fifth tapering further), hairs per square millimetre, hair length and angle at the inner end, body and tail, lift off the skin, bend back to it and jitter. Upper rows lie flatter and lower rows rise more (14 degrees per unit across), the herringbone of a real brow. Constants of the 12 library styles are ours, read off renders on both heads; about 200 to 560 hairs per brow.

### hairs and their binding
- refers-to: src/brow.rs :: Frontal, BrowStyle::grow
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: bound orthographically to the forehead triangles. `Frontal` finds the frontmost head skin triangle under a head-frame (x, y) looking down -z, prefiltered to the brow's box, and gives the point, its triangle and barycentric weights (the binding) and the skin normal. Each hair leaves the skin along the chart angle in the skin's tangent plane, lifted, and bends back toward the skin, kept 0.2 mm off it by the head field; checked on all 12 styles on both heads with no hair point inside the skin.

### ribbons
- refers-to: src/brow.rs :: Ribbons
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Each hair is a strip facing the skin normal (so it reads from the front), width tapering as 1 - t^1.5 to nothing at the tip, alpha from 0.95 at the root to 0.35 at the tip as vertex alpha, the pigment's colour as vertex colour. Lash cards use the same type.

## src/lash.rs

### lid lines from the opening or a fitted curve
- refers-to: src/lash.rs :: lids
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: lash cards from the head. The two bases differ: MPFB2's skin opens into the eye socket (about 30 mm deep), MHR's is closed over the eyes. A depth map of the head skin from the front (0.5 mm cells, 44 by 30 mm round the eye marker) marks cells more than 6 mm behind the window's median depth; the opening is the connected region of such cells nearest the eye marker, accepted only if it does not reach the window's edge and spans 0.3 to 0.75 of the distance between the eyes (an earlier test without these took the sloping sides of the face for a 152 mm lid). Its top and bottom edges column by column are the lid margins. Where there is no opening, an almond curve about the eye marker sized from the distance between the eyes (half-width 0.22, upper height 0.07, lower 0.055, a slight outer lift) is laid on the skin. Both are smoothed and resampled to 24 points from the inner corner. Results: MPFB2 from its opening, 22 mm wide (the corners are shallower than the depth test); MHR from the curve, 28 mm.

### cards
- refers-to: src/lash.rs :: LashStyle::card
- kind: decision
- logged: v0.10.0 · 2026-12-21

A strip of quads along each lid line, five rows from the margin outward, leaning a little outward toward the outer corner and curling up (down for the lower lid) by the style's curl profile; its height at each point is the style's length profile there. Texture coordinates: u along the lid, v from root to tip, upper lashes in the top half of the map and lower lashes in the bottom half.

### coverage maps
- refers-to: src/lash.rs :: LashStyle::coverage
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: coverage maps generated per style with a seed and two profiles. Each lash is a tapered stroke drawn with an antialiased disc from its root on the band's lid edge to its tip, its length 65 to 100 % of the band, leaning outward toward the outer corner, and every few lashes (3 to 7 by the clump value) pulled toward a shared clump tip. The map is RGBA8: the lash colour from the pigment in RGB, coverage in A. 512 by 128 by default; coverage 7 to 17 % across the library.

## src/mesh.rs

### our mesh-to-groom method
- refers-to: src/mesh.rs :: mesh_to_groom
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.4 says the reference app converts hair cards or a blockout mesh with a C++ WebAssembly library (AnyHair, Apache-2.0); the brief asks for our own method, and nothing of AnyHair was read or used. Ours: weld the mesh, split it into connected parts, and call a part a card if it has open edges and a blockout if it is closed. On each part, the geodesic distance (Dijkstra over edges) from its root: for a card, its vertices within 8 % of the part's head-distance range of the scalp; for a blockout, the parting line (centre, or 2.5 cm to one side, on the top) or the crown. The flow is the surface gradient of that distance per triangle (the standard linear-triangle gradient), averaged to the vertices by area and smoothed over the vertex graph 0 to 12 times (`precision` 1 to 0). Strands start at random points of each card's root band (the first 15 % of its distance) or wherever a blockout lies within 5 cm of scalp that grows hair, and step 4 mm along the interpolated flow, projected back onto the part (closest point through a triangle grid), until the distance stops growing or they leave the part. A blockout's strands are carried in toward the head by the volume loft (a random layer per strand between the shell and the clearance), a card's are offset up to 5 mm off the card. Each strand is joined to the nearest scalp root, pushed off the head by the clearance and resampled; guides are the strands with the farthest-spread roots (farthest-point), resampled to 24 stations and bound to the scalp. The mesh is turned so its front axis faces +z first.

### its settings
- refers-to: src/mesh.rs :: MeshOptions
- kind: rationale
- logged: v0.10.0 · 2026-12-21

As spec 5.4 lists them: front axis, parting mode, strand count, points per curve, flow precision, root and tip radius, volume loft, head clearance, and the finish (followers: children, density, radius scale, clump, flyaways), plus the guide count and a seed.

### what it was checked on
- refers-to: src/mesh.rs
- kind: rationale
- logged: v0.10.0 · 2026-12-21

On both heads, in a scratch program not committed: 147 cards of 16 mm built from a long wavy library groom gave 3,000 curves and 200 guides whose middle stations lie on average 11 mm (MHR) and 16 mm (MPFB2) from the nearest source guide, in about 2 s; a closed ellipsoid shell over the head with a centre parting gave 3,000 curves and 260 guides of 3 to 37 cm following the shell, in about 3 s. Rendered and looked at.

## src/file.rs

### our own `.fgroom` format, not the reference app's
- refers-to: src/file.rs :: GroomFile
- kind: decision
- logged: v0.10.0 · 2026-12-21

The spec describes the reference app's `.hair` file (a ZIP of style JSON and solved curves). Form3d law 6 rules out copying another product's format, and a ZIP reader is a dependency we do not need, so `.fgroom` is ours, in the family's container style (F3BODY's): little-endian, the magic `FGROOM\0\0`, a format number (1), a section table of (tag, offset, length), 4-byte aligned sections. `META` is JSON: `{"format": 1, "file": ..., "guides": n}` with the name, description, kind (hair, brow or lash), the recipe, the brow or lash style, the edit records and the groom without its guides; `GUID` holds the solved guides as binary (root triangle and weights, lock, hold, end, pin, curl, thickness, gather, stagger, four tints, 24 stations as f32). A library style is META alone (recipe and edits), which an app grows on the user's head; a saved groom adds GUID. A reader refuses another format number, a section out of range, a guide count that differs between META and GUID, and guides of another station count.

### the layout
- refers-to: src/file.rs :: GroomFile::to_bytes, GroomFile::from_bytes
- kind: decision
- logged: v0.10.0 · 2026-12-21

META nests the struct under `file` instead of flattening it: serde's flatten cannot read integer map keys, and the per-fibre scissors ends are a map keyed by fibre id (found when a round trip of an edited groom failed).

### what was checked
- refers-to: src/file.rs
- kind: rationale
- logged: v0.10.0 · 2026-12-21

In the scratch program on both heads: a groom with a recipe, 19 edit records of every kind and its solved guides (620 to 710 kB) wrote and read back equal; regrowing the read recipe and replaying the read edits gave the saved groom exactly; a file cut in half was refused with "section META is out of range".

## what is not there yet
- refers-to: frg-groom
- kind: todo
- logged: v0.10.0 · 2026-12-21

Alembic and GLB lock-card exports (spec 5.4) are frg-export's (form3d 0.14.0). Thumbnails for the library are the apps'. The hairline table is one adult hairline; receding or child hairlines are not offered (no child is reachable in the family). Follower roots are not re-bound per follower to scalp triangles (they ride their guide), so a strong local scalp stretch moves a lock's fibres together.
