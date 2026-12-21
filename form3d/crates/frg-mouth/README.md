# frg-mouth

The mouth of the Form family's parametric heads: procedural teeth with a continuous gingival cuff per arch, the exact occlusion contact between the arches, a per-vertex crown shadow from neighbouring teeth, tooth, gum and tongue tints, a tongue fitted between the lingual crown support lines, the two lip strips (height, pigment variation, roughness, wetness) with a lip contour fitted from a traced outline, and the placement that makes teeth and tongue ride the head and jaw of the MHR and MPFB2 bodies from `frg-body`. Library code only: values in, meshes, colours and bytes out, no I/O, no clock, no threads, so it builds and runs on `wasm32-unknown-unknown`. Its only data, our crown templates, is inside the crate (`data/crowns.json`). Apache-2.0, Copyright 2026 NodeAgentc, Inc.

## The mouth frame

Every mesh is in millimetres in one frame: x to the body's left, y up along the bite normal, z forward, origin at the incisal point between the upper central incisors, the bite plane at y = 0. `Placement` maps it into a body in metres.

## Teeth, cuffs and occlusion

`Dentition::build(&TeethParams)`:

1. **Arches**: the upper arch's occlusal centre line is a superelliptic front and a straight back (`ArchForm`); the lower one is that line moved inward by `overjet` at the incisors and `posterior_offset` at the molars, then forward by `lower_forward`.
2. **Teeth**: each present tooth (FDI numbers 11 to 48; third molars start absent) takes the chord of its contact width along its line from the midline, so neighbours touch at their contact points. Its crown comes from our template for that position, sized by `width` (contact), `height` (exposed crown), `depth` (buccolingual), moved `offset` along the bite normal toward the other arch and turned by `torque`, `tip` and `rotation`. Crowns are closed meshes with a short hidden root stub; `Tooth::level` runs from 0 at the occlusal reference to 1 at the gum line.
3. **Seating**: the lower arch is built `gap` mm open and closed onto the upper by the exact contact; with `settle` (0.6 mm by default) each lower tooth then rises on its own to its first contact within that distance.
4. **Cuffs**: one closed gingival cuff per arch, scalloped round each crown with papillae between teeth (`GumParams`). `Dentition::gum_level` runs from 0 at the margin to 1 at the fold.

`contact(&dentition)` gives the exact contact as the arches stand: the lift along +y that brings the lower arch to touch the upper (0 once seated) and the touching tooth pairs. The height difference of two facing triangles is affine over their overlap in the bite plane, so its minimum is at a corner of that overlap; the lift is the smallest such minimum, exact to floating point. `contact_meshes` does the same for any two sets and an optional transform of the lower one; `close_on_hinge` finds the hinge angle of first contact instead.

## Shadow and tints

`shadow(&dentition, &ShadowParams)` gives, per tooth and vertex, 1 where no neighbouring tooth hides the sky and toward 0 where neighbours close over the surface (rays over the hemisphere, nearer blocks darker; the tooth itself never counts; the cuffs optionally). `tints(&dentition, &TeethLook, &GumLook, Some(&shadow))` gives sRGB vertex colours with alpha for every tooth (alpha is the incisal translucency) and both cuffs; `tongue_tint` the tongue's.

## Tongue

`Tongue::fit(&dentition, &TongueParams)`: each crown's lingual support line (the line facing the tooth's outward direction through its most lingual point near the bite) bounds a convex corridor; the tongue's border runs along it at `clearance`, with a rounded tip behind the incisors, a domed, grooved dorsum and an underside. The tongue is in the mouth frame and rides the jaw like the lower arch.

## Lips

`lip_maps(&LipParams)` makes the two strips as RGBA8: the upper strip from the rim (v = 0) to the opening (v = 1) and the lower from the opening (v = 0) to the rim (v = 1), u from the right mouth corner (0) to the left (1); R height (128 level), G pigment variation (128 base), B roughness, A wetness. Lip lines, mottle, the pale rim, the wet band at the opening and optional dry flakes come from the parameters and a seed; the same parameters give the same bytes everywhere.

`LipContour` is the outline the strips map onto, in a frontal plane in millimetres: `strip_coords` takes a point to (strip, u, v) and `strip_point` back. `LipContour::fit(&LipTrace, start)` fits it to a traced outline (rim points round both lips, opening points optional) and reports the residuals.

## Placement and the jaw

