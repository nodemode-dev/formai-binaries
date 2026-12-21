# HASHOUT_LOG · frg-look

Living context log for `crates/frg-look`. In-code comments stay near zero; the reasons, the sources, the constants and how they were chosen live here, anchored to the file and symbol. Newest entry first within each file.

## Table of contents

- the crate as a whole · why a new crate, its name, version and dependencies; no patent area
- src/spectral.rs · the Wyman fits and the licence check; equal-energy white and the matrices
- src/pigment.rs · the licence check of the spectra; our hemoglobin bands; melanin and baseline laws; two layers by Kubelka-Munk; the gain and its chroma compression; the defaults
- src/profile.rs · the profile from our own optics, fitted by six Gaussians; the curvature lookup; mean free path for a path tracer
- src/specular.rs · two GGX lobes under one Fresnel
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

## src/lib.rs

### one clippy lint allowed
- refers-to: src/lib.rs
- kind: decision
- logged: v0.11.0 · 2026-12-20

`clippy::needless_range_loop` is allowed for the crate: per-channel and per-sample loops index several arrays at once (R, G and B of a profile, a spectrum and its weights), where an iterator chain over three zips reads worse. Every other lint stays at `-D warnings`.
