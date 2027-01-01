# HASHOUT_LOG · frg-groom

Living context log for `crates/frg-groom/`. Code comments stay near zero; the reasons, the choices, the sources and the todos live here, anchored to the file and symbol. Newest entry first within each file.

## Org-navi-map

```text
frg-groom/
├── Cargo.toml        form3d's own crate, version 0.16.0 (the pack version it last changed in)
└── src/
    ├── lib.rs        SAMPLES = 24, MAX_GUIDES = 480, the public surface
    ├── rng.rs        SplitMix64 and a seed mixer
    ├── curve.rs      arc length, resampling, centripetal Catmull-Rom, rotation-minimising frames, softening
    ├── scalp.rs      bindings, density-weighted blue-noise roots, nearest point, chart, Horn's rigid fit
    ├── distance.rs   signed distance fields measured where they are asked, capsules
    ├── pigment.rs    melanin, redness and dye to absorption and a preview colour
    ├── groom.rs      guides, followers settings, lock groups, sweeps, selections, the screen view
    ├── head.rs       the grooming head of a frg-body body: anchors, hairline, scalp, fields, capsules
    ├── recipe.rs     hairstyle recipes: the procedural cut, then edit records
    ├── edit.rs       every edit as a replayable record, the brush and stroke generators, refit
    ├── fibre.rs      followers: the rendered fibres; fibres_on
    ├── follow.rs     followers over the scalp: interpolation, clumps, sub-clumps, plies, rope
    ├── coil.rs       curl that keeps length, plaits
    ├── strands.rs    brows and lashes as strands; carrying them to a new head shape
    └── rider.rs      fibres carried by moving guides
```

## Table of contents

- form3d 0.19.0, hair made from a mesh · a field measures what is asked of it; followers without a sort or a map; the same fields, sooner; a head from any mesh; growth, keep, across_face; removing and lengthening
- form3d 0.16.0, hair rebuilt · fields signed by winding, the head and the body apart; a gathered strand's band is a station; pushing out until clear; hair beside the face, slicked hair down the back; brows and lashes that read at a distance; why; follow.rs; coil.rs; rope, plies and plaits; recipe.rs whorl, braids and the face; strands.rs, brows and lashes; rider.rs; the parity items P-018 to P-024; compatibility; what was checked
- the crate as a whole · why a new crate, its name and version; what it depends on; units and frames; determinism
- src/head.rs · anchors from frg-facesolve's markers; the hairline; the skin it grows on; the two fields from the closed body; the capsules
- src/scalp.rs · bindings; root sampling; Horn's fit
- src/field.rs (now src/distance.rs) · the closest-point transform, until 0.19.0; values outside the grid
- src/recipe.rs · the six-region length map; combing; holding hair off the head and body; fringe and hem; updos; texture
- src/edit.rs · records rather than commands; units of the records; each edit's meaning; refit
- src/fibre.rs · followers in the guide's frame; curl (the GroomLab-style lock curl and its licence check); taper and colour
- src/pigment.rs · the absorption coefficients and where they come from
- src/brow.rs · the brow chart; hairs and their binding; ribbons
- src/lash.rs · lid lines from the opening or a fitted curve; cards; coverage maps
- src/mesh.rs · our mesh-to-groom method; its settings; what it was checked on
- src/file.rs · our own `.fgroom` format, not the reference app's; the layout; what was checked
- what is not there yet

## form3d 0.19.0, hair made from a mesh

### a field measures what is asked of it
- refers-to: src/distance.rs (was src/field.rs) :: Field::split, value, no_nearer_than, distance_within, distance_far; ../frg-body/src/tree.rs :: Tree; src/head.rs :: Head::from_body_on; src/headmesh.rs; src/recipe.rs :: push_out; src/edit.rs :: refit
- why: the four fields of a head are 3.6 million grid points and hair asks for a few in a hundred of them, yet filling them was half of every slider release. A grid point is now measured when it is first read and kept, in blocks of 8 by 8 by 8 that copies share; the closest triangle comes from frg-body's tree of boxes, started from the triangle a neighbouring point was closest to. `split` gives the field of a part and of the whole from one tree, which is what a head needs twice. `values` is gone, because there is no array to hand out; `value(i, j, k)` reads one point.
- why: `distance_within` answers "surely farther than this" from one point in each four cells, which is most of what pushing out and refitting ask.
- why: `distance_far` reads every second grid point, for a caller that asks far from the skin and can take a tenth of a millimetre. Guides were grown with it once and it was taken out again: one strand in some thousands then chose the other side of a shoulder.
- what may differ: the sweeps carried a neighbour's closest triangle and were at most a hundredth of a millimetre off in places; the tree is exact. Hair points moved by 0.01 to 0.03 mm in the mean, a handful of strands that stood on a knife edge between two ways round by up to 5 mm.
- where: `Head::from_body_on` now hands over two jobs and not four.

### followers without a sort or a map
- refers-to: src/follow.rs :: Grid, interpolate, grow; src/coil.rs :: curl_path; src/rider.rs; src/shade.rs :: UNFELT; src/brow.rs :: Frontal
- why: the neighbours of a root were gathered from a tree of cells and sorted whole to keep a few. The cells lie in one array and the few nearest are kept as they are met, in the same order as the sort gave. Clumps without a follower are not curled, a curl's step starts from the frame the last one ended on, turns that have run out are not computed, and the shade of a far strand that could not change an eight-bit colour is not summed. The ray at a brow or lash asks a 32 by 32 picture of the face which triangles lie behind it.

### the same fields, sooner
- refers-to: src/field.rs :: Field::in_box_closed; src/head.rs :: Head::from_body_on, Jobs
- why: a head's four fields were half of what an app waits for after a body slider is let go. A triangle whose bounding ball lies farther off than the best distance so far is not measured; the sweep back does not ask the neighbours that the sweep forward already settled; a triangle just measured for a cell is not measured again. None of these can change the answer. `from_body_on` hands the four fields to the app, which may run them side by side: this crate starts no threads of its own, and `from_body` runs them one after another as before.
- checked: on two whole bodies, at the head's and the body's cell sizes, old and new fields were the same to the bit, in 53 to 73 percent of the time.

### a head from any mesh, bare patches, hair kept to its lock, hair before the face, whole strands out, longer hair
- refers-to: src/headmesh.rs :: HeadMesh, Head::from_mesh, Anchors::from_shape, Anchors::scale; src/groom.rs :: Groom::growth, across_face, gone, plucked, Followers::keep; src/follow.rs :: interpolate, KEPT_IN, KEPT_BY; src/fibre.rs :: fibres_on; src/edit.rs :: Edit::Remove, Edit::Lengthen, grow_on; src/shade.rs :: scalp_shade
- kind: feature
- logged: v0.19.0 · 2027-01-01

