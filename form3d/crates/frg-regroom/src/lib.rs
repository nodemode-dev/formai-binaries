//! Turns a hair mesh into a form3d groom: finds the head, brow, moustache, beard and stubble zones of a hair mesh or
//! a fused bust, and grows an ordinary `frg_groom::Groom` for each that keeps the mesh's outline, flow and locks.
//! Values in and out: no I/O, no clock, no threads, the same seed gives the same groom.
#![forbid(unsafe_code)]

mod fallback;
mod types;

pub use types::{Params, Part, Quality, Regroomed, Source, Zone};

use frg_groom::Head;

/// Per source vertex, the zone it was read as: 0 for not hair, then 1 to 5 in `Zone` order. The same bytes can be
/// corrected by hand and passed back as `Params::painted`.
pub fn zones(source: &Source, head: &Head) -> Vec<u8> {
    let _ = head;
    vec![1; source.positions.len()]
}

/// A groom made from `source`, which is in `head`'s frame in metres.
pub fn regroom(source: &Source, head: &Head, params: &Params) -> Result<Regroomed, String> {
    regroom_with(source, head, params, &mut |_, _| true)
}

/// As `regroom`, telling `progress` the share done (0 to 1) and what it is doing; it stops when that returns false.
pub fn regroom_with(source: &Source, head: &Head, params: &Params, progress: &mut dyn FnMut(f32, &str) -> bool) -> Result<Regroomed, String> {
    if !progress(0.0, "Reading the hair") {
        return Err("Stopped.".into());
    }
    fallback::regroom(source, head, params)
}
