# HASHOUT_LOG · frg-toon

Living context log for `crates/frg-toon`. In-code comments stay near zero; the reasons, the sources, the constants and how they were chosen live here, anchored to the file and symbol. Newest entry first within each file.

## Table of contents

- the crate as a whole · why a new crate, its name, version and dependencies; no patent area
- src/head.rs · sections in head heights; eye apertures cut and snapped; the eyeballs; the painted mouth; nose and ears; what is not there

## the crate as a whole

### why a new crate, its name, version and dependencies
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-toon
- kind: decision
- logged: v0.11.0 · 2026-12-20

PLAN_full_scope.md section 3 puts the stylised head and outlines in a new crate `frg-toon` (form3d 0.11.0), with the toon pass itself in form3d-view later (0.14.0). It starts at the pack version it first ships in (0.11.0). Dependencies: glam and serde from the workspace table, nothing else, and no dependency on frg-look: the head's eyeballs use frg-look's eye texture convention by documentation, not by type, so FormShot or a viewport can take either crate alone. Spec 4.5 calls the reference's anime face "mostly Three-bound"; only its behaviour is taken (sections in head heights, eye apertures, a painted mouth, outline extraction), and every shape, constant and method here is ours.

### no patent area
- refers-to: src/**
- kind: rationale
- logged: v0.11.0 · 2026-12-20

Procedural modelling and line extraction are not among the patent areas COMMON.md names (skinning, deformers, correctives, relaxation, hair dynamics, soft tissue). No deformer code; law 9 is not engaged.

## src/head.rs

### sections in head heights
- refers-to: src/head.rs :: SECTIONS, Surface, Surface::section, Surface::point, pchip, HeadParams
- kind: decision
- logged: v0.11.0 · 2026-12-20

The head is one lofted surface: at each height h in head heights (0 the chin, 1 the crown) a horizontal section is a superellipse with its own half-width, front depth, back depth, centre offset front to back and exponent, and the surface is (angle round, h). Fourteen authored sections of ours carry the table, interpolated between rows by monotone cubic Hermite (Fritsch and Carlson 1980) so no section overshoots. The top rows follow a spherical cap so the cranium is round. Parameters shape it on top of the table: width, depth, jaw (narrows below 0.38), chin forward, cheek fullness, forehead fullness, crown. Rendered and looked at in scratch from the front and three quarters with cel shading; two rounds of changes came from those renders: the first table drew an angular outline and a conical crown, so the sections were re-authored with the cap; the second receded the forehead from 0.6 head heights and the three-quarter view leaned back, so the front now stays upright to about 0.8. Default height 0.23 m, neck 0.35 head heights below the chin. Mesh: 72 rings by 112 segments with a duplicated seam column at the back (texture u runs round, v down from the crown), a bottom cap and a top pole; seam normals are summed across the duplicated column. Every skin triangle faces outward except a few degenerate ones at the pole (checked: 15,886 of 15,888 non-degenerate on the default head).

### eye apertures cut and snapped
- refers-to: src/head.rs :: Almond, generate, Surface::front
- kind: decision
- logged: v0.11.0 · 2026-12-20

Each eye opening is an almond in the front view (x, y): an upper arch (1 - t^2)^0.8 and a lower arch (1 - t^2)^0.9 over the half-width, tilted (mirrored for the two sides). Front-facing triangles whose centroid lies inside are removed, and every vertex left on the hole's rim is moved onto the almond's outline: the nearest outline point in the front view, mapped back onto the surface by solving for the angle at that height (bisection, 40 steps; x is monotonic over the front 140 degrees). So the opening is a clean almond at any mesh density, its rim is an open boundary the outline extractor finds, and its 3D outline is returned for an app that wants the lid line itself.

### the eyeballs
- refers-to: src/head.rs :: add_eyeball, ToonEye
- kind: decision
- logged: v0.11.0 · 2026-12-20

Behind each opening a spherical cap (to 100 degrees from its axis, radius 0.1 head heights, set back 0.012 head heights behind the skin) is added as the `Eye` region, its texture coordinates in frg-look's eye texture projection (radius 0.5 is 90 degrees off axis), so an eye texture from frg-look maps on directly; checked by rendering frg-look's texture on it.

### the painted mouth
- refers-to: src/head.rs :: MouthParams, paint_mouth, mouth_curve, ToonHead::mouth_line
- kind: decision
- logged: v0.11.0 · 2026-12-20

The mouth is painted, not modelled: a curve in the front view (a parabola whose corners rise with the smile), drawn into an RGBA8 texture in the skin's own texture coordinates with an antialiased line that tapers at the corners, and when open a filled inner shape under it with its own lower line. The same curve is also returned as a 3D polyline lifted off the skin by 0.002 head heights, for apps that draw it as a stroke. Colours are parameters (sRGB with alpha). Only rows near the mouth are painted, so the texture costs little.

### nose and ears
- refers-to: src/head.rs :: Surface::point
- kind: decision
- logged: v0.11.0 · 2026-12-20

A toon nose is a small bulb near its base and a faint ridge above it, as displacement of the front surface; ears are flat side bumps. Both are inside the surface function, so the aperture snap and the mouth projection see them. Our constants.

### what is not there
- refers-to: src/head.rs
- kind: todo
- logged: v0.11.0 · 2026-12-20

Hair, brows and lashes for the toon head (frg-groom's), rigging the head to frg-face's expression controls, and lids that close over the opening. The toon shading pass (cel bands, outline width in screen space) is form3d-view's in 0.14.0; this crate gives the geometry, the paint and the lines.
