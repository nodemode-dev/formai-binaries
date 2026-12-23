# frg-body

The Form family's parametric body: the Momentum Human Rig v1.2.2 and the MPFB2 (MakeHuman) base, evaluated from shape parameters and a pose, skinned through `frg-drive`. Library code only: it reads the bytes of an F3BODY file from the form3d-bodies data pack (`formai-binaries/form3d-bodies`, its own tag and record) and does no I/O, so it builds and runs on `wasm32-unknown-unknown`. The data is not inside the form3d archive. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Pipeline

`BodyModel::evaluate(shape, pose, options)`:

1. **Shape blend**: rest = base + the weighted sparse shape deltas. MHR takes its 45 identity and 72 expression coefficients by name; MPFB takes `gender`, `age`, `muscle` and `weight` in 0..1 (multilinear between the corner targets at the breakpoints the pack carries) and 17 signed controls in -1..1.
2. **Skeleton from shape**: each joint moves by the weighted displacement of the rest vertices its regressor names (MPFB: its joint cube; MHR: its nearest vertices), so the pivots follow the shape. At the default shape the skeleton is the published one.
3. **Pose**: MHR model parameters by name through the sparse parameter transform (translation, XYZ Euler rotation after the joint's prerotation, log2 scale), then a named preset, then extra local rotations by joint name. MHR's bone proportion channels (`scale_*`, `*_flexible`) can also be given in the shape.
4. **Pose correctives** (MHR), off by default since 0.17.0: the first two columns of each joint's rotation relative to rest, minus identity, through the sparse first layer, ReLU, and the sparse vertex deltas, added to the rest shape before skinning. They run only when `Options::correctives` is true (`Options::with_correctives(true)`; `BodyModel::has_correctives()` says whether a model has them). An app turns them on only as a setting a person chooses, and shows `CORRECTIVES_WARNING` once per session when they do: the SMPL patents US 10,395,411 B2 and US 11,017,577 B2 may cover linear or learned pose-corrective shapes driven by joint rotations (see HASHOUT_LOG.md).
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

## Sliders, adults only, blend and layers (0.5.0)

**Sliders.** `SliderTable::from_bytes` reads the form3d-bodies pack's `sliders.json` (form3d-bodies 0.3.0): the 30 semantic sliders (ids, names, groups, ranges, defaults, hints, which may be edited per side) and the mapping rows. Each row is a piecewise-linear function of one slider (knots, held flat past the ends) added into one target on one base or both: an MPFB macro (added to the model's default and kept to its range), an MPFB control, a shape component, a model parameter (MHR's proportion and pose channels, MPFB2's joint rotations), the pinned height, or the arm or leg abduction hint. A grouped row carries many targets with shared knots and is expanded on reading. `SliderTable::apply(model, values)` gives a `SliderBody`: the `Shape`, `height_m` (pass `options()` to `evaluate`), the `Abduction` hint in degrees that a stance adds so the arms and thighs clear the body (from `frame`, `fullness`, `muscle` and `thighs`), the age in years and the sliders a limit moved. Values are stored units (most sliders -1..1, `height` in centimetres, `age` in years); `SliderDef::to_display` and `from_display` convert to what the user sees. `<id>.left` and `<id>.right` set one side of a slider with sides. The one limit, on `shoulders`, raises a narrowing value (never past 0) until `BodyModel::clearance` (torso half-width over shoulder spacing, 1 on the default body) is within the table's bound, so a narrow clavicle never pulls the sockets into a broad rib cage. `SliderTable::direction(model, id, at)` gives one slider's change per shape value (frg-measure's fat adjustment uses `fullness`).

**Adults only.** No input makes a body younger than 18 years: `macro_value` never returns an MPFB age below `adult_age_macro()` (18 years on MPFB's scale, `age_macro` and `age_years` convert), `macro_range("age")` starts there, `check` refuses a direct weight on a child corner and `coefficients` ignores one, and the slider table refuses an age slider that starts below 18. form3d-bodies 0.3.0 no longer carries MPFB2's baby corners.

**Parameters on MPFB2.** When a body file carries a parameter transform, its parameters are used whatever the base: form3d-bodies 0.3.0 gives MPFB2 a rotation channel per joint and axis (`<joint>_rx`, `_ry`, `_rz`, radians), which shape and pose parameters drive as MHR's do.

**Blend.** `blend(&[(shape, RegionWeights)])` mixes donor bodies of one model by region (head, torso, arms, legs; soft masks from `region_masks`, normalised per region over the donors) and projects the mix back onto the model's own values: values that act within one region are mixed with that region's weights, the values that act across the body (MHR identity, MPFB2 macros) start from the weighted mean and are fitted to the stature-normalised mix by damped Gauss-Newton with step halving. `Blended` reports the fit in millimetres. Since 0.15.0 it also carries `offsets` (per mesh vertex) and `joints` (per joint), rest-space offsets in the model's units that close what the shape values cannot: pass them to `evaluate_layered` and a region blend moves only its region and reaches the donor there (on MHR, whose identity components act across the whole body, the shape alone moved every region). Both are empty when the shape meets the mix to within 0.05 mm. The three-label radial pad is the app's; it gives the weights.

**Layers.** `evaluate_layered(shape, pose, options, offsets, joints)` takes rest-space offsets per mesh vertex and per joint (frg-layers' `Applied::joints`) and adds both before the skeleton is built, so the skinning bends about the moved joints and the height pin measures the layered body. `evaluate_with` and `evaluate` are unchanged. `seam_map()` gives, per vertex of `render_mesh` and `rigged`, the body vertex and texture coordinate it comes from, so morphs and layers map by index.
