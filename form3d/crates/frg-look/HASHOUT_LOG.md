# HASHOUT_LOG · frg-look

Living context log for `crates/frg-look`. In-code comments stay near zero; the reasons, the sources, the constants and how they were chosen live here, anchored to the file and symbol. Newest entry first within each file.

## Table of contents

- the crate as a whole · why a new crate, its name, version and dependencies; no patent area
- src/spectral.rs · the Wyman fits and the licence check; equal-energy white and the matrices
- src/pigment.rs · the licence check of the spectra; our hemoglobin bands; melanin and baseline laws; two layers by Kubelka-Munk; the gain and its chroma compression; the defaults
- src/profile.rs · the profile from our own optics, fitted by six Gaussians; the curvature lookup; mean free path for a path tracer
- src/specular.rs · two GGX lobes under one Fresnel
- src/regions.rs · anchors instead of a body; what each modifier does to the pigment
- src/detail.rs · a skin sample on a torus; pores, furrows, flakes and micro relief; cavity and roughness; detail from a photo
- src/noise.rs, src/image.rs · seeded noise that wraps before it hashes; a small float image
- src/makeup.rs · a face chart instead of a UV layout; masks as soft shapes; how layers composite
- src/lib.rs · one clippy lint allowed

## the crate as a whole

### why a new crate, its name, version and dependencies
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-look
- kind: decision
- logged: v0.11.0 · 2026-12-20

PLAN_full_scope.md section 2 moves the look maths that the FormShot addendum called `form-look` (and v0.2.0 called `fsh-look`) into form3d as `frg-look`, so no app pins another app's crate. Like every crate form3d wrote itself it starts at the pack version it first ships in (0.11.0). Dependencies are glam, serde and serde_json from the workspace table and nothing else, as the addendum asked of the shared look crate (no renderer, no body): FormShot can link it without pulling in frg-body. Anything that needs a body (where the cheeks are, which way is up) comes in as plain points and directions. No new crates.io package, so no NOTICE or pack.py licence row.

