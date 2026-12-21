//! Stylised (toon) characters: the illustrated head generator (surface sections in head heights, eye apertures, a
//! painted mouth) and outline extraction (silhouette, crease, boundary and border edges) for any mesh. No I/O.

#![forbid(unsafe_code)]
#![allow(clippy::needless_range_loop)]

pub mod head;
pub mod outline;

pub use head::{generate, EyeParams, HeadParams, MouthParams, NoseParams, Paint, Region, Surface, ToonEye, ToonHead, ToonMesh};
pub use outline::{chain, inverted_hull, lift, EdgeKind, Line, OutlineParams, Topology, View};
