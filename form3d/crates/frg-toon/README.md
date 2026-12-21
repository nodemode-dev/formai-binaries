# frg-toon

Stylised (toon) characters: the illustrated head generator and outline extraction for any mesh. Library code only, no I/O, deterministic, builds and runs on `wasm32-unknown-unknown`. Dependencies: glam and serde. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## The stylised head

`generate(&HeadParams)` builds a head in metres (Y up, +Z front) from horizontal sections laid out in head heights (0 at the chin, 1 at the crown), each a superellipse with its own width, front and back depth and centre, interpolated without overshoot; width, depth, jaw, chin, cheek, forehead, crown, ears and neck shape it. The result:

- `mesh`: positions, normals, texture coordinates (u round, v down from the crown) and a region per triangle (skin, eye, neck);
- `eyes`: two almond openings cut into the skin with their rims snapped onto the almond, each with its 3D outline and an eyeball cap behind it whose texture coordinates follow frg-look's eye texture (front hemisphere, radius 0.5 at 90 degrees);
- `mouth_paint`: the painted mouth (a curve that smiles or frowns, tapering, optionally open with an inner colour) as an RGBA8 texture in the skin's texture coordinates, and `mouth_line`, the same curve as a 3D polyline.

All lengths in `HeadParams` are in head heights except `height_m`.

The eyeball caps are part of `mesh` (region `Eye`), exactly at each `ToonEye::center` and `radius`: draw the whole mesh coloured by region, or `mesh.only(&[Region::Skin, Region::Neck])` with eyeballs of your own at the `ToonEye`s, never both (two balls on one sphere depth-fight). The ball's front sits `eyes.inset` head heights behind the skin at the opening's centre, and outside the opening the skin stays in front of it.

## Outlines

`Topology::new(positions, indices, regions)` welds the mesh (texture seams become one vertex) and collects its edges once. For any pose of the same mesh and a `View` (perspective eye or orthographic direction):

- `extract` returns polylines of silhouette edges (front face against back face), creases (dihedral angle above a threshold), open boundaries and borders between regions, each kind chained separately, optionally only on the visible side;
- `smooth_silhouettes` returns the smooth contour (the zero set of the vertex normals' n . v, Hertzmann and Zorin 2000), continuous across triangles.

`lift` moves lines towards the viewer so a depth-tested renderer draws them; `inverted_hull` gives the pushed-out, flipped shell for a front-face-culled outline pass.
