# HASHOUT_LOG · frg-look

Living context log for `crates/frg-look`. In-code comments stay near zero; the reasons, the sources, the constants and how they were chosen live here, anchored to the file and symbol. Newest entry first within each file.

## Table of contents

- the crate as a whole · why a new crate, its name, version and dependencies; no patent area
- src/spectral.rs · the Wyman fits and the licence check; equal-energy white and the matrices
- src/pigment.rs · the epidermis reflects as a thin forward-scattering layer (P-023); the licence check of the spectra; our hemoglobin bands; melanin and baseline laws; two layers by Kubelka-Munk; the gain and its chroma compression; the defaults
- src/profile.rs · the profile from our own optics, fitted by six Gaussians; the curvature lookup; mean free path for a path tracer
- src/specular.rs · two GGX lobes under one Fresnel
- src/regions.rs · anchors instead of a body; what each modifier does to the pigment
- src/detail.rs · a skin sample on a torus; pores, furrows, flakes and micro relief; cavity and roughness; detail from a photo
- src/noise.rs, src/image.rs · seeded noise that wraps before it hashes; a small float image
- src/makeup.rs · a face chart instead of a UV layout; masks as soft shapes; how layers composite
- src/eye.rs · the schema and what the ranges measure; the iris palette; the polar atlas and its cached bands; sclera vessels; the eye texture
- src/noise.rs :: bump · fixed for negative arguments
- src/record.rs · the subsurface colour is the whole skin's albedo (S-formshot-011); one record for the whole look; bytes and versions; the OpenPBR mapping
- examples/bake.rs · the looks pack's generator
- src/lib.rs · one clippy lint allowed
- form3d 0.19.0 · tables made once

## form3d 0.19.0

### tables made once
- refers-to: src/spectral.rs :: exp, both; src/pigment.rs :: quick_reflectance, quick_color, spectra, gain; src/image.rs :: Image::blur
- why: a skin colour is asked for at every vertex. The matching functions, the white, the matrices and the absorption of each pigment at each wavelength never change, so they are made once; the gain keeps its last reference, which is the same for a whole body. Five calls of the system's exponential a wavelength became two of our own, a short series without branches that the compiler takes for several wavelengths at once; the reflectance of a vertex costs a quarter of what it did. The blur walks rows and not columns, adding in the same order as before.
- exact where it is stored: the series is off by a unit in the last place, and that changed the pigment table and the curvature picture that form3d-looks 0.2.0 holds. So `color`, `reflectance`, `km_layer` and `epidermis_beam` take the system's exponential as before, and only `quick_color` and `gain`, which are asked for at every point, take the series. Both go through `spectra`, so there is one formula. After any change here run `python3 form3d-looks/pack.py --check`.
- checked: body colours differ by at most 0.003 of full scale, 0.00002 in the mean; eye pictures not at all; all 46 files of the looks pack are the same bytes.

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

### the epidermis reflects as a thin forward-scattering layer (P-023)
- refers-to: src/pigment.rs :: reflectance, epidermis_beam, hg_backward, EPIDERMIS_ANISOTROPY; src/profile.rs :: subsurface_color
- kind: fix
- logged: v0.16.0 · 2026-12-21