```rust
let model = frg_body::BodyModel::from_bytes(&bytes)?;
let options = frg_body::Options { height_m: Some(1.75), ..Default::default() };
let teeth = frg_mouth::Dentition::build(&frg_mouth::TeethParams::default())?;
let params = frg_mouth::PlacementParams { labial_reach: teeth.labial_reach(), ..Default::default() };
let place = frg_mouth::Placement::fit(&model, &shape, &options, &params)?;
let tongue = frg_mouth::Tongue::fit(&teeth, &Default::default())?;
let body = model.evaluate(&shape, &pose, &options)?;
let upper = place.upper(&body.joints);                               // mouth frame (mm) to world (m)
let lower = place.lower(&body.joints, &frg_mouth::Jaw { open: 12.0, ..Default::default() });
let lips = place.lips_world(&body.joints);                           // the lip frame, for place.lips
```

`Placement::fit` finds the mouth in the head from frg-facesolve's landmarks: the upper incisal edges just below the mouth line, their labial faces just behind the upper lip's inner face where the head has a mouth cavity (MPFB2) or a lip's thickness behind its front where it has none (MHR), the bite plane tilted up toward the back. The upper arch rides the head joint. The lower arch and the tongue ride MHR's `c_jaw` (so turning that joint opens the teeth with the chin); MPFB2's rig has no jaw joint, so there they ride the head and `Jaw` opens them about our hinge in front of the ears. A jaw opened by the face rig (an expression's jaw controls or a `JawEdit`) reaches the teeth through `Placement::jaw_from(&placement.rest_map(..), &face_rig.jaw_motion(..))`, which gives the `Jaw` for `lower` on either base. `Placement::lips` is a first lip contour from the landmarks; a traced fit replaces it. Nothing here skins: every part moves rigidly with a joint (form3d law 9 is not engaged).

## The open mouth on MHR (0.15.0)

MHR's LOD 1 head has no slit between the lips: opening its jaw pulls a band of skin into a cup, so teeth cannot show. `MouthOpening::find(&model, &shape, &options)` finds that band (the triangles between the upper lip's row, which barely moves when the face rig opens the jaw, and the lower lip's, which moves with the chin), and `open(&posed)` or `open_render(&posed, &model.render_mesh(&posed))` gives the body without it plus a mouth bag hung from the edge of the hole, for a dark interior material; the bag follows the lower lip and the head. The body's evaluation is unchanged; only what is drawn differs. Before drawing teeth on MHR, `Placement::seat_inside(&[(&face, jaw), ..], &opening.removed, &teeth)` moves them back (at most 8 mm) until no crown or cuff shows through the skin of the faces given (the rest face and the expressions offered, each with its lower jaw), which keeps the upper cuff from showing under the nose when an expression draws that skin back; it takes about 1.5 s per face on a two-core machine, so run it once per shape.

```rust
let opening = frg_mouth::MouthOpening::find(&model, &shape, &options)?;
let faces = [(&rest_face, frg_mouth::Jaw::default()), (&open_face, open_jaw)];
place.seat_inside(&faces, &opening.removed, &teeth);
let (head_mesh, bag) = opening.open_render(&posed, &model.render_mesh(&posed));
```

## The mouth follows the face controls (0.16.0)

On MHR every face control, `jaw_open` included, is a blend shape: no joint turns, so teeth riding `c_jaw` and the head cannot follow the lips or the jaw by themselves. `Placement::control_motions(&model, &shape, &options, &teeth, &opening.removed)` gives one `ArchMotion` per control that moves the mouth: the lower arch's rigid motion from the face rig's jaw, and a set-back of each arch solved so that every control alone and every built-in pose keeps the crowns and cuffs inside the skin. Seat the rest face first (`seat_inside` with the rest face only), then compute the motions once per shape (about 1.4 s). Apps that draw live blend them with `ArchMotion::apply(upper, point, weight)` by the control weights; an export writes them as morph targets with form3d-export's `add_mouth_morphs`, named like the skin's targets. The blend is linear in position, so at half weight of `jaw_open` the lower teeth are about 1 percent smaller about the hinge, and "inside the skin" is checked at each control's full weight and at the built-in poses' weights, not at every mix; a body where a control or pose cannot be covered gives an error, not a motion. `seat_depth` is the one-skin test on its own.

## A GNM head's own teeth (0.17.0)

When the head is Google's GNM Head (`frg-gnm`), its own upper and lower teeth with their gums and its tongue replace the procedural dentition: `TeethSource::for_head(true)` is `Gnm`, `GnmMouth::new(&gnm)` cuts the three parts out of GNM's mesh, `meshes(&positions)` gives them as frg-mouth meshes at any GNM positions and `tints(&positions, &teeth_look, &gum_look, &tongue_look)` their vertex colours from frg-mouth's looks. GNM's expressions open the jaw and move the tongue, and a GNM head joined to a body carries them on the body's head joint, so nothing is placed here.