### no patent area
- refers-to: src/**
- kind: rationale
- logged: v0.11.0 · 2026-12-20

COMMON.md's patent rule names skinning, deformers, correctives, relaxation, hair dynamics and soft tissue. Nothing here is one of those: colour science, layered reflectance, diffusion profiles, specular lobes and procedural textures, all from published academic methods named in each entry. No deformer code, so law 9 is not engaged.

## src/spectral.rs

### the Wyman fits and the licence check
- refers-to: src/spectral.rs :: cmf
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6 names the analytic CIE colour matching fits of Wyman, Sloan and Shirley, "Simple Analytic Approximations to the CIE XYZ Color Matching Functions", JCGT 2(2), 2013. Checked on 20 December 2026: the paper is published under CC BY-ND 3.0 (copyright the authors) and grants nothing separate for its listings. We use the multi-lobe CIE 1931 fit as a published method: seven piecewise Gaussian lobes, each an amplitude, a centre and an inverse width on each side, written here as our own code from the equation and its coefficient table. Equations and their numeric coefficients are facts of the method, not the paper's expression; no text, listing or figure of the paper is copied, and nothing is redistributed, so CC BY-ND places no condition on the crate. The paper is cited here and in the integrator's NOTICE row as a courtesy. We do not use the CIE's own tabulated observer at all.

### equal-energy white and the matrices
- refers-to: src/spectral.rs :: xyz, Primaries, bradford, channel_weights
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6 asks for the equal-energy illuminant. Each tristimulus channel is normalised by its own CMF sum over the 61 samples (400 to 700 nm every 5 nm), so a perfect white reflector under E is exactly XYZ (1, 1, 1) whatever small error the fit has; checked, white comes out (1.0000, 1.0000, 1.0000) in both outputs. The RGB matrices are built from the published primaries and white points (sRGB from IEC 61966-2-1, AP1 and the ACES white from the ACES specification) rather than typed in, and a Bradford adaptation (its published 3 by 3) carries E's white to the space's white, so white stays white. `channel_weights` reduces spectral coefficients to one value per sRGB channel by the positive part of each channel's response, which the diffusion profile needs. 5 nm is fine enough for the smooth melanin laws and for our hemoglobin bands, whose narrowest side is 6.3 nm wide.

## src/pigment.rs

### the licence check of the spectra
- refers-to: src/pigment.rs :: oxyhemoglobin, deoxyhemoglobin, eumelanin, pheomelanin, baseline, scattering
- kind: decision
- logged: v0.11.0 · 2026-12-20

PLAN_full_scope.md section 8 required this check before form3d 0.11.0. Spec 6 names tabulated molar extinction spectra of hemoglobin from Prahl (OMLC). Checked on 20 December 2026: omlc.org/spectra/hemoglobin/ and its summary table carry only "Copyright 1999 Scott Prahl" (the table page, 1998) and no licence, terms or permission of any kind; the data were compiled from Gratzer and Kollias. Under COMMON.md and form3d law 5 that is unlicensed data, so the table is not used, copied, sampled or shipped. A search for the same data under a permissive licence found only redistributions inside other packages (skinoptics is GPL-3.0-or-later, which is worse, and none relicenses Prahl's table, which a downstream package could not do anyway). The melanin side needs no table: the eumelanin and pheomelanin absorption laws (6.6e10 nm^-3.33 and 2.9e14 nm^-4.75 mm^-1), the baseline absorption (0.0244 + 8.53 exp(-(nm - 154) / 66.2) mm^-1) and the reduced scattering (14.74 nm^-0.22 + 2.2e11 nm^-4 mm^-1, half in the dermis) are published equations, taken from Donner and Jensen, "A Spectral BSSRDF for Shading Human Skin", EGSR 2006, eqs. 3 to 5 and 8 (which credit Jacques and others for the underlying fits). The OMLC melanin pages likewise carry copyright lines without a licence, but what we use from that line of work is only the equations as Donner and Jensen publish them. If the owner later licenses a measured hemoglobin table, `blood` is the one place it would enter.

### our hemoglobin bands
- refers-to: src/pigment.rs :: oxyhemoglobin, deoxyhemoglobin, band, blood
- kind: decision
- logged: v0.11.0 · 2026-12-20

In place of the table, each form of hemoglobin is our own analytic band model: a sum of asymmetric Gaussian bands in wavelength (each side its own width) plus an exponential red tail. Oxyhemoglobin has the Soret band near 413 nm, the two Q bands near 539 and 579 nm, a broad blue shoulder and a slow red tail; deoxyhemoglobin has its Soret band near 434 nm, one broad Q band near 558 nm, a blue shoulder and a steeper red tail (it absorbs far more than oxyhemoglobin from 600 to 700 nm, which is what makes poorly oxygenated skin bluish). The constants were set in scratch by a bounded least-squares fit in log space to rounded band positions and magnitudes as the literature reports them (two significant figures: Soret peaks about 5e5 cm^-1 M^-1, Q bands about 5e4, oxyhemoglobin's red floor about 3e2 and deoxyhemoglobin's about 2e3 at 700 nm), never to a measured table; the fit stays within about 12 % of those targets in log terms at every point, far below what a 61-sample skin colour can show. Whole-blood absorption assumes 150 g/L of hemoglobin at 64,500 g/mol, mu_a = ln 10 x C x epsilon, converted to mm^-1.

### two layers by Kubelka-Munk
- refers-to: src/pigment.rs :: km_layer, km_infinite, reflectance, Optics
- kind: decision
- logged: v0.11.0 · 2026-12-20

The spec's "Donner and Jensen style pigment laws" set the absorption of each layer: epidermis C_m [beta sigma_em + (1 - beta) sigma_pm] + (1 - C_m) sigma_base, dermis C_h [S sigma_oxy + (1 - S) sigma_deoxy] + (1 - C_h) sigma_base. For the reflectance we do not use their multipole BSSRDF; we use the classical Kubelka-Munk solution (Kubelka and Munk 1931; Kubelka 1948 for the layer composition): an epidermis of the given thickness over a semi-infinite dermis, R = R1 + T1^2 R2 / (1 - R1 R2), with K = 2 sigma_a and S = 0.75 sigma_s'. It is closed form, cheap per sample and monotone in every parameter, which a slider needs. Checked against a numpy prototype written the same way: identical to within one 8-bit step. Melanin 0.005 to 0.5 at 90 um runs from sRGB (212, 182, 181) to (73, 61, 52); more blood reddens and darkens, lower oxygenation turns it towards purple.

### the gain and its chroma compression
- refers-to: src/pigment.rs :: gain, apply_gain, Compression, color
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6: the output is a gain relative to the chosen albedo, so an authored or photographed albedo keeps its detail and the pigment controls move it. The gain is the per-channel ratio of the pigment colour to the colour of a reference pigment state (the one the albedo was authored at; `Pigment::default()` if none). At high optical depth (dark skin, where two small numbers are divided) the ratio's chroma grows faster than the eye expects, so the chroma is compressed in log space: the log ratios are split into their mean (brightness, kept) and the per-channel differences (chroma), which are multiplied by 1 / (1 + strength x max(0, depth - onset)), depth being minus the log of the pigment colour's luminance. Our constants, chosen on renders of the melanin sweep: onset 1.1 (luminance about 0.33) and strength 0.55, so the darkest state (depth 3.0) keeps about half its chroma ratio.

### the defaults
- refers-to: src/pigment.rs :: Pigment::default, MELANIN_RANGE, EPIDERMIS_UM_RANGE, HEMOGLOBIN_RANGE
- kind: decision
- logged: v0.11.0 · 2026-12-20

Ranges: melanin 0 to 0.5 and blood 0.001 to 0.1 (Donner and Jensen's table), epidermis 35 to 160 um (spec 6), eumelanin share and oxygenation 0 to 1. The default is a light to medium skin of our choosing: melanin 0.06, eumelanin 0.7, epidermis 90 um, blood 0.025, oxygenation 0.75.

## src/profile.rs

### the profile from our own optics, fitted by six Gaussians
- refers-to: src/profile.rs :: Profile::skin, dipole, fit_lobes, VARIANCES, subsurface_color; src/linalg.rs :: nnls, solve_spd
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6 names d'Eon's six-Gaussian sum (GPU Gems 3, chapter 14). We keep the representation (six normalised 2D Gaussians per channel, so the raster preview can blur in six separable passes and the curvature lookup integrates them) but not the chapter's published weights and variances: the profile comes from our own pigment model, so it follows the pigment state. Per wavelength sample, the dermis's absorption and reduced scattering give the classical dipole profile (Jensen, Marschner, Levoy and Hanrahan, SIGGRAPH 2001; boundary term from the Groenhuis fit of F_dr at eta 1.4); each sRGB channel averages those profiles by its spectral response. A first version averaged the coefficients instead and fitted one dipole per channel; the blood Q bands near 540 to 580 nm then dominated the red channel's absorption and shrank red's reach to about half, which is why the profiles are averaged, not the coefficients. The six variances are ours, a geometric series from 0.0072 mm^2 with ratio 3.9 (to 6.5 mm^2), chosen so the default skin's three channels fit within about 3 % (L1, area weighted) over eight transport lengths. Weights come from Lawson and Hanson's non-negative least squares (1974) with r dr weighting, then scaled to sum to the subsurface colour: the part of the Kubelka-Munk reflectance that went through the dermis, T1^2 R2 / (1 - R1 R2), clamped into the gamut (at high melanin the blue channel's spectrum is tiny and its sRGB value can dip below zero). A channel with zero albedo keeps its shape at an albedo of 1e-6, so its radius and mean free path stay defined. `scaled` is the spec's per-channel spread multipliers and global scale 0 to 5 (radii scale, variances by its square).

### the curvature lookup
- refers-to: src/profile.rs :: CurvatureLut::bake, biased, largest
- kind: decision
- logged: v0.11.0 · 2026-12-20

For the raster preview: pre-integrated skin shading after Penner and Borshukov ("Pre-Integrated Skin Shading", GPU Pro 2, 2011): light across a circle of radius 1/curvature, clamped cosine convolved with the profile at chord distance 2 r sin(x / 2). The spec's form stores the signed change from Lambert, so flat skin reads zero and the shader adds the table to its own Lambert term; we store exactly that. Axes: cos(theta) from -1 to 1 across, curvature 0 to `curvature_max` mm^-1 down (0.5, a 2 mm radius, covers ears and nostrils), 512 steps round the circle. With the default skin, the largest change is about 0.07 (red, at the terminator, tightest curvature); `biased` maps it into a texture with a range the app picks.

### mean free path for a path tracer
- refers-to: src/profile.rs :: Profile::mean_radius, mean_free_path
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6 and the FormShot addendum: convert the six-Gaussian widths to per-channel mean free path for FormShot's random-walk subsurface (`subsurface_radius_scale`). Each Gaussian's radial distance is Rayleigh distributed with mean sqrt(pi v / 2), so the profile's mean radius is the weighted mean of those. Christensen and Burley ("Approximate Reflectance Profiles for Efficient Subsurface Scattering", Pixar, 2015) give the normalised diffusion profile, whose mean radius is 2.5 d, and the searchlight scaling from d to the mean free path, l = s(A) d with s(A) = 1.85 - A + 7 |A - 0.8|^3. A is the medium's own diffuse albedo (the dermis's Kubelka-Munk R infinity per channel), not the epidermis-attenuated subsurface colour: the random walk simulates the medium, and the epidermis colour reaches FormShot as the subsurface colour. Default skin: mean free path about 0.49, 0.32 and 0.29 mm.

## src/specular.rs

### two GGX lobes under one Fresnel
- refers-to: src/specular.rs :: DualSpecular, ggx, smith_visibility, directional_albedo
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6: a broad skin lobe and a narrow oil lobe sharing one Fresnel from an IOR of 1.25 to 1.65 (default 1.42). The microfacet terms are the published ones form3d-view already uses: GGX (Walter et al. 2007) with alpha = roughness squared, height-correlated Smith visibility (Heitz 2014), Schlick's Fresnel with F0 from the IOR. The lobes are mixed by the oil weight inside one Fresnel factor, which is what "shared Fresnel" means. Our defaults: broad roughness 0.52, oil roughness 0.22, oil weight 0.2; at normal view the specular albedo is about 0.026 (F0 0.030) and it rises to about 0.11 at grazing. `directional_albedo` integrates the lobe over the hemisphere (64 by 64, uniform in cos theta) so a diffuse layer can take one minus it. The mapping to FormShot's OpenPBR fields (broad lobe on `specular_*`, oil on `coat_*` with the same IOR) is in the look record.

## src/regions.rs

### anchors instead of a body
- refers-to: src/regions.rs :: Anchor, Anchors, Role, evaluate, evaluate_all
- kind: decision
- logged: v0.11.0 · 2026-12-20

Regional modifiers need to know where the cheeks, the nose and the elbows are, but frg-look depends on no body crate (see the crate entry). So a region is an anchor: a role, a point in metres and a radius, with a compact (1 - t^2)^2 falloff, plus the body's up and front directions for sun exposure. An app builds the anchors from what it has: on a frg-body body, frg-facesolve's markers give cheek_l and cheek_r, nose_tip, forehead, chin, lip_upper, ear_l and ear_r, and eye_l and eye_r moved down a fifth of the eye spacing give the under-eyes; frg-body's joints give the elbows (lowerarm_*), knees (calf_* on MPFB2) and knuckles (middle_01_*). That mapping, with radii in eye spacings (cheeks 0.75, nose 0.45, forehead 0.9, chin 0.5, upper lip 0.35, ears 0.4, under-eyes 0.32) and joint radii 5, 7 and 4 cm, was checked in scratch on the MPFB2 head and body (rendered and looked at) and is written into the integrator notes for FormCharacter; it is not in the crate.

### what each modifier does to the pigment
- refers-to: src/regions.rs :: Modifiers, evaluate
- kind: decision
- logged: v0.11.0 · 2026-12-20

Every modifier acts on the physical pigment, not on a colour, so it reads right on any skin tone: flush raises blood (x 1 + 1.6 s) and oxygenation on the cheeks, less on the nose and ears; joint redness raises blood (x 1 + 1.2 s) and melanin a little over the elbows, knees and knuckles; under-eye raises blood, lowers oxygenation (the bluish cast of deoxygenated blood), adds a little melanin and thins the epidermis by up to 30 um; mottling modulates blood by 3-octave value noise in space at a scale in metres (3.5 cm by default); sun raises melanin (x 1 + 0.8 s), epidermis (+25 um) and the eumelanin share on surfaces that face up (65 %) or front (35 %); patches are cellular spots in space (one candidate per cell of 9 mm by default, kept with the density probability, radius 18 to 45 % of a cell) that raise melanin up to x 3.5 and shift towards pheomelanin, stronger where the sun reaches. T-zone oil (forehead, nose, chin), sweat (everywhere a little, most on the forehead, upper lip and nose) and fuzz (more on the cheeks, forehead and upper lip) are outputs beside the pigment for the specular and sheen. All constants are ours, chosen on renders of the MPFB2 head and body at default and at full strength. The result is clamped into the pigment ranges.

## src/detail.rs

### a skin sample on a torus
- refers-to: src/detail.rs :: TileParams, tile, SkinTile, TILE_MM_RANGE
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6: a tileable skin sample with a tile width of 40 to 210 mm. Everything is generated on the torus of the tile, so the sample repeats without a seam: lattice and cell coordinates wrap before they are hashed, every directional wave has a whole number of cycles across the tile, and every blur wraps. Checked by eye on a 2 by 2 repeat of the height field: no seam. Height is in millimetres, so the normal map's slope is physical for the tile's size; the normal map is tangent space with x right and y up (an app that wants y down flips green). Defaults are ours: a 40 mm tile at 512 px (0.078 mm per pixel), 110 pores per square cm of 0.11 mm and 0.05 mm deep, furrows 0.75 mm apart and 0.06 mm wide.

### pores, furrows, flakes and micro relief
- refers-to: src/detail.rs :: pore_field, line_field, dry_field, pore_set, line_set
- kind: decision
- logged: v0.11.0 · 2026-12-20

Pores: one candidate per cell of a periodic jittered grid whose spacing follows the density (85 % kept), each an elliptical pit (elongation 1 to 1.8 along a flow angle with up to 17 degrees of jitter, size 0.6 to 1.4 times the pore size, depth with size). Furrows: the first version was two families of warped straight lines at 65 degrees and read as a woven fabric when rendered; skin's furrows form a polygonal network, so the dominant term is now the edges of a periodic cellular field (Worley 1996, F2 - F1, cells about 1.1 furrow spacings, each cell's edges with their own depth), warped by low-frequency periodic noise, with the two directional families kept underneath at 0.6 and 0.4 and broken up along their length. Dryness: raised cell edges and per-cell lift of a finer cellular field (0.32 mm), which also roughens. Micro: 3 octaves of periodic value noise at about 0.2 mm. The pore and line sets are the same fields on their own, so an app can layer them over another sample.

### cavity and roughness
- refers-to: src/detail.rs :: tile
- kind: decision
- logged: v0.11.0 · 2026-12-20

Cavity is how far a texel sits below its neighbourhood: the height minus a wrapped Gaussian blur of radius `cavity_radius_mm` (0.35), divided by 80 % of the pore depth, 1 on open skin and 0 deep in a pit. Roughness is stored as a modulation round 0.5 (dry edges up to +0.35, cavities +0.1) for the renderer to add to the lobe's roughness.

### detail from a photo
- refers-to: src/detail.rs :: extract, PhotoParams, PhotoDetail
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 6's detail extraction from a front reference, given as pixels (8-bit sRGB, 3 or 4 channels), so the crate does no file I/O. The log of linear luminance minus the log of its Gaussian low-pass (sigma a 48th of the short side unless given) is multiplicative shading cancelled; normalised by its mean absolute deviation and clamped at 4, it becomes a relative height (dark read as deep, the usual assumption for skin pores and lines under frontal light), scaled to `depth_mm` (0.06) at a deviation of 3. The albedo is the linear colour divided by the low-pass shading relative to its mean. Checked in scratch on a synthetic photo made from a known tile, lit at an angle and multiplied by a strong left-to-right shading ramp: the recovered height correlates 0.905 with the true height and the albedo is flat across the ramp except for the last few pixels at the clamped edge.

## src/noise.rs, src/image.rs

### seeded noise that wraps before it hashes
- refers-to: src/noise.rs :: hash, Rng, value2, fbm2, value3, fbm3, cells2, cells3
- kind: decision
- logged: v0.11.0 · 2026-12-20

Determinism (form3d's rule: seeded, no wall clock) and seamless tiles from one small module. The integer hash uses Wellons's lowbias32 constants (published as public domain); the generator is splitmix64 (Steele, Lea and Flood 2014). Value noise uses the quintic fade and hashes lattice coordinates after wrapping them by the period, so a period of whole cells gives a field with no seam (spec 4.6 says the same for the iris: wrap before hash); each fbm octave doubles both frequency and period. Cellular noise is Worley's, one jittered point per cell, F1, F2 and the nearest cell's hash.

### a small float image
- refers-to: src/image.rs :: Image, normals_from_height
- kind: rationale
- logged: v0.11.0 · 2026-12-20

Generators return float images (rows top to bottom, channels interleaved) and leave encoding to the caller: the crate writes no files (law 4), and the pack's bake example writes PNGs. The blur is separable and either wraps (tiles) or clamps (photos).

## src/makeup.rs

### a face chart instead of a UV layout
- refers-to: src/makeup.rs :: FaceFrame, FaceChart, CHART_X, CHART_Y, pixel_to_chart, chart_to_uv, vertex_masks
- kind: decision
- logged: v0.11.0 · 2026-12-20

MHR and MPFB2 have different UV layouts, and an app's sculpted head may have none, so masks do not live in any mesh's UVs. They live on a face chart: a 2D frame between the eyes, x towards the subject's left, y up, one unit a ninth of ten of the eye spacing (eyes at x = 0.45 and -0.45), covering x -1.2 to 1.2 and y -1.75 to 0.65. `FaceFrame::from_eyes` builds it from the two eye centres and the body's up; any point maps to the chart by frontal projection, and `vertex_masks` fades a mask on surfaces turning away from the face's front, so a cheek mask stops before the ear. An app that wants textures samples the chart through its own UVs. `FaceChart` holds where the features sit (our default layout), and `FaceChart::fitted` moves it to a face's measured eye, nose tip, mouth, mouth corner and chin; on the MPFB2 default head (frg-facesolve's markers) those land at nose -0.46, mouth -0.89, mouth corner 0.33 and chin -1.29, a more compact face than the default layout, which the fit follows.

### masks as soft shapes
- refers-to: src/makeup.rs :: Shape, Op, MaskRecipe, preset, Kind
- kind: decision
- logged: v0.11.0 · 2026-12-20

A mask is a recipe, not pixels: soft ellipses, tapered strokes along polylines and a lip shape (upper and lower outlines as powers of the width profile with a cupid's bow dip), combined in order by add (max), subtract and multiply, mirrored across the midline, with optional breakup noise. Recipes serialise in the look record, re-fit to a new face, and render at any size (`render`), which is how the looks pack bakes its masks. Built-in shapes for eleven kinds (foundation, concealer, blush, contour, highlight, bronzer, eyeshadow, eyeliner with a wing, brow tint, lipstick, lip gloss) are ours, placed relative to the chart's features and checked by eye on a mask sheet and on the MPFB2 head with a full look applied.

### how layers composite
- refers-to: src/makeup.rs :: Layer, Layer::of, Blend, Surface, composite
- kind: decision
- logged: v0.11.0 · 2026-12-20

Layers apply in order, each with coverage opacity times mask: normal blend lerps the albedo towards the product's colour (foundation, concealer, liners, lipstick), multiply tints it (blush, bronzer, contour, eyeshadow), so a tint keeps the skin's variation underneath. A layer may set roughness (lerped), add gloss (the oil lobe weight, taken as the maximum so a gloss over a matte lip still shines) and shimmer (for the renderer's flake or sheen term). The per-kind behaviour in `Layer::of` is our default; every field stays editable.

## src/lib.rs

### one clippy lint allowed
- refers-to: src/lib.rs
- kind: decision
- logged: v0.11.0 · 2026-12-20

`clippy::needless_range_loop` is allowed for the crate: per-channel and per-sample loops index several arrays at once (R, G and B of a profile, a spectrum and its weights), where an iterator chain over three zips reads worse. Every other lint stays at `-D warnings`.