Dark skin read grey-brown and the epidermis thickness barely acted (P-023). The cause was the epidermis's own reflection: Kubelka-Munk with S = 0.75 sigma_s' treats every layer as diffusive, but the epidermis (35 to 160 um) is thinner than one transport length (1 / sigma_s', about 0.1 to 0.3 mm in the visible), and its real scattering is strongly forward. So KM returned far too much light from the melanin layer itself, and that light has the flat, slightly blue spectrum of sigma_s' / sigma_a (the Rayleigh part of the scattering law lifts blue): at melanin 0.3 the epidermis alone was 0.046 / 0.036 / 0.027 of the 0.11 / 0.07 / 0.05 total, and at 0.5 almost all of it. The same split was the cause of S-formshot-011 (the dermis part alone was handed on as the whole colour, see src/record.rs), so both are fixed together. Now the beam enters at normal incidence (the searchlight geometry Christensen and Burley's albedo scaling assumes, which is how a path tracer reads the colour) and the epidermis's own reflection is single scattering with a Henyey-Greenstein phase function, g = 0.8 (van Gemert, Jacques, Sterenborg and Star, "Skin optics", IEEE TBME 1989, report about 0.8 for the epidermis in the visible): sigma_s = sigma_s' / (1 - g), the share scattered into the back hemisphere at normal incidence B(g) = (1 - g) / 2g ((1 + g) / sqrt(1 + g^2) - 1) (0.051 at 0.8), the light leaving diffusely (a path factor of 2 on the way out), so R_epi = sigma_s B (1 - exp(-3 sigma_a d)) / 3 sigma_a. The light let in is exp(-sigma_a d) minus that; the dermis stays a semi-infinite KM layer and its light leaves through the epidermis by KM's diffuse transmittance with the interreflection, R = R_epi + T_in R_2 T_1 / (1 - R_1 R_2). Still closed form and monotone in every parameter. `subsurface_color` (the dermis part) follows the same split.

Where the single-scattering condition holds (added after review): the transport length by our own scattering law is 80 um at 400 nm, 109 at 450, 137 at 500, 188 at 600 and 227 at 700, so the default 90 um epidermis is thinner than it from about 420 nm up and the thickest, 160 um, only from about 540 nm up. Below that the layer returns more of its own light than its multiple scattering would (0.5 of the beam at 400 nm, 160 um and no melanin), a limit of the model and not a leak: the reflected and transmitted shares never sum past 1 and both stay monotone. It is kept, not capped by the Kubelka-Munk value, because that value is the grey this entry removes; thick, pale, blue-end skin is where to look first if a colour is ever off.

Numbers (CIELAB of the linear sRGB colour, D65 white; melanin with eumelanin 0.5 to 0.9 from light to dark): melanin 0.005 L* 77.3 C* 11.1 before, 73.5 and 15.1 after; 0.06 62.0 and 18.5, 58.2 and 25.0; 0.12 51.0 and 18.5, 47.8 and 27.9; 0.2 41.6 and 15.2, 36.2 and 24.4; 0.3 34.5 and 11.6, 27.1 and 17.9; 0.5 26.9 and 8.4, 17.6 and 8.5, hue angle 65 to 51 degrees (redder). Measured skin keeps a chroma of about 15 to 20 down to the darkest groups with a hue near 50 to 60 degrees (individual typology angle studies of skin colour); before, our chroma fell to 8 to 12 from melanin 0.3 on, which is the grey. The darkest end (0.43 to 0.5) is now darker than any measured skin (L* about 18 to 20) and its chroma is still low, because the epidermis's own reflection dominates there; the slider's range is the owner's to narrow if wanted. The parity replay's skin-pigment unit: 13 of 14 compared cases agree in direction, before 9 (thickness 20 um +13.4 % luminance before, +25.9 % after; 200 um -8.9 % and -16.1 %; full melanin red over green -7.0 % and +1.5 %; the one left is the redness at 200 um, clamped to 160, where the thicker layer's own reflection outweighs its melanin). Renders: shots5/engine/S-formshot-011-before.png and -after.png (top row the base colour across eight pigment states, very light to very dark). form3d-looks' baked pigment tables were made with the older reflectance and are re-baked only with a new release of that pack.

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

### freckles gather on the face, not the scalp (S-formsculpt-020)
- refers-to: src/regions.rs :: patch_weight, evaluate, evaluate_all
- kind: fix
- logged: v0.17.1 · 2026-12-22

Patches were weighted by sun exposure alone, which is highest where skin faces up, so on a head most of them sat on the crown. On the head they now follow the anchors: full on the nose and cheeks (reaching one and a half times the anchor's radius), 0.6 on the forehead, faint between them on skin that faces forward, none above the forehead or on the back. The head is the region round a centre behind the forehead anchor, sized by the distance from chin to forehead (full inside 1.45 of it, gone at 1.75), so shoulders keep the exposure rule they had. An app that gives no chin or forehead anchor gets the old rule everywhere. No new role, field or function: adding a `Role` would break every match on it. Checked on both default bodies with the documented anchors, 0.8 mm sampling: mean extra melanin on the scalp 0.020 to 0.000 (MHR) and 0.022 to 0.000 (MPFB2), shoulders and chest unchanged, and the pictures looked at.

The issue also asked for a texture-space evaluation. `evaluate_all` is one: it takes any positions and normals, so an app passes the surface point and normal under each texel. Its doc says so now, and why: a patch is 2 to 4 mm across, about one vertex of a body mesh.

This crate keeps version 0.16.0 for this change. The form3d-looks catalogue names the version of the crate that baked it, and none of its tables uses regional modifiers, so a new number would change that pack's bytes and nothing in it.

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

MHR and MPFB2 have different UV layouts, and an app's sculpted head may have none, so masks do not live in any mesh's UVs. They live on a face chart: a 2D frame between the eyes, x towards the subject's left, y up, one unit the eye spacing divided by 0.9 (eyes at x = 0.45 and -0.45), covering x -1.2 to 1.2 and y -1.75 to 0.65. `FaceFrame::from_eyes` builds it from the two eye centres and the body's up; any point maps to the chart by frontal projection, and `vertex_masks` fades a mask on surfaces turning away from the face's front, so a cheek mask stops before the ear. An app that wants textures samples the chart through its own UVs. `FaceChart` holds where the features sit (our default layout), and `FaceChart::fitted` moves it to a face's measured eye, nose tip, mouth, mouth corner and chin; on the MPFB2 default head (frg-facesolve's markers) those land at nose -0.46, mouth -0.89, mouth corner 0.33 and chin -1.29, a more compact face than the default layout, which the fit follows.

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

## src/eye.rs

### the schema and what the ranges measure
- refers-to: src/eye.rs :: Iris, Pupil, Cornea, Sclera, EyeLook, EyeLook::clamped, PUPIL_RATIO
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 4.6's fields and ranges, every value clamped on use: limbal ring size 0.6 to 0.85 and softness 0.02 to 0.15, saturation 0 to 4, pupil dilation 0.85 to 1.2, cornea size 0.145 to 0.185 and limbus softness 0.03 to 0.15, sclera transmission spread 0.03 to 0.2, vascularity 0 to 2 and coverage 0.1 to 0.4; the iris colours are (u, v) on the palette. The spec gives ranges, not units, so we fixed what each measures. Cornea size is the limbus radius on the eye texture, whose radius 0.5 is 90 degrees off the optical axis; a real limbus sits about 29 degrees off axis (asin of 5.85 mm over a 12 mm eyeball radius), which is 0.161, inside the spec's range, so the default is 0.162. Limbal ring size is where the ring starts as a fraction of the iris radius. The pupil's radius is 0.34 of the iris radius at dilation 1 (our constant). Transmission spread is carried for the renderer (FormShot's subsurface) and not used in the texture. Defaults are ours.

### the iris palette
- refers-to: src/eye.rs :: palette, palette_image, PALETTE_KEYS
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 4.6: brightness rises vertically and hue runs slate blue, sage, hazel to warm brown horizontally. Four key colours of ours at mid brightness (sRGB 86 110 142, 106 126 96, 138 108 58, 96 56 30), interpolated in linear light along u; v runs from 0.16 of the key (dark) to a lightened key mixed 22 % towards a pale grey (light), with a 0.9 power, so a light blue goes pale rather than saturated.

### the polar atlas and its cached bands
- refers-to: src/eye.rs :: IrisBands, iris_atlas, style
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 4.6: a polar atlas from the pupil margin to the limbus, periodic value noise in turns and radius that wraps before it hashes (no seam: the first and last columns of a baked atlas differ no more than any two neighbours, measured 0.79 against 0.91 mean absolute 8-bit difference), fibre phase that bends round the crypts, and octave bands cached separately. `IrisBands` holds the structure, which depends only on the seed and the pattern id: crypts (lens-shaped pits on a periodic cell grid, most likely in the middle of the iris), three fibre bands (40, 80 and 160 cycles round, each one octave), contraction furrows (broken concentric arcs in the outer 45 %), speckles, angular sectors and the collarette's wavy radius. Fibres bend round crypts by an angular push that the crypt pass accumulates per texel (strongest just outside a crypt, zero inside), plus a slight twist. `iris_atlas` then shades colour from the bands without regenerating them: primary and secondary palette colours mixed radially (inside the collarette, by blend and softness), by sectors, or as speckles; fibre lightness, crypt and furrow shadow (shadow detail), a light collarette ridge, a dark pupillary ruff, and saturation scaled about luminance; relief goes to alpha. The pattern id picks one of four styles of ours (fine, crypt-rich, smooth, furrowed) and reseeds. Checked by eye on four looks at 1024 by 128 and on the eye textures.

### sclera vessels
- refers-to: src/eye.rs :: sclera_texture, draw_segment
- kind: decision
- logged: v0.11.0 · 2026-12-20

Spec 4.6: vessels as drifting, branching paths with a defocused deep layer. Each vessel starts at the far edge of the front hemisphere and walks inwards with a tangential drift that is a damped random walk relative to the inward step (so paths meander rather than run straight; the first version drifted per unit of angle and drew straight radial scratches, seen on the render), branching with probability 0.05 per step up to three levels at 0.68 of the width, thinning by 1 % per step and fading as it nears its stop. Coverage sets how far towards the limbus they reach and how many there are (10 + 40 x coverage); vascularity sets their opacity. A second set, wider and purple-red, is drawn into its own layer and blurred (0.6 % of the texture) and darkens the base multiplicatively: the deep layer. The base is the sclera tint, warmer towards the periphery and pinker at the corners. Seeded, no wall clock.

### the eye texture
- refers-to: src/eye.rs :: eye_texture
- kind: decision
- logged: v0.11.0 · 2026-12-20

One texture per eye for the renderer: the front hemisphere in an azimuthal equidistant projection about the corneal apex, the sclera with vessels, the limbus blended over the limbus softness, the iris sampled from the atlas (angle across, radius from the pupil margin down, clamped rather than wrapped vertically), darkened by the limbal ring, and the pupil with its feather; the iris relief in alpha for a bump or parallax input. The cornea itself (refraction, IOR about 1.376) is geometry and material in the renderer, as the FormShot addendum says.

## src/noise.rs :: bump

### fixed for negative arguments
- refers-to: src/noise.rs :: bump
- kind: fix
- logged: v0.11.0 · 2026-12-20

`bump` tested `t >= 1` instead of `|t| >= 1`, so a negative argument far from zero returned a huge value (an iris rendered with a white ring inside its collarette showed it). Every earlier caller passed a distance, which is never negative, so their results do not change.

## src/record.rs

### the subsurface colour is the whole skin's albedo (S-formshot-011)
- refers-to: src/record.rs :: LookRecord::openpbr_skin, OpenPbrSkin::dermis_color; src/profile.rs :: Profile::mean_free_path_for
- kind: fix
- logged: v0.16.0 · 2026-12-21

`openpbr_skin` gave `subsurface_weight` 1 with `subsurface_color` set to the part of the reflectance that passed through the dermis. In OpenPBR a weight-1 subsurface takes the whole diffuse colour from `subsurface_color` (it is the multiple-scattering albedo the renderer inverts into its medium), so FormShot drew the skin far darker and redder than its own base colour: melanin 0.12 gave base (0.303, 0.171, 0.119) and subsurface (0.143, 0.028, 0.000), blue exactly 0 from melanin 0.12 on, near black from 0.3. Now `subsurface_color` is the skin's base colour (the authored albedo carried by the gain, or the pigment colour), so a renderer that takes either gets the same skin; the dermis part stays available as `dermis_color` (new field, serde default, so older serialised values still read) and as `profile::subsurface_color`. The radius follows: `mean_free_path_for` takes the searchlight scaling s(A) at the albedo the renderer is given, so the walk FormShot derives from that albedo spreads as far as our profile (default skin 0.64 mm largest channel, scale 1, 0.80, 0.75; darker skin longer, 1.77 mm at melanin 0.5, because a walk with a low albedo must travel further per step to reach the same mean radius). `mean_free_path` keeps its old meaning (the dermis's own albedo). After (with the pigment fix above): melanin 0.12, eumelanin 0.7, hemoglobin 0.02 gives base and subsurface (0.307, 0.134, 0.072).

### one record for the whole look
- refers-to: src/record.rs :: LookRecord, SkinLook, Subsurface
- kind: decision
- logged: v0.11.0 · 2026-12-20

The lane asks for look records that serialise, for FormShot to render. One record holds the skin (pigment, the reference pigment an authored albedo belongs to, the albedo itself if any, the chroma compression, regional modifiers, specular, subsurface and the detail sample's parameters or a looks-pack tile name), the eyes, the face chart and the makeup layers with their mask recipes. Everything in it is parameters and recipes, never baked pixels, so a record is a few kilobytes, re-fits to a new face and re-bakes at any resolution. Every struct takes serde defaults, so a field added later reads from an older record. The subsurface block carries the spec's raster-preview transmission values (penetration 0.5 to 10 mm, forward scatter, the 32 mm thickness cap) with `transmittance`, exponential attenuation per channel; the thickness bake itself belongs to the viewport that draws it.

### bytes and versions
- refers-to: src/record.rs :: to_bytes, from_bytes, FORMAT, MAGIC
- kind: decision
- logged: v0.11.0 · 2026-12-20

Bytes are `F3LOOK`, the format number and the JSON's length as little-endian u32, then compact JSON: the same body as `to_json`, with a header an app can sniff and a length that catches a cut file. A newer format is refused with its number; an older one reads through the defaults. Checked in scratch: a record with an albedo and a lipstick layer is 2,231 bytes and round-trips equal; a changed format byte and a cut buffer are refused with their messages.

### the OpenPBR mapping
- refers-to: src/record.rs :: openpbr_skin, openpbr_eye, OpenPbrSkin, OpenPbrEye
- kind: decision
- logged: v0.11.0 · 2026-12-20

For FormShot's `material.skin_from_pigment` (FormShot addendum 3.1 item 6 and 4.1): base colour is the pigment output (or the gained albedo), the broad lobe goes to `specular_*` and the oil lobe to `coat_*` with the same IOR (the spec's "clearcoat-like second lobe for oil"; FormShot's coat layers rather than shares a Fresnel, which the addendum accepts), coat weight is the oil weight plus half the T-zone strength, subsurface colour is the dermis-passed part of the reflectance, `subsurface_radius` is the largest channel's mean free path in millimetres and `subsurface_radius_scale` each channel's over it, anisotropy is the forward scatter, and fuzz carries half the peach-fuzz strength in a light tone of the base. Regional variation (oil, wetness, fuzz, pigment per point) is per-texel data the app bakes from `regions`, not part of this uniform mapping. The eye: the cornea shell at IOR 1.376 (spec 6), clear; the sclera's tint, a subsurface radius of ten times the transmission spread in millimetres (0.3 to 2 mm, our mapping), and a specular roughness of 0.18 for the wet surface.

## examples/bake.rs

### the looks pack's generator
- refers-to: examples/bake.rs; ../../../form3d-looks/looks.json, pack.py
- kind: decision
- logged: v0.11.0 · 2026-12-20

The form3d-looks data pack is baked from this crate, and law 4 keeps file I/O out of library code, so the baker is an example (form3d-view's studio example is the precedent): `cargo run -p frg-look --release --example bake -- <looks.json> <out folder>`. It reads the pack's spec, bakes the tiles, sets, masks and tables, and writes PNGs with its own stored-deflate encoder (no image or zlib crate, and the bytes do not depend on a compressor's version) plus JSON with floats rounded or printed in their own shortest f32 form, and `catalogue.json`. It travels in the form3d archive with the crate, so the pack can be rebaked from any form3d version. Two runs here gave byte-identical output (46 files); the pack's HASHOUT_LOG.md has the platform caveat.

## src/lib.rs

### one clippy lint allowed
- refers-to: src/lib.rs
- kind: decision
- logged: v0.11.0 · 2026-12-20

`clippy::needless_range_loop` is allowed for the crate: per-channel and per-sample loops index several arrays at once (R, G and B of a profile, a spectrum and its weights), where an iterator chain over three zips reads worse. Every other lint stays at `-D warnings`.
