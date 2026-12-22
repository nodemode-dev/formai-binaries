# HASHOUT_LOG · frg-measure

The crate's own context log from form3d 0.5.0 on. Earlier entries (0.4.0) are in `form3d/HASHOUT_LOG.md` under `crates/frg-measure`. Newest entry first.

## Table of contents

- girths follow the fat (S-formsculpt-006)
- variables at their limits during the solve
- clippy at the pinned toolchain
- the fat adjustment
- the shoulder height tape
- the macros the solve moves
- what is not there yet

## girths follow the fat (S-formsculpt-006)
- refers-to: src/fat.rs :: Measurer::adjust_fat, GIRTH_SLACK_M
- kind: fix
- logged: v0.17.1 · 2026-12-22

FormSculpt took fat off an MHR body with the waist pinned and its chest grew by 1.2 cm. Root cause: the update is the smallest change that meets the score and the held tapes, and nothing said what the other girths may do; with the waist held, growing the chest is a cheap way to keep it. Now every girth that is not held is a one-sided constraint: the update is solved as before, the girth that goes furthest the wrong way (grows while fat goes, shrinks while it comes) is added as a row that keeps the size it had at the start, and the solve is done again until none is left (at most one round per girth). Lengths, widths and heights are free as before.

Measured on the issue's body (height 190, fullness 60, muscle 50, shoulders 40, waist pinned at 95 cm) and the default one, both bases, score changes of plus and minus 0.2, 0.4 and 0.8: the largest wrong-way change was 2.5 cm on MHR and 1.6 cm on MPFB2 when taking fat away, and is 0.001 and 0.03 cm now; score and held tapes are met as before. The price is visible and right: on the issue's body at -0.4 the hip now loses 4.6 cm where it lost 1.1, because the fat has to come from somewhere the waist pin allows.

Left as it was: adding fat to a body whose fullness is already at the end of its range (MPFB2, the issue's body, +0.2 and more) cannot reach the score, and the clamp then pulls the held tapes off too (waist -0.6 cm at +0.2 and -2.5 at +0.4, the same before this change). Holding variables at their limits inside this update, as `solve` does, would keep the tapes; the score would still fall short.

## variables at their limits during the solve (P-014)
- refers-to: src/solve.rs :: Measurer::solve, BOUND_PASSES
- kind: fix
- logged: v0.15.0 · 2026-12-21

Round 4's replay (unit tape-measures-and-pinned-solve) pinned MHR's chest 25 cm up and waist 20 cm down, both with the same noise: the solve met the chest (residual -0.03 cm) and left the waist 23.4 cm off, unchanged by more polish steps, where an even split costs far less (the reference splits about evenly). Root cause: each Gauss-Newton step was solved with every variable free and only then clamped to the variables' ranges (MHR's identity components to plus or minus 3); with the identity components pressed against their limits by the chest, the clamped step raised the objective at every damping level and was rejected, so the solve stopped at the first stage's answer. Now a step that would carry variables past a limit holds them at that limit and is solved again for the rest (up to four passes, a projected Gauss-Newton with an active set), before the damping test. The same conflict now ends at chest +8.7 cm and waist -7.5 cm (sum of squares 131 against 548 before); the twelve other scenarios give the same residuals as before (each to 0.001 cm), and the fat adjustment, which does not use this loop, is unchanged. A pin that cannot be met is still visible in `Solved::pins` (target, reached, residual). Solver change of a least-squares fit, not a deformer; no patent search needed.

## clippy at the pinned toolchain
- refers-to: src/solve.rs :: Measurer::solve
- kind: fix
- logged: v0.15.0 · 2026-12-21

The integrator ran `cargo clippy -- -D warnings` (Rust 1.99.1, `rust-toolchain.toml`) on every crate 0.15.0 changed. The solve's row type (reading, gradient, target) has a local name, `Row`, for `type_complexity`. No change in behaviour. CI does not run clippy; the release does.

## the fat adjustment
- refers-to: src/fat.rs :: Measurer::fat_axis, fat_score, adjust_fat, mirrored_modes, mirror_map; src/linalg.rs :: cholesky, symmetric_eigen
- kind: decision
- logged: v0.5.0 · 2026-12-21

Spec 1.3: change the fat score while height, shoulder height and neck stay fixed, by a minimum-norm update on mirrored modes corrected against re-measured tapes. Our score is not a Creator semantic weight: it is the `fullness` slider's direction over the solve variables, from form3d-bodies' slider table (`SliderTable::direction`), normalised so one unit is the slider's move from 0 to 100, so the score means the same on both bases. Height is held exactly by pinning it (the pin is exact by construction), so only shoulder height and neck are constraint rows. Mirrored modes: the Creator model's channels are named by side; ours are not (MHR's identity is a global PCA), so the symmetric subspace is computed: each variable's column (the exact surface derivative at the current shape), a vertex mirror map (nearest vertex to the reflected position, a 48-cell grid), the Gram matrix G and the mirrored cross matrix B (symmetrised), and the generalised eigenproblem B u = lambda G u by Cholesky of G and cyclic Jacobi; modes with lambda at least 0.9 are kept. The update is the minimum of the prior metric (sigma of each variable) over those modes meeting the score and the held tapes to first order (inversion lemma, a few constraint rows), clamped to the ranges, then three corrections, each re-measuring the tapes and solving again for the remaining misfit. Measured on both default slider bodies at 1.7 m: a score change of plus or minus 0.5 is met to 1e-7, shoulder height and neck stay within 0.0005 cm, and the free tapes move as fat should (waist +4.2 cm, hip +3.9 cm on MPFB2; waist +5.1, hip +4.1 on MHR). MPFB2 kept 44 of its 52 variables' directions as mirrored modes (the one-sided controls make the rest); MHR all 45.

## the shoulder height tape
- refers-to: data/tapes.json :: shoulder_height
- kind: decision
- logged: v0.5.0 · 2026-12-21

The held tape the fat adjustment needs: a drop from the left acromion anchor to the floor, in the frame group, so a solve pins it with height, shoulders and inseam. It adds one reading to `measure`; existing tapes and their order before it are unchanged, the neck and later tapes move down one place in the list.

## the macros the solve moves
- refers-to: src/solve.rs :: variables
- kind: decision
- logged: v0.5.0 · 2026-12-21

Ranges come from `BodyModel::macro_range`, so the age never goes below 18 years. With form3d-bodies 0.3.0 MPFB2 has four more macro axes (height, proportions, cup size, firmness), and the solve moves them like the first four (frame stage, sigma 0.35); at their default 0.5 they add nothing, so a 0.4.0 fit's starting point is unchanged.

## what is not there yet
- refers-to: crates/frg-measure
- kind: todo
- logged: v0.5.0 · 2026-12-21

A fat score for a body that has no slider table (an app can build a `FatAxis` by hand), and the semantic tape kind of spec 1.3 as a general tape (the fat score is the one semantic measure so far).