All of it is additive. Every new field has a default that changes nothing and is left out of the file when it holds that default, so old files open and are written as they were. An older reader that meets the new edit records refuses the file by name, which is right: it could not show that hair.

`Head::from_mesh` is for a character that is not a frg-body body. It wants the skin weights of the head and neck joints when there are any, and the eye centres; the rest of the anchors are read from the profile on the middle plane (the nose the farthest point under the eyes, the chin the farthest point down and forward, the lips between, the nose base the deepest hollow over them). The hairline table is in adult millimetres, so it is asked at the head's size divided out. Welding by place before looking for what joins the top: an imported mesh repeats points along its texture seams and the scalp would fall into islands.

`Followers::keep` does two things, and both are needed. Fibres of two locks that run alike were blended, which filled the groove between them. And a fibre stood as far outside its guides as its root did, half a guide spacing, so every lock came out about 5 mm too wide; with `keep` most of that offset is let go between a fifth and two thirds of the length, and a lock is as wide as its guides are. Neither starts at the root: done from the root, both opened bare lines on the scalp between neighbouring locks.

`Edit::Remove` marks guides rather than deleting them: later records name guides by number. `strands` takes single fibre ids, as `Scissors` does. `Edit::Lengthen` is its own record and not `RootLength`, which lengthens at the root and moves the whole lock down; this one grows on from the tip with the bend of its last third, fading so a long extension does not curl into a ring.

## form3d 0.16.0, hair rebuilt

### the hairline round the ear, a straight part, hair over the shoulder, no strays, a shaded scalp
- refers-to: src/head.rs :: hairline_density, EAR_MID, EAR_HALF, BODY_BOX; src/recipe.rs :: side_of, part_pairs, over_shoulder, drape, comb, strand, off_face; src/follow.rs :: interpolate, TURN_OVER, Clump::loose; src/shade.rs :: scalp_shade; src/pigment.rs :: Pigment::colour, SHORT_DEPTH, SHEEN_GREY
- kind: fix
- logged: v0.16.0 · 2026-12-21

The owner refused the hair, and head and shoulder renders at 1024 pixels showed why. Each cause and its fix:

- A bald band round the ear on every short cut. The hairline table's side knots were azimuths round the chart centre, which sits 5 cm in front of the ears, so its "over the ear" knots lay on the temple. They are now placed by distance from the ear marker (sideburn 22 to 50 mm in front, closing behind the ear to the nape), and the ear itself is cleared by an ellipse measured on both heads (66 by 32 mm, 14 mm under and 9 mm in front of the marker) instead of a 3.5 cm ball. Scalp area on MPFB2: 661 cm2.
- Horns beside the part and a notch at the crown. Hair rose to its full volume within 2 cm of the root, and a curl that starts halfway down still lifted the roots by its radius; the part stopped dead at the crown. The volume now comes in over 4.5 cm, the curl's radius only where the curl starts, and the part fades into the whorl over 5 cm.
- One lock down the forehead. With a side part, roots between the part and the middle of the head were combed one way by the part and the other by the push off the face. A strand now has one side, taken from the part.
- A zigzag part. Followers take the way of the nearest guide, so the part ran along the borders between random roots; guide roots now come in pairs mirrored 3 mm to each side of it every 8 mm.
- Hair splaying over the shoulders. Nothing chose a way, so it ran down the shoulder's slope. Hair coming down in front of the ears is drawn over the front of the shoulder, the rest behind (`over_shoulder`), and long strands are smoothed where they stepped over the ear or shoulder (`drape`: five rounds of 14 smoothing passes, each pushed back out).
- Single hairs across the neck and far out sideways. A follower turned its guide's whole path by the difference of the two root normals; beside the ear those differ by tens of degrees, which swung the end of a 45 cm hair 15 cm. The turn now acts over the first 4 cm. Followers with no clump that falls their way were pulled halfway into one that fell the other way; they now stay out of clumps. Fibres crossing the front of the neck, long straight on MPFB2 at a third of the density: 136 before, 0 after.
- Bright scalp between short hairs. A renderer that draws only strands misses the roots under the skin and the light the hair keeps off it. `scalp_shade` gives a colour to multiply the skin by at any skin mesh's vertices, by hairline density, nearby hair length and hair colour.
- Olive browns. The short reading depth of 0.35 left browns with almost as much green as red; it is 1.2 with a grey floor of 0.08 and a scale of 1.15.
- Tufts sticking out over the ears on clipped hair. Two causes: skin of the ear's front rim just outside the ellipse grew hair (skin beside an ear and further out than 0.89 to 0.94 of the ear marker now grows none), and short followers took the whole difference of root normals, up to a right angle beside the ear (at most 14 degrees now). Hair under 8 cm, and hair combed back, is cut where it reaches the ear.
- A net of bare scalp on clipped backs. Clumps gathered hair a few millimetres long into points; the clump and sub-clump pulls now grow in between 1 and 3.5 cm of length. `lift` likewise comes in between 1 and 3 cm, so clipped hair lies down.
- Loops and tufts standing at the crown. The whorl's swirl nearly cancelled the comb on one side of it, where strands stood on end; it is weaker (0.9, was 1.6). Room for a curl comes in only where the curl starts, also while draping.
- `Flow::Up` combs as `Back`, with the lift on the top only.

### the body field reaches below the longest hair
- refers-to: src/head.rs :: BODY_BOX
- kind: fix
- logged: v0.16.0 · 2026-12-21

