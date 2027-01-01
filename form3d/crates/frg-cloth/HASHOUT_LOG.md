# HASHOUT_LOG · frg-cloth

Living context log for `crates/frg-cloth/`. Code comments stay near zero; the reasons, the choices, the sources, the patent record and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
frg-cloth/
├── Cargo.toml
├── examples/
│   └── tube.rs       a tube of cloth on a swaying capsule: speed, points under the skin, stretch, settling, slips
└── src/
    ├── lib.rs        Garment, Body, Settings, Report, Cloth: the public interface and the frame
    ├── fabric.rs     Fabric and the 15 named fabrics
    ├── surface.rs    a triangle surface: boxes refitted each substep, nearest point, signed distance, rays
    ├── sheet.rs      the light copy of a garment's own surface, and how the drawn points ride on it
    ├── piece.rs      one garment while it runs: local frames, drawn points, the last lift off the skin
    ├── solve.rs      the implicit step: springs, bending, contact, layers, folds, step limit
    └── grab.rs       the hand: patch, falloff, top force, slip, pin
```

## form3d 0.19.0

### Patent record
- refers-to: src/solve.rs, src/sheet.rs, src/piece.rs
- kind: decision
- logged: v0.19.0 · 2026-12-31

An engineer's reading of the records that form3d and FormFabric already hold, gathered in `specs/CLOTH.md`. No new search was made, and this is not legal advice or clearance. Statuses are as those records give them.

Kept clear of, and how:

- US 11,270,041 (XPBD, to about 2040): the unknown is a change of velocity, found by one linear solve of forces a substep. No multiplier is computed for a constraint and no total of constraint forces is kept. `Solver::load` keeps the size of the last contact force of a point for one use, the limit of its friction in the next substep.
- US 7,616,204 (plain position based dynamics, to 14 August 2027): no guessed position is corrected by constraints to find the next one, and no velocity is read from a change of position. When the step limit or the last lift moves a point, the solved velocity stays and only its part into the surface is taken away.
- US 10,984,573 (a meeting of a point and a triangle predicted from their moves, then a constraint made from it): contact looks only at the distance and thickness at the present positions of the substep, with the body already placed. A point nearer than its gap is pushed; one that is not is left alone, however fast it comes. No time or place of a meeting is predicted, no pair gets a plane, and there is no Divide and Truncate. The first draft switched contact on from the distance expected at the end of the step; the review found it and it is gone. The force is integrated implicitly, as every spring here is.
- US 11,615,601 and US 12,374,067 (inner and outer cages, feature points that map a garment to a body or layer): the simulated sheet is a decimated copy of the garment's own surface. Nothing encloses the garment or the body, and nothing is mapped from one garment or body to another.
- US 12,190,427 (hiding a garment's faces that another covers): no face is hidden or removed here.
- US 11,675,935 (cloth and flesh that deform each other in one solve): the body is given for each frame, pushes the cloth and never feels it.
- US 11,978,144 (networks that fix garment collisions), US 2021/0118239 (learned garment shapes): nothing here is learned.
- US 9,305,387 (weights from a garment template), US 10,489,956 (joints moved by markers): this crate makes no weights and moves no joints.
- US 10,803,660 (an inflated collision surface hit by a ray from a bone): contact is with the skin's own triangles, by nearest point. The only rays decide whether a doubtful point is inside, and how far a wall lies behind another in the rest pose.
- form3d's law 9 (delta mush, dual quaternions) is not touched: drawn points follow the sheet by a weighted blend of three local frames.

For the owner or counsel before merge, as `CLOTH.md` lists:

- US 12,216,969 (preconditioned descent on an energy with contact constraints): here conjugate gradients with a small block for each point solve one linear system of forces. No energy with contact constraints is stepped down. The subject is near, so it needs a look.
- US 10,242,498 (repulsion forces and impulses in garment collision): contact here is a stiff spring and a damper inside the solve. There are no impulses. The subject is near, so it needs a look.
- US 9,754,410 (garment deformation and layering): found in an earlier search and never read.
- The owner's question about a licence carried by FormFabric's Divide and Truncate: its `dat.rs` was neither copied nor adapted, so it does not arise here.
- Untangling: a garment that starts under the skin leaves by the nearest way out. No intersection curves are used.

### contact on the distance as it is now, and the step limit
- refers-to: src/solve.rs :: Solver::look, run, advance, cut, layers
- kind: decision
- logged: v0.19.0 · 2026-12-31

The body moves first, in 2 to 8 substeps a frame (at most 18 mm for a far limb and 10 mm for skin under the cloth, until eight are used up), and contact then works on the distance between the two as they stand. A cushion, a damper in the last 2.5 mm above the gap, takes the speed out. What is still fast is caught by the step limit of form A, the same in every direction: a point first rides with the skin under it, then goes on by shares of 0.9 of the gap, measured again each time, up to six times.

Two garments in different layers, and folds of one garment when self contact is on, have a step limit too: no point moves more than 0.4 of its distance to the other, measured against the shared motion of the skinned target. It is not a promise that nothing ever crosses. Points are tested against triangles, edges against edges are not, and the two garments are solved one after the other. `layer` puts a crossing right with a force, and the drawn points of the upper garment are lifted over the lower one within 12 mm.

What it changed, on the test clothes: the worst edge of the sheet, in the middle frame of a walk, went from 16 % to about 31 % stretch. The tube's own worst went from 3 % to 6 or 7 %, and from 9 to 13 % at 5,000 points. Settling stayed under a second once the solve was made tighter (`STILL` 1 mm/s). Nothing more came to lie under the skin.

### what "under the skin" means where skin folds into itself
- refers-to: src/surface.rs :: Surface::sure, inside; src/solve.rs :: Solver::meet
- kind: rationale
- logged: v0.19.0 · 2026-12-31

In a deep hip fold the skin passes through itself, and the side of the nearest triangle no longer says what is inside. A point that seems more than 4 mm deep is asked again by counting crossings along three rays, and two must agree. `meet` marks cloth that has another limb near it, by the distance between the two places in the rest pose; only there is the whole skin searched, elsewhere the search walks on from where the point last was. Each sheet point knows its free room, and drawn points inside that room are not searched at all.

### a limb that the animation drives through the cloth
- refers-to: src/solve.rs :: Solver::look, THROUGH
- kind: decision
- logged: v0.19.0 · 2026-12-31

In one test clip the hands go through flared shorts to the hips. Cloth that may not pass an arm can then only ride up to the waist. Where the skinned target itself lies more than 8 mm inside a limb that is not its own, that limb does not push the sheet; the drawn points are still lifted out of it. So the arm shows through a clean opening and the shorts keep their shape.

### the sheet and the drawn mesh
- refers-to: src/sheet.rs :: build; src/piece.rs :: frames, embed, clear
- kind: decision
- logged: v0.19.0 · 2026-12-31

Points joined, both walls and close loose parts linked, farthest-point seeds over the outer wall, four rounds of moving each seed to the middle of its patch, then the triangles where three patches meet. Seeds nearer than 0.45 of the usual distance are dropped, because a tiny edge stretches by hundreds of percent for a millimetre. Parts that lie within 8 mm of a larger one ride on it; a part under 30 mm rides as one piece, so a button does not bend.

Each drawn point blends the local frames of three sheet points and keeps its rest offset. The inner wall is lifted to 0.5 mm off the skin and the outer wall takes the same lift, so the cloth keeps its thickness.

### forces
- refers-to: src/solve.rs, src/fabric.rs
- kind: decision
- logged: v0.19.0 · 2026-12-31

Linearised backward Euler (Baraff and Witkin 1998), springs soft in compression (Choi and Ko 2002), bending from the rest shape turned with the local frame, conjugate gradients. The fabric table is FormFabric's, with the gaps its notes name. Stretch stiffness is capped at 1,200 N/m, because nothing worn is pulled hard enough to show more, and a second, stiffer spring begins at 20 % for knits and 5 % for wovens. Bending has a floor: a sheet with 18 mm edges cannot carry a finer fold.

85 % of the weight is taken off in the rest direction, always, because garments are drawn as they already hang. It used to fade with distance from the target, and cloth that nothing held up then ran away from its own pull home (found by the shell). Cloth is pulled home at 9 rad/s and damped against its target, not against the world, so a fast turn does not leave it behind.

### the hand
- refers-to: src/grab.rs, src/solve.rs :: GRIP, GRIP_MAX
- kind: decision
- logged: v0.19.0 · 2026-12-31

A spring on a soft patch, 40 N at most, less as the cloth there nears its limit. It slips when it is at its top force and 7 cm from the cloth for a quarter of a second, or 15 cm at once.

### measured
- refers-to: examples/tube.rs
- kind: record
- logged: v0.19.0 · 2026-12-31

On one thread of a shared, busy 2.1 GHz server core, so the times are high and uneven.

The example, a tube of 33,000 drawn points on a body of 22,882, 15 s of motion, one pull of 6 cm that holds and one of 1 m that must slip. Times are the span of the medians of several runs:

| Sheet points | ms a step, median | Points under the skin | Worst sheet edge, moving / pulled | Settles after the 6 cm pull | The 1 m pull slips after |
| --- | --- | --- | --- | --- | --- |
| 1,000 | 5 to 9 | 0 | 5.7 % / 56 % | 0.63 s | 0.25 s |
| 2,500 | 10 to 16 | 0 | 6.7 % / 72 % | 0.55 s | 0.25 s |
| 4,965 | 19 to 29 | 0 | 13.2 % / 67 % | 0.83 s | 0.25 s |

A pull of 12 cm slips on the tube, whose cloth has little to give, and holds on the hem of a tee. The worst edge under a pull is over the 50 % that the spec allows a knit.

A dressed character, tee and shorts, 74,000 drawn points, 2,424 sheet points, 120 steps a second or more, checked by a separate program (nearest triangle in f64, with its own ray count for doubtful points) on every twelfth frame:

| Clip | Skinned only, deepest | With cloth, deepest | ms a step, median |
| --- | --- | --- | --- |
| Walk | 25.3 mm | 0.41 mm | 32 |
| Sit down | 25.4 mm | 0.38 mm | 39 |
| Idle | 3.1 mm | 0 | 24 |
| Run | 24.9 mm | 1.4 mm | 40 |
| Cheer | 28.8 mm | 2.1 mm | 27 |
| Dance | 12.4 mm | 9.8 mm, one place beside a hand | 29 |

So 60 steps a second is not reached there on this core with that many drawn points. Most of the time goes into the lift of the drawn mesh: give the cloth a lighter drawn copy, as FormCharacter's shell does.

### what is not there yet
- refers-to: src/lib.rs
- kind: todo
- logged: v0.19.0 · 2026-12-31

- Edge against edge contact, and a check of crossings between garments in `Report`.
- Single edges of the drawn mesh stretch far at seams of loose parts and where a limb passes through, as they do in the skinned mesh.
- A coarse second grid in the solve would save iterations on large sheets.
