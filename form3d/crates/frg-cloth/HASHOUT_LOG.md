# HASHOUT_LOG · frg-cloth

Living context log for `crates/frg-cloth/`. Code comments stay near zero; the reasons, the choices, the sources, the patent record and the todos live here. Newest entry first within each file.

## Org-navi-map

```text
frg-cloth/
├── Cargo.toml
└── src/
    ├── lib.rs        Garment, Body, Settings, Report, Cloth: the public interface and the frame
    ├── fabric.rs     Fabric and the 15 named fabrics
    ├── surface.rs    a triangle surface: boxes refitted each frame, nearest point, signed distance, rays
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

No new search was made. This follows `specs/CLOTH.md`, which reads the records already in form3d and FormFabric. An engineer's reading, not clearance.

- Solver: Baraff and Witkin 1998 (linearised backward Euler on velocities), Choi and Ko 2002 (soft in compression), conjugate gradients. The unknown is the change of velocity. Contact, friction, hold, layers and the grab are spring and damping forces inside that one solve.
- Not XPBD (US 11,270,041): no constraint multiplier and no kept total of constraint forces. `Solver::load` keeps the size of the last contact force of a point for one use, the limit of its friction.
- Not plain position based dynamics (US 7,616,204): no guessed position is corrected by constraints and no velocity is read from a change of position. When the step limit shortens a move, the solved velocity stays and only its part into the surface is taken away.
- Step limit: form A of the spec only, the same in every direction: a move goes on in shares of the gap to the nearest skin, measured again each time. Form B (a plane between each close pair) is not here and FormFabric's `dat.rs` was neither copied nor adapted.
- The simulated sheet is a decimated copy of the garment's own surface. It is no cage around the garment or the body, and maps nothing between a garment and a body (US 11,615,601, US 12,374,067).
- The body pushes the cloth and never feels it (US 11,675,935). No face is hidden because another covers it (US 12,190,427).
- For the owner or counsel before merge, as the spec lists: US 12,216,969 (preconditioned descent with contact), US 10,242,498 (repulsion in garment collision), US 9,754,410 (garment layering, never read).

### the solver, first version
- refers-to: src/solve.rs, src/sheet.rs, src/piece.rs
- kind: feature
- logged: v0.19.0 · 2026-12-31

Written fresh here; from FormFabric come the fabric table (`presets.rs`, measured values and their gaps as noted there) and the lesson that under-solving crumples cloth. `src/bench.rs` is scaffolding for timing and tuning from outside and goes away before release.

### the interface first
- refers-to: src/lib.rs
- kind: decision
- logged: v0.19.0 · 2026-12-31

The whole public interface was put in place first so that the apps can build against it. The solver behind it changes no name or shape.