The body field ended 62 cm under the head joint and hair of 60 to 68 cm hung past it on MPFB2 (frg-hairsim's log has what that did). It now spans 42 cm to each side, 96 cm down, 36 cm behind and 32 cm in front, at the same 8 mm cells.

### fields signed by winding; the head and the body apart
- refers-to: src/field.rs :: Field::in_box_closed, row_winding; src/head.rs :: Head::field, Head::body, Head::whole, only, from_body
- kind: fix
- logged: v0.16.0 · 2026-12-21

Found while chasing frg-hairsim's stretch (its log has the measurements). The sign of a cell was the facing of its nearest triangle; where MHR's relaxed arm sinks into the torso, or deeper inside than the triangles near the box reached, that triangle faced the wrong way and 4 to 6 cm inside the shoulder read 40 to 60 mm outside, so braids were grown through the shoulder. `Field::in_box_closed` takes the whole closed mesh as well and signs each cell by the winding number along its grid row: every triangle crossed by a row's line adds one where it faces back along the row and takes one where it faces forward, counted up to the cell; a row whose crossings do not sum to zero (a hole, or a line through an edge) keeps the old rule. Distances still come from the closest point transform. `in_box` is `in_box_closed` with the same triangles. Second, the two fields each held the other's part, which hair dynamics carries differently (the head field with the head, the body field in the world): the body field kept the head where it was at rest and the head field the shoulders. `Head::field` is now the head alone and `Head::body` the body without the head (the skin at least half weighted to the head joint and below it in the skeleton is the head): each is the closed body's field over its own triangles, set outside wherever the field of everything is nearer to the other part. The old whole field near the head stays as `Head::whole`, which growing, fitting, brows and `Context::of` use, so grooms grow as before apart from the sign fix. `Head` is an output struct (only `from_body` builds it), so the new field is additive. Building the four fields takes about 1.6 s per head here (0.8 s before).

### a gathered strand's band is a station
- refers-to: src/recipe.rs :: tied, Grower::updo, Grower::gathered, Recipe::grow
- kind: fix
- logged: v0.16.0 · 2026-12-21

A ponytail or braid strand was thinned as one path and resampled at equal arc length: thinning drops points that turn back, so where hair from the crown comes down to a lower band and then goes out and down, the start of the tail was dropped and its stations ran straight through the head (33 mm inside it); and the band fell between stations, so the tail turned about a point short of it. `tied` thins the way to the band and the tail apart, puts a station exactly at the band (stations shared in proportion to the two lengths, at least one before it and three after) and gives the guide a hold that reaches it.

### pushing out until clear
- refers-to: src/recipe.rs :: Grower::push_out, PUSH_PASSES
- kind: fix
- logged: v0.16.0 · 2026-12-21

Two passes against the head and body fields left strand points a few millimetres inside the body where the two pushes fought (the shoulder under a braid); up to eight passes now, stopping when both clearances hold.

### hair beside the face, not before it; slicked hair down the back
- refers-to: src/recipe.rs :: Grower::off_face, Grower::comb (Flow::Back), CHEEK_REACH; src/fibre.rs :: fibres_on, CHEEK_REACH
- kind: fix
- logged: v0.16.0 · 2026-12-21

Long layers on MPFB2 showed strands hanging in front of the face in the side view: hair moved to the temple kept its depth, so from the side it hung before the cheek. Points moved out to the temple, and hair beside the face out to 1.4 temple widths, also move back toward 2.5 cm behind the eyes (as much as they moved sideways), and the strand is pushed out of the head again after. Points only part way to the temple keep their depth, or they were pulled into the forehead and stacked there. `Flow::Back` combed every point back, so on the back of the head the two sides met at the middle and parted there (slicked back split at the back); it now turns to straight down where the scalp faces back (fully once the normal points 0.6 backward).

### brows and lashes that read at a distance
- refers-to: src/strands.rs :: short_fibres, TAPER_FROM; src/brow.rs :: BROW_RADIUS; src/lash.rs :: LASH_RADIUS
- kind: decision
- logged: v0.16.0 · 2026-12-21

At portrait distance (0.75 m, 900 pixels) brow hairs at their true thickness cover a fifth of a pixel each, and the natural brow darkened the skin by only a quarter: it read grey and the lashes were faint. Measured on MPFB2 with form3d-view: the brow's darkest twentieth of pixels went from (132, 113, 99) to (81, 71, 61) with the changes below, against skin at (196, 165, 143). The taper now holds the root radius over the first half of the hair and narrows to 15 % at the tip (terminal hairs thin near the tip, not along their length); brow strands are drawn 1.25 times the style's root width in radius (was 0.7) and lash strands 0.9 times the lash thickness (was 0.65). This is a little thicker than real hair and stands in for the skin under and around brows and lashes that real ones shade; close up they are still single tapered hairs.

### why
- refers-to: src/follow.rs, src/coil.rs, src/strands.rs, src/rider.rs; Cargo.toml :: version
- kind: decision
- logged: v0.16.0 · 2026-12-21

Round 4's screenshots and the owner called the 0.10.0 hair unacceptable: followers sat in a disc round each guide, so every guide became a visible rope; curls were added on top of the hanging hair (P-018) and drawn with too few points; brows and lashes were ribbons and cards that apps drew as slabs. Round 5's quality bar asks for interpolated density, clumps with tapered tips and sub-clumps, curls that keep length and can start partway, a crown whorl, a soft hairline, partings that show scalp, rest on head and shoulders, strand brows and lashes. The crate moves to version 0.16.0, the pack version it last changed in.

### follow.rs, the followers
- refers-to: src/follow.rs :: grow, interpolate, coherent, samples_for; src/fibre.rs :: fibres, fibres_on; src/groom.rs :: Followers
- kind: decision
- logged: v0.16.0 · 2026-12-21

With a scalp, follower roots are drawn over the whole scalp by its density (the hairline thins them) at `per_cm2` strands per square centimetre (0 keeps the old count, `children` per guide), times the level of detail, which is the stated preview factor; a preview below 1 widens each fibre by one over the square root of the factor so the coverage holds. Each follower interpolates the paths of up to six nearby guides (Gaussian weights of root distance, sigma 0.8 times the guide spacing), each guide's offsets turned from its own root normal to the follower's (the standard guide-interpolation of strand modelling, e.g. Daldegan et al. 1993, Yuksel et al. 2009 for the frame transport). A neighbour joins only when its path stays with the nearest guide's at a quarter, half and the end of the length (within 15 % of the arc plus 6 mm plus half the root gap) and it is in the same plait strand: this keeps partings, the whorl and updo strands apart, so a part shows scalp instead of being bridged. Clumps: one per guide (`clumps` 0, the old behaviour) or `clumps` centres spread over the scalp by farthest-point sampling; every follower joins the nearest coherent centre; the clump path carries the curl and plait (length kept) and a low-frequency wobble (`clump_noise`, 2 mm plus 3 % of the length); followers take the clump's curl displacement and are drawn toward the clump path by `clump` times a profile that rises late (tips only) or early (`clump_profile`), so clump tips taper. Sub-clumps pick centres among a clump's followers and pull from a quarter of the length. Flyaways (1.5 % of fibres times `flyaways`) leave their path quadratically toward the tip, shorter and thinner; frizz touches half of the fibres times `frizz` with a 1.5 mm fine noise. Hairline: where the root density is under 0.6, a share of the fibres that grows as the density falls (1 - density / 0.6) is cut to a baby hair of 1 to 3 cm, thinner; the rest keep their length, so the edge is a falloff of fine short hairs (cutting every hairline fibre to a fraction of its length left straight-edged shelves at the nape). Taper: full width to 80 % of the length, then down to 15 % (the old 1 - 0.92 t^4 thinned long hair from mid-length and made the ends wispy). Point count: the larger of what the app asks and ten points per turn of the tightest curl plus eight, at most 128 (S-formcharacter-011: curls drawn as zig-zags). Ids stay guide times 1024 plus a per-guide count, so scissors records still name fibres. `fibres_on` adds the push out of the head and upper-body fields (1.5 mm, span lengths kept): interpolated and curled fibres can dip a few millimetres into the scalp or the back, which the guides cannot. Without a scalp the old guide-frame followers stay.

### coil.rs, curl that keeps length (P-018) and the curl shape (P-019)
- refers-to: src/coil.rs :: curl_path, amplitude, offset; src/groom.rs :: Curl, CurlShape, Curl::preset; src/edit.rs :: Edit::Coil
- kind: decision
- logged: v0.16.0 · 2026-12-21

The hair is walked by its own length s in steps of ds: the curl angle advances 2 pi f ds; the offset (radius r(s) along the frame's normal, and times 1 - flatness along the binormal) changes by d; the step advances along the axis by the du that makes |t du + d| = ds (a quadratic), or not at all when the turn alone uses the step (a coil too tight to fit coils in place). The curled hair is as long as the axis and ends higher: it draws up as real curly hair does (P-018: 0.10.0 was 8.6 to 22.6 % longer). The curl starts after `start` of the length, grows in over the ramp, scales to `tip` at the end; `flatness` 1 is a wave in one plane, `left` winds the other way; `keep_length` false gives the old additive helix. A flat wave lies along the frame normal (out of the hair's surface) so its S shows in profile and as light bands from behind; a sideways wave moved a whole sheet together and read as straight. These live in `CurlShape` on the guide, not in `Curl`, so `Curl` keeps its four fields and every caller that writes `Curl { radius, frequency, phase, ramp }` still builds (law 7); `Edit::Coil` sets both, `Edit::Curl` sets the curl and leaves the shape (default: keep length). `Curl::preset` names eight curls with their shapes (blowout, waves, beach, hollywood, curls, ringlets, coils, kinks; our values). Texture in a recipe gains start, tip and flatness; a flat texture keeps neighbouring locks' phases together (jitter 1 - 0.85 flatness) so waves run through clumps. The curl maths is our own (no GroomLab code read; the GroomLab NOTICE row stands as before).

### rope, plies and plaits
- refers-to: src/follow.rs :: grow; src/coil.rs :: plait_path; src/groom.rs :: Followers::rope, plies, twist, Plait; src/file.rs :: PLAT
- kind: decision
- logged: v0.16.0 · 2026-12-21

`rope` holds each clump's fibres inside a cylinder of that radius from 6 % of the length, narrowing at the tip (locs, twists). `plies` (2 to 4) wind sectors of a clump round its path at `twist` turns per metre (two-strand twists). A `Plait` on a guide makes its lock strand 0, 1 or 2 of a three-strand plait after `start`: across by half the width times sin a, through by a third of it times sin 2a, a advancing 2 pi per period plus a third of a turn per strand (the figure-of-eight paths of the three strands interleave); the woven path is cut back to the length it had. Followers keep to guides of their own strand. All of it is fibre-time geometry: a guide's 24 stations cannot hold a plait's crossings.

### recipe.rs, whorl, braids and the face
- refers-to: src/recipe.rs :: Whorl, d_whorl, Updo::Braids, Grower::comb, Grower::off_face, Grower::updo, Grower::gathered
- kind: decision
- logged: v0.16.0 · 2026-12-21

Every recipe now has a crown whorl by default (chart 165 degrees, 58 degrees up, radius 3 cm, strength 0.45, clockwise; `"whorl": null` turns it off): near it the comb turns round the whorl point in the scalp's tangent plane (a stronger whorl with an outward lean stood up as a tuft and opened a gap). Fibres made by `fibres_on` are also kept off the eyes the same way. `Updo::Braids` gathers each side to a point (azimuth mirrored for the right) with a narrow band and gives the guides plaits by root azimuth (front, side, back strands). Hair that is not a fringe is kept out of the space in front of the face between the temples, brow line to chin, moved toward the nearer temple, so a deep side part falls beside the face (S-formsculpt-018: waves hung over the eyes).

### strands.rs, brows and lashes
- refers-to: src/strands.rs :: short_fibres, carry; src/brow.rs :: Brows::fibres, Brows::follow, radius, colours; src/lash.rs :: LashStyle::strands, Lashes::fibres, hairs; src/pigment.rs :: coarse_colour
- kind: decision
- logged: v0.16.0 · 2026-12-21

Brows and lashes are now available as strands for the same strand renderer as scalp hair (S-formsculpt-017, S-formcharacter-012): brow hairs as they grew, eight points each, root radius half the style's width, tapering over the whole hair; lashes grown along each lid line at the style's density per millimetre (lower lids 0.6 of it), leaving the margin forward and 8 degrees up (4 down below), curling up by the profile's lift toward the tip, leaning out toward the outer corner, tips drawn together in clumps of three to seven. The ribbons and cards stay for apps that draw them. `Brows::follow` carries brows from one shape of a head to another (photo fit, face sculpt): every point keeps its coordinates in its root triangle's frame (S-formcharacter-010: brows vanished under the fitted face). Brow and lash colour is `coarse_colour`, transmittance through three times the scalp hair's preview depth: these hairs are coarser and denser in eumelanin, and a melanin of 0.25 now gives (0.34, 0.16, 0.03) rather than a blond (0.66, 0.53, 0.31) (P-024; the reference's 0.106, 0.055, 0.017 is darker still, a tuning choice).

