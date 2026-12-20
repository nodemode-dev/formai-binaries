# frg-body

The Form family's parametric body: the Momentum Human Rig v1.2.2 and the MPFB2 (MakeHuman) base, evaluated from shape parameters and a pose, skinned through `frg-drive`. Library code only: it reads the bytes of an F3BODY file from the form3d-bodies data pack (`formai-binaries/form3d-bodies`, its own tag and record) and does no I/O, so it builds and runs on `wasm32-unknown-unknown`. The data is not inside the form3d archive. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Pipeline

`BodyModel::evaluate(shape, pose, options)`:

1. **Shape blend**: rest = base + the weighted sparse shape deltas. MHR takes its 45 identity and 72 expression coefficients by name; MPFB takes `gender`, `age`, `muscle` and `weight` in 0..1 (multilinear between the corner targets at the breakpoints the pack carries) and 17 signed controls in -1..1.
2. **Skeleton from shape**: each joint moves by the weighted displacement of the rest vertices its regressor names (MPFB: its joint cube; MHR: its nearest vertices), so the pivots follow the shape. At the default shape the skeleton is the published one.
3. **Pose**: MHR model parameters by name through the sparse parameter transform (translation, XYZ Euler rotation after the joint's prerotation, log2 scale), then a named preset, then extra local rotations by joint name. MHR's bone proportion channels (`scale_*`, `*_flexible`) can also be given in the shape.
4. **Pose correctives** (MHR): the first two columns of each joint's rotation relative to rest, minus identity, through the sparse first layer, ReLU, and the sparse vertex deltas, added to the rest shape before skinning. `Options::correctives = false` skips them while a slider drags.
5. **Skinning**: linear blend skinning by `frg_drive::lbs` on a frg-core document the crate builds (up to eight influences as two skin sets). No skinning code lives here (form3d `CLAUDE.md` law 9, FormRig's law 13).
6. **Normals**: area-weighted face normals accumulated on the welded mesh.
7. **Height pin**: one uniform scale so the rest body's crown minus its floor is exactly `Options::height_m`; the floor goes to y = 0. Without a height, the model's own size in metres.
8. **Grounding**: the posed body's lowest vertex goes to y = 0. In the asymmetric presets (contrapposto, reach) the whole body first rolls about the pelvis until the lowest vertices of the two feet are level, so both soles stay planted.

The seven presets are `a`, `t`, `relaxed`, `contrapposto`, `stride`, `squat` and `reach`. Each is a set of limb directions in the body's frame (abduction, forward flexion, elbow and knee bend), spine, pelvis and head terms. Arm abduction grows with the torso's width over the shoulders' spacing and leg abduction with thigh fullness, both measured on the shaped rest body against the default body of the same model, so wide bodies keep their arms and thighs clear.

## Use

```rust
let model = frg_body::BodyModel::from_bytes(&bytes)?;          // bodies/mhr-lod1.f3body or bodies/mpfb2.f3body
let shape = frg_body::Shape { macros: [("gender".into(), 0.8)].into(), ..Default::default() };
let pose = frg_body::Pose { preset: Some(frg_body::Preset::Relaxed), ..Default::default() };
let body = model.evaluate(&shape, &pose, &frg_body::Options { height_m: Some(1.78), ..Default::default() })?;
let mesh = model.render_mesh(&body);                            // split at texture seams for a renderer
let rig = model.rigged(&shape, &Default::default())?;          // a skinned frg-core document at rest; body.locals pose it
```

`Evaluated` holds the welded positions, normals and triangle indices in metres (Y up, Z forward, X to the body's left), the joints' world matrices, the local matrices that pose `rigged`'s document to the same place, the scale, the pinned height and the planting roll.

## For the solvers (0.4.0)

`frg-measure` and `frg-facesolve` read the model through a few additions, none of which changes an evaluation: `rest_standing(shape)` (the standing rest body the height pin and the tapes measure), `crown()`, `influences_of(vertex)`, `descends_from(joint, ancestor)`, `add_component(component, out, weight)` (one shape column, the blend `rest` uses) and `coefficient_gradient(shape, axis)` (the derivative of every coefficient by an MPFB macro, for exact Jacobians). `evaluate_with(shape, pose, options, offsets)` adds rest-space offsets per mesh vertex before the correctives and skinning, so a sculpted face layer poses with the body; `evaluate` is `evaluate_with` with none.
