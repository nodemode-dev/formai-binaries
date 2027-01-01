# HASHOUT_LOG · frg-regroom

Living context log for `crates/frg-regroom/`. Code comments stay near zero; the reasons, the choices, the sources and the todos live here, anchored to the file and symbol. Newest entry first.

## Org-navi-map

```text
frg-regroom/
├── Cargo.toml
├── examples/mesh_hair.rs   chunky locks, cards and a fused bust made in code, drawn beside their strands
└── src/
    ├── lib.rs       zones, regroom, regroom_with, strands, the share of strands for each zone
    ├── types.rs     Source, Zone, Params, Part, Quality, Regroomed
    ├── mesh.rs      welding, winding, pieces, open edges
    ├── space.rs     the grid of hair, air and skin; the head under it; blurs and eigenvectors
    ├── flow.rs      the outside of the hair as points, the axis of each, root to tip
    ├── lines.rs     following the outside from parting to tip, and the way in from it
    ├── locks.rs     the watershed from ridges to grooves
    ├── top.rs       skull caps that stand in for hair, and the dome over a missing top
    ├── guides.rs    laying guides along the lines, roots over the scalp, covering what is bare
    ├── hair.rs      one zone of long hair, start to finish
    ├── faces.rs     hair, skin and clothes; the five zones; the scalp each binds to
    ├── short.rs     brows, moustache, stubble and short beards
    ├── tint.rs      a pigment or a dye from a colour
    ├── check.rs     the measures in Quality
    └── fallback.rs  frg-groom's mesh_to_groom
```

## The method · guides are lines on the outside, moved inward
- refers-to: src/lines.rs :: Line, walk, sound; src/guides.rs :: Maker::lay, guides, cover, seat; src/space.rs :: Space::reach_in
- kind: decision
- logged: v0.19.0 · 2027-01-01

The spec proposed one smooth height through the hair's volume and slices along it. This does something else, because the slope of a height cannot follow waves that lie side by side: the best fitting height for a row of S waves is straight, and the waves go. Here each guide is a line followed on the outside of the hair, both ways from a point, so it carries the mesh's own waves and ends where the mesh ends. Depth is then the only thing left to choose: a guide leaves its root on the scalp under the line, rises through the hair over the first part of its length and runs `layer` of the way in from the outside. Roots near the parting lie outermost and roots lower down lie deeper, which is how hair stacks. `inner_fill` scales that depth.

About a third of the guides come from roots spread evenly over the scalp the hair covers. The rest go one at a time through the outside point farthest from every guide so far, and take root under their line wherever the scalp is emptiest. That second rule is what gives every tip and every thin lock a guide, and what keeps roots off one crowded parting.

A line that never passes over growing scalp (the underside of a hem, a lock whose top is hidden under another) is hung from the nearest line already laid, and takes its upper part. One that gets no farther from the roots as it goes runs across the hair and is dropped: round the nape such lines had taken a tenth of the guides and left the skin behind the ears bare. Cutting lines short where they stop getting farther was tried first and cut good locks.

## Direction · the tensor of normals
- refers-to: src/flow.rs :: Shell::new, direct, spread; src/space.rs :: eigen, blur
- kind: decision
- logged: v0.19.0 · 2027-01-01

Hair is grooved across and smooth along, so the axis is the direction in which the normals change least: the smallest eigenvector of the blurred tensor n n', at about 4 mm and 10 mm. It needs no winding and no closed mesh. On strips, recognised by area over open edge, the edges vote too; on a cut shell they must not, since the cut runs across the hair.

An axis has no sign. Hair that has clearly travelled away from the scalp through the hair says which way it runs, neighbours agree as far as their axes do, and the signs relax together, so a change of side falls where the axes are least sure, which is a parting or a smooth cap. A very small pull downward places it when nothing else does. It is small on purpose: hair combed back from the forehead must win against it. When almost no hair has come 1 to 3 cm from the scalp (a crop that lies on the skull everywhere), what it says near the scalp is noise: over an ear, where none grows, the way through the hair points at the ear from all round. Then only the hair that has come that far votes and the pull downward counts more, so a short crop swept back from the forehead is read as falling forward: a limit.

## Missing tops
- refers-to: src/top.rs :: caps, dome
- kind: decision
- logged: v0.19.0 · 2027-01-01

Hair cut for a hat leaves an open shell, sometimes with a smooth cap lying on the skull under it. The cap is a stand-in, not hair: strands on it would step down 2 cm at the cut. So a smooth, low, separate piece is taken out, and the scalp left bare at the top gets a dome whose depth starts at the depth of the hair round it and settles to 6 mm over about 3.5 cm. A bare top with no open edge round it is a bald patch and stays bare. `outline` is measured against the mesh as it was given when it had a cap, and against the filled mesh when it had no top to compare with.

## Zones
- refers-to: src/faces.rs
- kind: decision
- logged: v0.19.0 · 2027-01-01

A bust is known by its face: if the head's nose and cheeks have mesh within 3.5 mm, skin is in the mesh. Then paint decides, and distance from our own head, colour learned from this mesh, grooves, and height vote as log odds, smoothed over the surface with steps that cost more across a crease or a colour change. Hair that touches neither growing scalp nor a face zone is clothes. Face zones switch on only when they cover 30 percent of their own skin within 5.5 mm, so a lock hanging before the jaw is not a beard. Stubble must be darker than the cheeks and no redder, or lips would be stubble.

`zone_scalp` is public because a saved beard groom needs its scalp again: the same head always gives the same triangles.

## The interface first
- refers-to: src/types.rs :: Params, Part, Quality, Regroomed; src/lib.rs :: regroom_with, strands
- kind: decision
- logged: v0.19.0 · 2027-01-01

The public names are the ones the 0.20.0 contract of FormCharacter fixes. `Regroomed::parts` and `quality` are additions: a beard or a brow cannot bind to `Head::scalp`, which has no triangles where no head hair grows, so every zone carries its own scalp; the contract's `groom` stays the head hair. `regroom_with` is `regroom` with a progress and cancel callback, since the crate keeps no clock.

## Not there yet
- kind: todo
- logged: v0.19.0 · 2027-01-01

Braids, buns and tight coils are followed as surfaces, not recognised as plaits or curls. Streaks in a texture are not read for direction. Without colours, brows that stand less than 2 mm off the skin are read as skin; painting them in works. The space, flow and locks are not kept between calls, so a change of `strands` or `clump` costs a full run; a caller can change `groom.followers` at once instead.