### rider.rs
- refers-to: src/rider.rs :: Rider
- kind: decision
- logged: v0.16.0 · 2026-12-21

Growing 30,000 fibres takes 0.4 to 3 s here, too slow for every frame of dynamics. A `Rider` ties fibres made once to the three nearest guides (its own always) by Gaussian weights and moves each point by the weighted guide displacement at the same fraction of length: 60 to 200 ms for a million points on this shared machine, a few milliseconds of plain additions on a desktop core.

### the parity items
- refers-to: src/edit.rs :: Edit::Part, PART_MIN, Edit::CutHeight, cut_bounds, Edit::Refine::stagger_mm; src/curve.rs :: truncate
- kind: fix
- logged: v0.16.0 · 2026-12-21

P-020: a part line shorter than 2 mm (`PART_MIN`) is a click and changes nothing. P-021: `truncate` cuts at a fractional station and spaces the kept points by station, as the reference does; on stations at equal arc length the result is the same as before. P-019: curl presets and shape as above; `Edit::CutHeight` cuts every selected guide where it first passes below a height, minus a hashed tip variation per guide, and `cut_bounds` gives the useful range; `Edit::Refine` takes `stagger_mm`, the most a tip is shortened in millimetres. The reference's settings merge and editor bookkeeping stay the apps'.

### compatibility
- refers-to: src/lib.rs
- kind: decision
- logged: v0.16.0 · 2026-12-21

