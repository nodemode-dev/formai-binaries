# frg-layers

Edit layers on a `frg-body` body, and crease clearance for a pose. Library code only: no I/O, no threads, no clock; it builds for `wasm32-unknown-unknown`. Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## Layers

All in bind space: each layer is a set of parameters evaluated on the shaped rest body into offsets per mesh vertex, which `BodyModel::evaluate_with` poses with the body, so the edits survive posing and re-shaping. Millimetres are millimetres on the finished body at the height the options pin. They apply in this fixed order (`ORDER`), each on the body the ones before it left:

| Layer | What it edits |
| --- | --- |
| `Proportions` | percent scales per segment (length, width, depth; distal segments carried with them), then landmark shifts in millimetres at a segment's start or end |
| `Contour` | millimetre offsets out from a segment's axis, sampled every 2 cm and joined by a cubic, all round or facing front, back, outer or inner |
| `ArmSection` | width and depth in percent per upper arm and forearm |
| `ShinRelief` | the tibial crest and the calf (height, inner or outer head) per side |
| `BackSurface` | spine groove, shoulder blades, lumbar hollow, erector ridges |
| `FootProfile` | arch, instep, heel and ball width per side |
| `Breasts`, `Glutes` | a patch per side in material coordinates: projection, lift, spread, radius, upper pole, centre, fold |

Segments (`Segment`, 19 of them) come from the body's joint roles; a vertex belongs to a segment by its skin weights on that segment's joints. `Layers::keep_height` scales the edited rest body back to its unedited height.

Length and width scales also report where the joints should move (`Applied::joints`). `Layers::evaluate` passes them with the offsets to `frg-body`'s `evaluate_layered` (0.5.0), so a lengthened segment bends at its moved pivot and a height in the options pins the layered body; `Applied::offsets` alone still work with `evaluate_with`, on the unmoved skeleton.

## Crease clearance

`Crease` finds a contact plane between the two sides of the inner thighs and of each armpit in the pose and moves skin that has crossed it, beyond where that skin sat at rest, back to a margin on its own side along the plane's normal. The rest body is left exactly as it is. Since 0.15.0 the plane sits half way between the two skins where they overlap most (stations along the bones), nothing moves unless the pose adds overlap beyond the rest body's, each move is capped at half that overlap plus the margin (at most 30 mm), only skin near the other side moves, and each `Contact` reports the overlap in the pose and at rest (`depth_mm`, `rest_depth_mm`, negative for a gap). The patent record for the method is in this crate's `HASHOUT_LOG.md`.

## Records

Every layer, the stack and the crease settings serialise to versioned bytes (`Record::to_bytes`, `Record::from_bytes`): the `F3LAYR` magic, the format, a tag, the length, then JSON.

## Use

```rust
let mut layers = frg_layers::Layers::default();
layers.breasts = frg_layers::Breasts::symmetric(frg_layers::Patch { projection_mm: 25.0, ..Default::default() });
let opts = frg_body::Options { height_m: Some(1.70), ..Default::default() };
let pose = frg_body::Pose { preset: Some(frg_body::Preset::Relaxed), ..Default::default() };
let out = layers.evaluate(&model, &shape, &pose, &opts, Some(&frg_layers::Crease::default()))?;
let mesh = model.render_mesh(&out.body);
let bytes = frg_layers::Record::to_bytes(&layers);
```
