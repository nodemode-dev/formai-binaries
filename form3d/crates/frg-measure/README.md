# frg-measure

Tape measures on a `frg-body` body and the solve that fits the body's shape to pinned measurements. Library code only, no I/O, builds and runs on `wasm32-unknown-unknown`. The tape definitions are the crate's own data (`data/tapes.json`, read with `include_str!`). Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Tapes

A tape is defined once, by anatomy (joint roles and fractions between them, directions in the body frame), and resolved onto each base at a shape into fixed surface samples, so the same definitions serve MHR and MPFB2 and a tape's length is a smooth function of the shape.

| Kind | What it measures | Samples |
| --- | --- | --- |
| `stature` | floor to the highest crown vertex (the height pin) | the crown and floor vertices |
| `girth` | a closed section by a plane: horizontal at a height between two joints, or across a bone at a fraction of it; measured round its convex hull, as a tape bridges hollows | edge crossings of the section, walked triangle to triangle across shared edges |
| `path` | straight lengths through surface points in order | anchor vertices |
| `drop` | a surface point's height above the floor | an anchor vertex and the floor vertex |

Anchors are surface vertices picked near a joint: the vertex within a radius (a fraction of the stature) that lies furthest in a body-frame direction, optionally on the midline. A girth whose definition gives a range of plane positions takes the largest or smallest section over that range on the resolving body (the chest and hip at their fullest, the waist, neck and wrist at their narrowest); the section is the closed loop round the bone or the body axis, and a definition may keep only one limb's triangles (`only`) or leave the arms out (`skip`), so a section never merges with a neighbouring part.

The default set: height, shoulder width (acromion to acromion), inseam, shoulder height (since 0.5.0), neck, chest, waist, hip, arm length (acromion, elbow, wrist), upper arm, thigh, calf, wrist and head. `resolve_from` takes an app's own definitions in the same format.

## Solve

`Measurer::solve(prior, pins, options)` fits the shape to target tapes in centimetres. A `height` pin is the exact height pin of `frg-body` (the body is scaled to it by construction); every other pin is a soft target. Each step is a Gauss-Newton update by the matrix inversion lemma,

    c = prior + D^-1 J^T (J D^-1 J^T + N)^-1 (r + J (c - prior)),

with D the per-variable prior weights, N the pins' noise and J the exact Jacobian of the tape lengths (the sample points are linear in the shape coefficients, the length of a polyline differentiates segment by segment, and the height pin's scale differentiates through the crown and floor vertices). The solve is staged: the frame (height, shoulders, inseam), then the torso girths, then the limbs, then the extremities, each stage holding its own pins and those before it and moving the variables of its regions and those before it, two steps each, then polish steps with everything. A step that does not lower the objective is retried with growing damping towards the current shape. Variables keep to their ranges. With no soft pins the shape stays at the prior.

Variables: MHR's 45 identity components (each assigned to the frame or to the region it mostly moves); MPFB2's macros (gender, age, muscle and weight, and with form3d-bodies 0.3.0 also height, proportions, cup size and firmness; age never below 18 years), its regional controls and the head scale pairs of its face targets.

## Fat adjustment (0.5.0)

`Measurer::fat_axis(&slider_table)` turns the `fullness` slider of form3d-bodies' `sliders.json` into a linear fat score over the solve variables (one unit is the slider's change from 0 to 100). `adjust_fat(shape, axis, delta, options)` changes that score by `delta` while the height (exactly, by the pin) and the held tapes (shoulder height and neck by default) stay put: a minimum-norm update in the prior metric, restricted to the mirrored modes of the shape space (combinations of the variables whose surface change is its own mirror image, from the generalised eigenproblem of the mirror operator against the column Gram matrix), meeting the score and the held tapes to first order, then corrections against the re-measured tapes. Since 0.17.1 a girth that is not held only follows the fat: it does not grow while fat is taken away or shrink while it is added (0.3 mm at most as measured), unless the asked score lies past the end of the body's fullness range, where neither the score nor the tapes can be met. `FatAdjusted` gives the new shape, the score before, asked and reached, and each held tape before and after.

## Use

```rust
let model = frg_body::BodyModel::from_bytes(&bytes)?;
let measurer = frg_measure::Measurer::new(&model, &frg_body::Shape::default())?;
let pins = [("height".to_string(), 172.0), ("waist".into(), 74.0), ("hip".into(), 98.0)].into();
let fit = measurer.solve(&Default::default(), &pins, &Default::default())?;
let body = model.evaluate(&fit.shape, &Default::default(), &frg_body::Options { height_m: fit.height_m, ..Default::default() })?;
for (tape, target, reached, residual) in &fit.pins { /* centimetres */ }
let overlay = measurer.polylines(&fit.shape, fit.height_m)?;   // each tape's points in metres, for drawing
```