Additive (law 7): new modules, functions, types and enum variants (`Edit::Coil`, `Edit::CutHeight`, `Updo::Braids`), new fields with serde defaults on `Followers`, `Texture`, `Recipe`, `Guide`, `Refine`, and new fields on the output structs `Brows` and `Lashes`. `Curl` and `FibreOptions` keep their fields (apps and the parity adapter write them literally). `.fgroom` stays format 1: the curl shape and plaits travel in optional `CURL` and `PLAT` sections that older readers skip. Behaviour changes on purpose: curls keep length, followers are interpolated, `Fibres::samples` may be larger than asked for curly grooms, every recipe has a whorl unless it says not to, brows and lashes are darker at the same melanin, the hairline falls off over 13 mm instead of 5.

### what was checked
- refers-to: src
- kind: rationale
- logged: v0.16.0 · 2026-12-21

`cargo check --workspace --locked` and `cargo clippy -p frg-groom -- -D warnings` (clean). A scratch program (not committed) grew every form3d-groom 0.2.0 style on the MHR and MPFB2 heads at 1.72 m in the relaxed stance, made fibres with `fibres_on` at a preview factor of 0.3, and rendered front, side and back with form3d-view; the images are in the round's shots folder and were looked at; points inside the head or body after `fibres_on` were counted (0 to a few dozen of about a million per style). The groom parity units were rerun against this tree (see the lane notes for numbers).

## the crate as a whole

### why a new crate, its name and version
- refers-to: Cargo.toml; ../../Cargo.toml :: workspace.dependencies.frg-groom
- kind: decision
- logged: v0.10.0 · 2026-12-21

The full-scope plan (sections 3 and 5.1) puts guides, followers, every grooming edit, mesh-to-groom, brows and lashes in a new crate `frg-groom` for form3d 0.10.0. Like `frg-body` it is form3d's own and carries the pack version it first ships in, 0.10.0; the FormRig crates keep 0.17.1. Behaviour comes from the clean-room spec sections 5.1, 5.2, 5.4 (mesh-to-groom) and 4.5 (brows and lashes), described there in the analyst's words; the code, the formats, the constants and the library are ours.

### what it depends on
- refers-to: Cargo.toml :: dependencies
- kind: decision
- logged: v0.10.0 · 2026-12-21

frg-body (a body to groom on), frg-facesolve (its face markers give the anchors), glam, serde and serde_json, all already in the workspace: no new crates.io package, no licence row. The grooming itself does not need a body: `Scalp`, `Field`, `Recipe::grow` on any `Head`, the edits, followers and the file all work on plain meshes; `Head::from_body` is the bridge to MHR and MPFB2.

### units and frames
- refers-to: src/head.rs :: Head; src/groom.rs :: Guide
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Everything is in metres in the head frame: the origin at the head joint of the body the head came from, the body's axes (+y up, +z front, +x the body's left). Guides are stored there (spec 5.1: metres in a head frame), so a groom moves with the head by one rigid transform (`Head::follow`, Horn's fit of the scalp) and onto a reshaped head of the same model by its root bindings.

### determinism
- refers-to: src/rng.rs
- kind: decision
- logged: v0.10.0 · 2026-12-21

No wall clock, no threads, no hash maps whose order matters (BTreeMap wherever order shows). Every random choice comes from SplitMix64 (Steele, Lea and Flood 2014) seeded by a recipe seed mixed with an item index (`Rng::derive`), so one fibre's numbers do not depend on how many another drew. The same recipe on the same head gives the same groom bit for bit; the scratch checks compared two replays and a file round trip for equality.

## src/head.rs

### anchors from frg-facesolve's markers
- refers-to: src/head.rs :: Head::from_body, Anchors
- kind: decision
- logged: v0.10.0 · 2026-12-21

frg-facesolve already finds 23 markers on both bases' default heads (head top, forehead, bridge, nose base, mouth, chin, eyes, brows, ears, jaw). Their vertices, read on the evaluated body, give the anchors in the head frame, so a reshaped body moves them. The brows and lashes and the hairline are placed from them; no landmark data is shipped.

### the hairline
- refers-to: src/head.rs :: hairline_density, chart_centre
- kind: decision
- logged: v0.10.0 · 2026-12-21

A growth density per skin vertex. Our table of hairline heights by azimuth round the chart centre (degrees from the front: 0, 28, 46, 60, 70, 78, 96, 112, 130, 180), in head-relative heights: the front hairline one lower face (nose base to chin) times 0.95 above the brows (the face in thirds), a slight temple recess, the sideburn dipping below the ear marker, a band over the ear, and the nape at the mouth less 0.15 lower faces; soft over 5 mm. The ears are cleared within 3.5 cm of the ear marker. Two filters keep it on the outer scalp: the vertex normal must face away from the chart centre (smoothstep 0.1 to 0.4 of the cosine), and only the hair region joined over the skin to the top of the head is kept (`connected_to_top`). The second was needed on MPFB2, whose head skin includes the inside of the mouth: its roof faces away from the centre and sits at nape azimuths, and grew hair until the connected-region rule removed it. The chart centre sits between the ears and the top, 45 % of the way from the ears toward the forehead. Tuned by eye on renders of both default heads; scalp hair area comes out 561 cm2 (MHR) and 652 cm2 (MPFB2).

### the skin it grows on
- refers-to: src/head.rs :: head_and_neck_skin
- kind: decision
- logged: v0.10.0 · 2026-12-21

The connected skin at least half weighted to the neck joint or below, holding frg-facesolve's head skin. Head weight alone (frg-facesolve's mask) stops above the nape on MPFB2, whose neck joint owns that skin; with it the MPFB2 nape had 66 rooted fibres in a test style against 1,313 on MHR, with the neck included 543.

### the two fields from the closed body
- refers-to: src/head.rs :: Head::field, Head::body, FIELD_CELL, BODY_CELL, BODY_BOX
- kind: decision
- logged: v0.10.0 · 2026-12-21

Hair is kept off the character by signed distance fields, not by the head skin alone: the head skin is open at the neck, and a field of an open mesh has no clear inside (strands below the head read 11 cm "inside"). Capping the hole fixed the sign only partly, so both fields are built from the whole closed body's triangles near their box: a fine one (4 mm cells) over the head skin's bounds plus 5 cm, and a coarse one (8 mm) over the neck, shoulders, chest and back (x within 34 cm, y from 62 cm below to 8 cm above the head joint, z from 24 cm behind to 26 cm in front). Triangles within 6 cm of a box are used, which keeps every distance inside the box right. Building both takes about 0.8 s per head on this machine.

### the capsules
- refers-to: src/head.rs :: Head::from_body (capsules), low_quartile
- kind: decision
- logged: v0.10.0 · 2026-12-21

Body proxies for frg-hairsim (spec 5.3): neck to head, two chest capsules side by side, each shoulder (clavicle to upper arm) and each upper arm. Radii are the lower quartile of the distances from the segment to the skin vertices that bone owns (times 0.9 to 0.95), and the chest uses the 10th percentile as its radius with the two capsules set apart by 0.8 of the gap to the median, because one round capsule round a flat torso held authored hair 5 to 8 cm inside it. Capsules sit inside the body by design; the fields are the accurate colliders.

