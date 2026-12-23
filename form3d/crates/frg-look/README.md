# frg-look

The look of a character as data and pure functions: the spectral skin pigment model, regional skin modifiers, diffusion profiles in their raster and path-tracer forms, the two-lobe skin specular, tileable skin detail and detail from a photo, makeup layers and masks, the eye material schema with its procedural iris and sclera, and the look record FormShot renders. Library code only, no I/O, seeded and deterministic, builds and runs on `wasm32-unknown-unknown`. Dependencies: glam, serde and serde_json only, so a renderer can link it without a body crate. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Skin pigment

`Pigment { melanin, eumelanin, epidermis_um, hemoglobin, oxygenation }` (melanin 0 to 0.5, epidermis 35 to 160 um, blood 0.001 to 0.1, shares 0 to 1) gives a diffuse reflectance spectrum every 5 nm from 400 to 700 nm: an epidermis with eumelanin and pheomelanin over a semi-infinite dermis with blood, each layer's absorption from published laws (Donner and Jensen 2006 for melanin, baseline and scattering) and our own analytic hemoglobin band model, for light arriving at normal incidence: since 0.16.0 the epidermis's own reflection is single scattering with a forward-peaked phase function (`epidermis_beam`, g 0.8), the dermis and the way out through the epidermis are Kubelka-Munk, so dark skin keeps its chroma instead of turning grey. `color` turns it into linear sRGB and ACEScg under the equal-energy illuminant through the Wyman, Sloan and Shirley analytic CIE 1931 fits, with exact white. `gain(p, reference, compression)` is the per-channel ratio that carries an albedo authored at `reference` to `p`, its chroma compressed in log space at high optical depth; `apply_gain` applies it.

No measured spectral table is used or shipped: the hemoglobin table usually cited carries a copyright and no licence (`HASHOUT_LOG.md`).

## Regional modifiers

`regions::evaluate(base, modifiers, anchors, point, normal)` changes the pigment for flush, joint redness, under-eye, mottling, sun, pigment patches, and gives T-zone oil, sweat and fuzz beside it. Regions are anchors (a role, a point, a radius) and the body's up and front, which the app builds from its own landmarks. With a chin and a forehead anchor, patches (freckles) gather on the nose and cheeks and leave the scalp clear. `regions::evaluate_all` takes any points, so paint patches per texel, with the surface position and normal under each: they are about one vertex of a body mesh across, and per vertex they read as blotches.

## Subsurface and specular

`Profile::skin(p)` is the six-Gaussian diffusion profile per sRGB channel, fitted to the dermis's dipole profile averaged over each channel's wavelengths, its weights summing to the subsurface colour; `scaled(spread, scale)` is the per-channel spread and global scale (0 to 5). `CurvatureLut::bake` is the pre-integrated lookup for a raster preview (the signed change from Lambert by normal-light angle and curvature). `mean_free_path` converts the profile to per-channel mean free path for a random-walk subsurface medium (Christensen and Burley's mapping). `DualSpecular` is two GGX lobes (broad skin, narrow oil) under one Fresnel from an IOR of 1.25 to 1.65.

## Detail

`detail::tile(params)` bakes a seamless skin sample (tile 40 to 210 mm): pores, a polygonal furrow network with two directional families, dry flakes and micro relief as a height field in millimetres, its tangent-space normals, cavity and a roughness modulation; `pore_set` and `line_set` give the masks alone. `detail::extract(pixels, ...)` pulls relief, normals, cavity and a shading-free albedo from a front photo given as 8-bit pixels.

## Makeup

Masks live on a face chart (between the eyes, x to the subject's left, y up, the eye spacing 0.9 units), fitted to a face's measured eye, nose tip, mouth, mouth corner and chin. A mask is a recipe of soft ellipses, tapered strokes and a lip shape, mirrored and combined, with eleven built-in kinds; `Layer` adds a colour, opacity, blend (normal or multiply), roughness, gloss and shimmer; `composite` applies layers in order and `vertex_masks` projects them onto a mesh.

## Eyes

`EyeLook { iris, pupil, cornea, sclera, seed }` is the eye material with spec 4.6's ranges (clamped on use). `palette(u, v)` is the 2D iris palette. `IrisBands::new(seed, pattern, w, h)` caches the iris structure on the polar atlas (crypts, three fibre bands bent round the crypts, furrows, speckles, sectors, the collarette), and `iris_atlas` shades it into albedo and relief without regenerating noise. `sclera_texture` draws branching vessels with a defocused deep layer; `eye_texture` composes the whole eye on a front-hemisphere projection (texture radius 0.5 is 90 degrees off axis, so the cornea size is the limbus radius there).

## The looks pack

`examples/bake.rs` bakes the form3d-looks data pack (skin tiles, pore and line sets, makeup masks, pigment, spectral, curvature and palette tables) from its `looks.json`: `cargo run -p frg-look --release --example bake -- <looks.json> <out folder>`. It is the only code here that writes files.

## Look records

`LookRecord { skin, eyes, chart, makeup }` serialises to JSON and to bytes (`F3LOOK`, format, length, JSON), refusing a newer format; `openpbr_skin` and `openpbr_eye` map it onto OpenPBR surface fields (base colour from the pigment, the broad lobe on `specular_*`, oil on `coat_*`, subsurface colour, radius and per-channel scale from the mean free path, fuzz) for FormShot. Since 0.16.0 `subsurface_color` is the whole skin's albedo (the base colour, as OpenPBR's weight-1 subsurface needs), the radius is taken at that albedo (`Profile::mean_free_path_for`), and the dermis-only part is `dermis_color`.
