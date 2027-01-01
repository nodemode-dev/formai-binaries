# HASHOUT_LOG · frg-cloth

Living context log for `crates/frg-cloth/`. Code comments stay near zero; the reasons, the choices, the sources, the patent record and the todos live here. Newest entry first within each file.

## form3d 0.19.0

### the interface first
- refers-to: src/lib.rs
- kind: decision
- logged: v0.19.0 · 2026-12-31

The whole public interface is in place so that the apps can build against it. In this first version the cloth follows its skinned target, a grab moves its patch by the drag, and drawn points are lifted out of the skin. The solver comes next and changes no name or shape.
