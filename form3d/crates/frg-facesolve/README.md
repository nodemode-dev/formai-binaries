# frg-facesolve

Face solving on a `frg-body` head: markers on each base's head, marker sculpting as a regularised solve over a face shape basis with pinned markers held exactly and depth-only dragging, the radial-kernel precision layer, and fairing. Library code only, no I/O, builds and runs on `wasm32-unknown-unknown`. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Head, markers and basis

`Face::new(model)` works on the base's default body:

- **Head**: each mesh vertex's weight on the head joint and every joint under it (0 to 1, the mask the layers fade by); the head vertices are those with any weight, and the skin markers sit on is the connected part of the vertices with at least half their weight there that holds the top of the head (so eyeballs, teeth and tongue stay out).
- **Markers** (23): a front profile of the midline section of the head gives the head top, forehead, nose bridge, nose tip, nose base, upper lip, mouth line, lower lip and chin (turning points of the profile in windows sized by the head's height); probes at fixed fractions of the head's width give the eyes, brows, cheeks, nostrils, mouth corners, jaw angles and ears, found on the left and mirrored to the right.
- **Basis**: on MHR, its 45 identity components (Apache-2.0) faded by the head mask; on MPFB2, its 264 CC0 face targets (the `face` components of form3d-bodies 0.2.0) faded the same way. Each column is sparse over the head vertices.

## Marker sculpting

`MarkerSolve::new(basis, markers, dragged, pinned, lambda)` factors once per choice of dragged and pinned markers; `solve(basis, start, moves)` then runs for every drag step. It finds the coefficient change x minimising the dragged markers' misfit plus lambda times the size of the whole head displacement (x^T G x with G the basis Gram matrix, plus a small ridge), with every pinned marker held exactly (A_p x = 0, by the Schur complement of the constraint), then a stabilising pass that also targets the untouched markers with the negative of their predicted motion, so neighbours stay put; coefficients keep to the basis limit (3 for MHR's components, 1 for MPFB2's targets) unless they were already beyond it. Falloff comes from the basis itself. `drag_delta` turns a pointer drag into a move in the head's frame at the marker's depth, and with `depth_only` (a modifier key) into a pure depth move whose sign follows the larger of the horizontal and vertical drag.

## Precision layer

`Precision` holds up to 256 handles, each a head vertex with a kernel radius (default 22 mm, 4 to 90 mm) and an offset (at most 20 mm per axis). They are solved together as one interpolation with Wendland's C2 kernel, (1 - d)^4 (4 d + 1): the kernel matrix K_ij = phi_j(|x_i - x_j| / r_j) is factored by LU with row pivoting once per layout, and each drag step solves three right-hand sides. Every vertex moves by the sum of the kernels' weights, its length capped at 25 mm, scaled by the layer's strength and the head mask. Each handle lands exactly on its offset.

## Fairing

`fair(rest, triangles, field, mask, iterations, strength)` smooths a displacement layer over the welded edges, each edge weighted by its hinge (the angle between its two faces on the rest mesh), so creases at the lids, lips and nostrils smooth along themselves and not across; it never touches posed positions.

## Use

```rust
let face = frg_facesolve::Face::new(&model)?;
let tip = face.marker("nose_tip").unwrap();
let pins: Vec<usize> = ["forehead", "chin", "ear_l", "ear_r"].iter().filter_map(|n| face.marker(n)).collect();
let solve = frg_facesolve::MarkerSolve::new(&face.basis, &face.landmarks, &[tip], &pins, frg_facesolve::LAMBDA)?;
let coefficients = solve.solve(&face.basis, &vec![0.0; face.basis.columns.len()], &[move_in_model_units]);
let offsets = face.offsets(&coefficients, None);
let body = model.evaluate_with(&shape, &pose, &options, &offsets)?;
```
