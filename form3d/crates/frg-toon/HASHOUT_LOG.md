# HASHOUT_LOG · frg-toon

Living context log for `crates/frg-toon`. In-code comments stay near zero; the reasons, the sources, the constants and how they were chosen live here, anchored to the file and symbol. Newest entry first within each file.

## Table of contents

- the crate as a whole · why a new crate, its name, version and dependencies; no patent area
- src/head.rs · the eyeballs are a region of the mesh: split them, seat by the docs (S-formcharacter-013); sections in head heights; eye apertures cut and snapped; the eyeballs; the painted mouth; nose and ears; what is not there
- src/outline.rs · a welded topology once, outlines per view and pose; four kinds of edge; smooth silhouettes; lifting and the inverted hull
- src/lib.rs · one clippy lint allowed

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

### `only` on a mesh put together by hand (review)
- refers-to: src/head.rs :: ToonMesh::only
- kind: fix
- logged: v0.16.0 · 2026-12-21

`ToonMesh`'s fields are public, so an app can hand `only` a mesh whose arrays do not agree. It indexed `positions` with any index (a panic) and copied normals only for the vertices that had one, which shifted every later normal onto the wrong vertex. A triangle naming a missing vertex is now left out, and normals or texture coordinates that are not one per vertex are left out whole. Meshes from `generate` give the same result as before.

### the eyeballs are a region of the mesh: split them, seat by the docs (S-formcharacter-013)
- refers-to: src/head.rs :: ToonMesh::only, ToonEye, ToonHead, generate
- kind: fix
- logged: v0.16.0 · 2026-12-21

FormCharacter showed the toon eyes as speckled patches of sclera and iris through skin and read it as the head closing over the openings. Measured on the default head (0.23 m), the geometry is right: inside each aperture the skin is cut (its rim an open boundary), the ball's front is 2.76 mm behind the skin at the aperture's centre, and outside the aperture the skin stays in front of the ball (2.53 mm at the closest rim point, 2.85, 3.70 and 5.63 mm at 1, 3 and 6 mm outside the rim). The speckle is two coincident spheres: the mesh holds its own eyeball caps as the `Eye` region (3008 of 19,280 triangles) exactly at `ToonEye::center` and `radius`, the app coloured the whole mesh as skin and added its own eyeball at that same centre and radius, and the two depth-fought. The crate invited it: `ToonEye` gave a centre and radius to draw at, and nothing said the mesh already had the ball there. Now `ToonMesh::only` returns the triangles of chosen regions as their own compacted mesh (skin and neck: 8276 vertices, 16,272 triangles), and the docs of `ToonMesh::only`, `ToonEye` and `ToonHead` state the seating (open aperture, ball front `inset` behind the skin at the centre, skin in front of the ball outside) and that an app draws the mesh's eyes or its own, never both. No geometry changed, so FormShot's toon command (which already splits by region) is unaffected. Renders: shots5/engine/S-formcharacter-013-before.png (the whole mesh in skin colour plus a ball at each `ToonEye`, as the app drew it: speckled) and -after.png (`only(&[Skin, Neck])` plus the same balls: clean sclera, iris and pupil).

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

## src/outline.rs

### a welded topology once, outlines per view and pose
- refers-to: src/outline.rs :: Topology::new, Topology::extract
- kind: decision
- logged: v0.11.0 · 2026-12-20

Outline extraction works on any mesh, so it cannot trust the index buffer: a render mesh splits vertices at texture seams (frg-body's `render_mesh`, the toon head's seam column), and an unwelded seam would read as an open boundary. `Topology::new` welds positions on a grid of a millionth of the mesh's size, keeps one representative per welded vertex, and collects each welded edge with its faces. It is built once per topology; `extract` then takes the positions of any pose of the same mesh and a view (a perspective eye or an orthographic direction), so a posed or animated character re-extracts in milliseconds (the MPFB2 body, 13,380 vertices: under 2 ms for 143 lines on this machine). All iteration that decides output order runs over vectors, so the result is deterministic.

### four kinds of edge
- refers-to: src/outline.rs :: EdgeKind, OutlineParams, chain
- kind: decision
- logged: v0.11.0 · 2026-12-20

Silhouette: a manifold edge between a face turned to the viewer and one turned away. Crease: the dihedral angle passes `crease_deg` (50 by default); non-manifold edges count as creases. Boundary: an edge with one face (the toon head's eye openings). Border: the two faces carry different region ids (skin against eye, garment against skin). With `visible_side_only` an edge needs at least one face turned to the viewer, so creases and borders on the far side do not show through. Edges of one kind are chained into polylines at shared vertices: open chains start where a vertex does not have exactly two chosen edges, the rest close into loops.

### smooth silhouettes
- refers-to: src/outline.rs :: Topology::smooth_silhouettes
- kind: decision
- logged: v0.11.0 · 2026-12-20

Face-edge silhouettes zigzag along the mesh; for drawn lines the smooth contour is better: Hertzmann and Zorin, "Illustrating Smooth Surfaces" (SIGGRAPH 2000), the zero set of n . (towards the viewer) with interpolated vertex normals, found per triangle as the crossing points on its two sign-changing edges and chained over shared edges (each crossing is keyed by its welded edge, so neighbours meet exactly). The vertex normals are averaged across welded copies first. Seen on the toon head (cel-shaded in scratch) and on the MPFB2 body in form3d-view on a light background: continuous silhouettes round the arms, shoulders and head, inner contours where an arm crosses the torso.

### lifting and the inverted hull
- refers-to: src/outline.rs :: lift, inverted_hull
- kind: decision
- logged: v0.11.0 · 2026-12-20

Lines lie exactly on the surface, so a renderer with a depth test loses them to the surface they outline (form3d-view drew only the eye openings until the lines were moved): `lift` moves every point a given distance towards the viewer (2 mm on the head and 4 mm on the body were enough at those camera distances). `inverted_hull` gives the other classic outline, for a raster pass that culls front faces: the mesh pushed out along its welded, averaged normals by a width in metres with its triangles flipped.

## src/lib.rs

### one clippy lint allowed
- refers-to: src/lib.rs
- kind: decision
- logged: v0.11.0 · 2026-12-20

As in frg-look: `clippy::needless_range_loop` is allowed for the crate, where loops index several parallel arrays; every other lint stays at `-D warnings`.