## src/scalp.rs

### bindings
- refers-to: src/scalp.rs :: Binding, Scalp::point_on
- kind: rationale
- logged: v0.10.0 · 2026-12-21

A root is a scalp triangle and barycentric weights (spec 5.1: a root binding on the scalp), so it follows the scalp through shape and expression changes; `point_on` reads it on another placement of the same vertices.

### root sampling
- refers-to: src/scalp.rs :: Scalp::sample, Scalp::candidates
- kind: decision
- logged: v0.10.0 · 2026-12-21

Candidates six times the wanted count, by triangle area times its largest vertex density, each kept with probability density over that largest density (so the hairline thins), then farthest-point selection with distances scaled by the square root of the candidate's density. Even spacing matters more than exact density for guides; followers carry the density. 400 to 460 guides give about 1 cm spacing on both heads.

### Horn's fit
- refers-to: src/scalp.rs :: rigid_fit
- kind: rationale
- logged: v0.10.0 · 2026-12-21

The rotation and translation between two placements of the scalp by Horn's closed form with unit quaternions (J. Opt. Soc. Am. A 4(4), 1987): the largest eigenvector of the 4 by 4 matrix from the weighted cross-covariance, found by power iteration with a shift so it converges to the largest eigenvalue. `Head::follow` uses it to carry a groom with the head.

## src/field.rs

### the closest-point transform
- refers-to: src/field.rs :: Field::in_box
- kind: decision
- logged: v0.10.0 · 2026-12-21

Exact distances to each triangle in the cells round it (Ericson's closest point on a triangle, Real-Time Collision Detection 5.1.5), then two raster sweeps, forward and backward, that offer each cell its 26 neighbours' closest triangles: a closest-point transform in the manner of Mauch's CPT and of fast sweeping (Zhao 2005), far cheaper than a brute search. The sign is the side of the closest point's interpolated vertex normal, which needs a closed mesh. Distances are sampled trilinearly; the gradient is central differences at half a cell.

### values outside the grid
- refers-to: src/field.rs :: Field::distance, Field::contains
- kind: decision
- logged: v0.10.0 · 2026-12-21

Outside the grid the value is the nearest border value plus the distance to the grid, which is continuous. An earlier version took the larger of the border value and zero, which jumped where the body crosses a face of the grid and made a false surface that held simulated strands stretched by 20 to 40 %. Users that care (frg-hairsim) only trust a field inside it (`contains`).

## src/recipe.rs

### the six-region length map
- refers-to: src/recipe.rs :: Lengths::at
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.1: styles are recipes. A length at front, top, crown, side, back and nape, blended by Gaussian weights of the angle between the root's chart direction and each region's centre (0.6 radian width). Fades, undercuts, layers and mullets are written as length differences between regions; the blend makes them smooth.

### combing
- refers-to: src/recipe.rs :: Grower::comb, Grower::strand
- kind: decision
- logged: v0.10.0 · 2026-12-21

Each strand starts along its root normal (lifted by `lift`) and is steered in 4 mm steps by a combing direction on the surface's tangent plane and by gravity, which grows over the first 6 cm. The combing direction is the flow (down, back, forward, up, out) with a term that wraps it over the head where the plain direction has no tangent part: "back" on the forehead goes up, "down" on the crown spreads outward, "forward" at the back goes up. A part (centre, or a side part at an angle, as an x offset of a vertical plane) adds a push away from the part line that fades over 0.6 of the head half-width, on the top and front only. Down and out flows also push front strands sideways and back off the face. Constants are ours, tuned on renders of all 26 library styles on both heads.

### holding hair off the head and body
- refers-to: src/recipe.rs :: Grower::push_out, BODY_SKIN
- kind: decision
- logged: v0.10.0 · 2026-12-21

Each step is pushed out of the head field to a clearance (1.2 mm plus the recipe's volume, growing in over the first 2 cm, more for roots higher on the head so crown hair lies outermost, plus the texture's curl radius so curls have room) and out of the body field to 4 mm plus the curl radius, two passes. After growing, `Fibres::refit` pushes followers out the same way. Across all 26 library styles on both heads, at most 21 of up to 1.3 million fibre points sat more than 1 mm inside the head or body (most styles none).

### fringe and hem
- refers-to: src/recipe.rs :: Fringe, Hem, Grower::below_hem, Grower::in_fringe
- kind: decision
- logged: v0.10.0 · 2026-12-21

A fringe takes the roots within a width (degrees of azimuth) of the front and a depth (degrees of elevation) behind the hairline, combs them forward (swept to one side, or for a curtain split at the middle and swept out) and ends them a set distance below the brow line. A hem is a blunt cut: a plane a height above the chin, tilted front to back; strands end where they pass below it.

### updos
- refers-to: src/recipe.rs :: Updo, Grower::updo, Grower::anchor, advancing
- kind: decision
- logged: v0.10.0 · 2026-12-21

All hair walks over the surface toward a band at a chart azimuth and elevation (each step along the tangent toward the band, pushed out to 2.5 mm), then a ponytail hangs from the band with each strand at its own spot in an 11 mm band fanning to 3 cm, or a bun coils round the band's axis. The band is found by marching in from outside along its direction (from inside, MPFB2's head centre reads as outside because the nearest surface there is internal, and the band landed in the skull). The hold of an updo strand is the share of its length up to the band (all of it for a bun), so dynamics leaves the gathered part alone. Paths keep only points that advance at least 2 mm and do not turn back, so no station collapses.

### texture
- refers-to: src/recipe.rs :: Texture; src/groom.rs :: Curl
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Straight, wavy, curly, coily and loc textures are one helix per lock (radius, turns per metre, ramp from the root, variance per lock), drawn when fibres are made (see fibre.rs); 24 stations per guide cannot carry a tight curl, so the guide stays the lock's axis.

## src/edit.rs

### records rather than commands
- refers-to: src/edit.rs :: Edit, apply, replay
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.2: every edit is a record, and replaying the records in order on the same grown groom gives the same groom. Screen-space tools (sculpt, scissors, root-length trace) record their result, not the gesture, through generator functions (`sculpt`, `scissors`, `root_length_trace`) that take a `View` (a column-major view-projection matrix of the head frame and a viewport size), so a record replays without a camera. The records are serde enums tagged by `op`, which is the form the `.fgroom` file and the library use.

### units of the records
- refers-to: src/edit.rs :: Station, UNIT_M, ROOT_LENGTH_LIMIT_MM
- kind: decision
- logged: v0.10.0 · 2026-12-21

As the spec gives: sculpt displacements per guide from the first moved station, in hundredths of a millimetre as integers; scissors ends per fibre id in thousandths of the fibre's length; root length offsets in hundredths of a millimetre, held within 120 mm.

