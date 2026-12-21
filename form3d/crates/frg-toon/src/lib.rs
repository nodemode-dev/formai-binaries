//! Stylised (toon) characters: the illustrated head generator (surface sections in head heights, eye apertures, a
//! painted mouth). No I/O.

#![forbid(unsafe_code)]
#![allow(clippy::needless_range_loop)]

pub mod head;

pub use head::{generate, EyeParams, HeadParams, MouthParams, NoseParams, Paint, Region, Surface, ToonEye, ToonHead, ToonMesh};
