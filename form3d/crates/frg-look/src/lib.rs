//! The look of a character as data and pure functions: the spectral skin pigment model, regional skin modifiers,
//! diffusion profiles and their raster and path-tracer forms, the two-lobe skin specular, skin detail, makeup, the
//! eye material schema with its procedural iris and sclera, and the look records FormShot renders. No I/O.

#![forbid(unsafe_code)]

pub mod pigment;
pub mod spectral;

pub use pigment::{apply_gain, color, gain, reflectance, Compression, Pigment, PigmentColor};
pub use spectral::Spectrum;