### each edit's meaning
- refers-to: src/edit.rs :: apply
- kind: decision
- logged: v0.10.0 · 2026-12-21

Sculpt moves stations by a smooth screen falloff (1 - d^2)^2, never the root. Part spreads, closes or lifts both sides of a part line by rotating each segment about an axis through the root, the angle fading to 30 % along the lock and over the part's width. Shape resamples a traced path at the guide's own arc fractions, scaled to keep the guide's length, root fixed. Cut sweeps spheres along a path and ends guides and fibres at their first station inside. Trim and refine's stagger shorten fibre ends by up to a fifth of the length, at random per fibre. Curl sets each lock's helix, varied per lock. Tint and untint paint a key colour's weight onto root, middle, tip or accent fibres. Pin and hold paint the values dynamics reads. Root length adds length at the root (the lock slides out) or removes it there. Refine scales thickness, gathers followers to the guide (negative spreads), softens bends (Laplacian smoothing that keeps span lengths) and staggers tips. Blend moves guides toward another version's stations except protected lock groups. Fit is the silhouette box: width and lower width scale offsets from the midline, crown height lifts top locks, hanging ends drop the lower ends, back depth pushes the back out, forehead clearance moves front hair forward, extend ends lengthens or shortens at the tip, ends forward brings the tips forward; then refit. Group sets, adds to, removes from or deletes a named lock group. Followers and colour replace those settings.

### refit
- refers-to: src/edit.rs :: refit; src/fibre.rs :: Fibres::refit
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Pushes stations out of the head and body fields and capsules to 1.5 mm, three passes, then restores each span's length from the previous station, so a lock keeps its length. Spec 5.2's "refit followers against the character on release".

## src/fibre.rs

### followers in the guide's frame
- refers-to: src/fibre.rs :: fibres
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.1: followers ride the guide in its tangent frame. The guide is resampled smoothly (centripetal Catmull-Rom, Yuksel, Schaefer and Keyser 2011) and given rotation-minimising frames by the double reflection method (Wang, Juttler, Zheng and Liu, ACM TOG 27(1) 2008). Each follower's root is a random point of a disc on the scalp's tangent plane at the guide root (radius 0.6 times the mean root spacing times `spread`), flattened along the strand direction by `fill` (the fan across the lock), and carried along the guide in its frame, drawn toward the axis toward the tip by clump and gather. Roots are then seated on the nearest scalp triangle near the guide. Strays (`flyaways`), frizz (a small fast helix per fibre) and per-fibre ends (trim stagger, cuts, scissors) follow. Fibre ids are guide times 1024 plus child, so a scissors record names the same fibre after a replay; the followers settings must not change between the cut and its use, which the record order guarantees.

### curl (the GroomLab-style lock curl and its licence check)
- refers-to: src/fibre.rs :: fibres (curled); src/groom.rs :: Curl; ../../NOTICE.md
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.2 says the reference app's lock curl is adapted from GroomLab (Apache-2.0): a helical offset along the lock with radius, frequency and phase, using travelled distance as well as chord for continuity. Licence check, 21 December 2026: GroomLab (github.com/thekesslereffect/groomlab) is Apache-2.0, Copyright 2026 Nick Rutlinh, with a NOTICE file; its Blender add-on under `hosts/blender/addon/` is GPL-3.0-or-later and was not opened; the GroomLab name and logo are its author's trademarks. No GroomLab code was read or copied: the curl here is the textbook helix about a curve's rotation-minimising frame, offset = r(s) (n cos a + b sin a) with a = 2 pi (f s + phase), the angle by the travelled arc length s and the radius growing in by the chord from the root (so a lock that curves back near its root does not jump). Because the behaviour is credited to GroomLab in the spec, NOTICE.md gains an attribution row naming GroomLab, its licence and its author, and stating that no code was taken; the integrator writes it from this lane's notes.

### taper and colour
- refers-to: src/fibre.rs :: fibres
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Spec 5.1's taper: radius = width times radius scale times thickness times (1 - 0.92 t^4). Colour: the pigment's preview colour at the root moving to the tip-lightened pigment by t^1.5, grey fibres at the groom's grey share, then the four tint zones (root fading out over t 0.1 to 0.35, tip fading in over 0.6 to 0.9, middle between, accent on a quarter of the fibres).

## src/pigment.rs

### the absorption coefficients and where they come from
- refers-to: src/pigment.rs :: EUMELANIN, PHEOMELANIN, Pigment::absorption
- kind: decision
- logged: v0.10.0 · 2026-12-21

Fibre colour from melanin amount, redness and dye (spec 4.5 for lashes, used for all hair). The absorption per unit concentration of eumelanin (0.419, 0.697, 1.37) and pheomelanin (0.187, 0.4, 1.05) are the published values of d'Eon, Francois, Hill, Letteri and Aubry, "An Energy-Conserving Hair Reflectance Model" (EGSR 2011), used the same way in PBRT's hair model: measured physical constants, not code. Our mapping: total concentration 8 m^2 for melanin m, split by redness; the dye adds -1.6 a ln(dye colour). The preview colour is the transmittance through a depth of 1.6 times 0.92, tuned so 0.25 reads blond, 0.55 brown and 0.9 near black; a renderer takes `concentrations()` and `absorption()` instead.

## src/brow.rs

