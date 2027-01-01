# HASHOUT_LOG · frg-regroom

Living context log for `crates/frg-regroom/`. Code comments stay near zero; the reasons, the choices, the sources and the todos live here, anchored to the file and symbol. Newest entry first.

## src/types.rs, src/lib.rs · the interface first
- refers-to: Params, Part, Quality, Regroomed, regroom_with, fallback
- kind: decision
- logged: v0.19.0 · 2027-01-01

The public names are the ones the 0.20.0 contract of FormCharacter fixes. `Regroomed::parts` and `quality` are additions: a beard or a brow cannot bind to `Head::scalp`, which has no triangles where no head hair grows, so every zone carries its own scalp; the contract's `groom` stays the head hair. `regroom_with` is `regroom` with a progress and cancel callback, since the crate keeps no clock. Until the volume method lands, `regroom` is frg-groom's `mesh_to_groom` with the strand count asked for.