### the brow chart
- refers-to: src/brow.rs :: BrowStyle
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: brows are individual hairs from guide fields per side in a neutral skin millimetre frame. Our chart per side: u lateral (millimetres from the eye marker's vertical line, mirrored for the right), v up from the brow marker's height. A style is three points (inner end, arch peak, tail) joined by a centripetal Catmull-Rom spline, a thickness at each (the last fifth tapering further), hairs per square millimetre, hair length and angle at the inner end, body and tail, lift off the skin, bend back to it and jitter. Upper rows lie flatter and lower rows rise more (14 degrees per unit across), the herringbone of a real brow. Constants of the 12 library styles are ours, read off renders on both heads; about 200 to 560 hairs per brow.

### hairs and their binding
- refers-to: src/brow.rs :: Frontal, BrowStyle::grow
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: bound orthographically to the forehead triangles. `Frontal` finds the frontmost head skin triangle under a head-frame (x, y) looking down -z, prefiltered to the brow's box, and gives the point, its triangle and barycentric weights (the binding) and the skin normal. Each hair leaves the skin along the chart angle in the skin's tangent plane, lifted, and bends back toward the skin, kept 0.2 mm off it by the head field; checked on all 12 styles on both heads with no hair point inside the skin.

### ribbons
- refers-to: src/brow.rs :: Ribbons
- kind: rationale
- logged: v0.10.0 · 2026-12-21

Each hair is a strip facing the skin normal (so it reads from the front), width tapering as 1 - t^1.5 to nothing at the tip, alpha from 0.95 at the root to 0.35 at the tip as vertex alpha, the pigment's colour as vertex colour. Lash cards use the same type.

## src/lash.rs

### lid lines from the opening or a fitted curve
- refers-to: src/lash.rs :: lids
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: lash cards from the head. The two bases differ: MPFB2's skin opens into the eye socket (about 30 mm deep), MHR's is closed over the eyes. A depth map of the head skin from the front (0.5 mm cells, 44 by 30 mm round the eye marker) marks cells more than 6 mm behind the window's median depth; the opening is the connected region of such cells nearest the eye marker, accepted only if it does not reach the window's edge and spans 0.3 to 0.75 of the distance between the eyes (an earlier test without these took the sloping sides of the face for a 152 mm lid). Its top and bottom edges column by column are the lid margins. Where there is no opening, an almond curve about the eye marker sized from the distance between the eyes (half-width 0.22, upper height 0.07, lower 0.055, a slight outer lift) is laid on the skin. Both are smoothed and resampled to 24 points from the inner corner. Results: MPFB2 from its opening, 22 mm wide (the corners are shallower than the depth test); MHR from the curve, 28 mm.

### cards
- refers-to: src/lash.rs :: LashStyle::card
- kind: decision
- logged: v0.10.0 · 2026-12-21

A strip of quads along each lid line, five rows from the margin outward, leaning a little outward toward the outer corner and curling up (down for the lower lid) by the style's curl profile; its height at each point is the style's length profile there. Texture coordinates: u along the lid, v from root to tip, upper lashes in the top half of the map and lower lashes in the bottom half.

### coverage maps
- refers-to: src/lash.rs :: LashStyle::coverage
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 4.5: coverage maps generated per style with a seed and two profiles. Each lash is a tapered stroke drawn with an antialiased disc from its root on the band's lid edge to its tip, its length 65 to 100 % of the band, leaning outward toward the outer corner, and every few lashes (3 to 7 by the clump value) pulled toward a shared clump tip. The map is RGBA8: the lash colour from the pigment in RGB, coverage in A. 512 by 128 by default; coverage 7 to 17 % across the library.

## src/mesh.rs

### our mesh-to-groom method
- refers-to: src/mesh.rs :: mesh_to_groom
- kind: decision
- logged: v0.10.0 · 2026-12-21

Spec 5.4 says the reference app converts hair cards or a blockout mesh with a C++ WebAssembly library (AnyHair, Apache-2.0); the brief asks for our own method, and nothing of AnyHair was read or used. Ours: weld the mesh, split it into connected parts, and call a part a card if it has open edges and a blockout if it is closed. On each part, the geodesic distance (Dijkstra over edges) from its root: for a card, its vertices within 8 % of the part's head-distance range of the scalp; for a blockout, the parting line (centre, or 2.5 cm to one side, on the top) or the crown. The flow is the surface gradient of that distance per triangle (the standard linear-triangle gradient), averaged to the vertices by area and smoothed over the vertex graph 0 to 12 times (`precision` 1 to 0). Strands start at random points of each card's root band (the first 15 % of its distance) or wherever a blockout lies within 5 cm of scalp that grows hair, and step 4 mm along the interpolated flow, projected back onto the part (closest point through a triangle grid), until the distance stops growing or they leave the part. A blockout's strands are carried in toward the head by the volume loft (a random layer per strand between the shell and the clearance), a card's are offset up to 5 mm off the card. Each strand is joined to the nearest scalp root, pushed off the head by the clearance and resampled; guides are the strands with the farthest-spread roots (farthest-point), resampled to 24 stations and bound to the scalp. The mesh is turned so its front axis faces +z first.

### its settings
- refers-to: src/mesh.rs :: MeshOptions
- kind: rationale
- logged: v0.10.0 · 2026-12-21

As spec 5.4 lists them: front axis, parting mode, strand count, points per curve, flow precision, root and tip radius, volume loft, head clearance, and the finish (followers: children, density, radius scale, clump, flyaways), plus the guide count and a seed.

### what it was checked on
- refers-to: src/mesh.rs
- kind: rationale
- logged: v0.10.0 · 2026-12-21

On both heads, in a scratch program not committed: 147 cards of 16 mm built from a long wavy library groom gave 3,000 curves and 200 guides whose middle stations lie on average 11 mm (MHR) and 16 mm (MPFB2) from the nearest source guide, in about 2 s; a closed ellipsoid shell over the head with a centre parting gave 3,000 curves and 260 guides of 3 to 37 cm following the shell, in about 3 s. Rendered and looked at.

## src/file.rs

### our own `.fgroom` format, not the reference app's
- refers-to: src/file.rs :: GroomFile
- kind: decision
- logged: v0.10.0 · 2026-12-21

The spec describes the reference app's `.hair` file (a ZIP of style JSON and solved curves). Form3d law 6 rules out copying another product's format, and a ZIP reader is a dependency we do not need, so `.fgroom` is ours, in the family's container style (F3BODY's): little-endian, the magic `FGROOM\0\0`, a format number (1), a section table of (tag, offset, length), 4-byte aligned sections. `META` is JSON: `{"format": 1, "file": ..., "guides": n}` with the name, description, kind (hair, brow or lash), the recipe, the brow or lash style, the edit records and the groom without its guides; `GUID` holds the solved guides as binary (root triangle and weights, lock, hold, end, pin, curl, thickness, gather, stagger, four tints, 24 stations as f32). A library style is META alone (recipe and edits), which an app grows on the user's head; a saved groom adds GUID. A reader refuses another format number, a section out of range, a guide count that differs between META and GUID, and guides of another station count.

### the layout
- refers-to: src/file.rs :: GroomFile::to_bytes, GroomFile::from_bytes
- kind: decision
- logged: v0.10.0 · 2026-12-21

META nests the struct under `file` instead of flattening it: serde's flatten cannot read integer map keys, and the per-fibre scissors ends are a map keyed by fibre id (found when a round trip of an edited groom failed).

### what was checked
- refers-to: src/file.rs
- kind: rationale
- logged: v0.10.0 · 2026-12-21

In the scratch program on both heads: a groom with a recipe, 19 edit records of every kind and its solved guides (620 to 710 kB) wrote and read back equal; regrowing the read recipe and replaying the read edits gave the saved groom exactly; a file cut in half was refused with "section META is out of range".

## what is not there yet
- refers-to: frg-groom
- kind: todo
- logged: v0.10.0 · 2026-12-21

Alembic and GLB lock-card exports (spec 5.4) are frg-export's (form3d 0.14.0). Thumbnails for the library are the apps'. The hairline table is one adult hairline; receding or child hairlines are not offered (no child is reachable in the family). Follower roots are not re-bound per follower to scalp triangles (they ride their guide), so a strong local scalp stretch moves a lock's fibres together.
