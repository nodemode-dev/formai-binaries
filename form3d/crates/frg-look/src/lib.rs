//! The look of a character as data and pure functions: the spectral skin pigment model, regional skin modifiers,
//! diffusion profiles and their raster and path-tracer forms, the two-lobe skin specular, skin detail, makeup, the
//! eye material schema with its procedural iris and sclera, and the look records FormShot renders. No I/O.

#![forbid(unsafe_code)]
#![allow(clippy::needless_range_loop)]

pub mod detail;
pub mod eye;
pub mod image;
mod linalg;
pub mod makeup;
pub mod noise;
pub mod pigment;
pub mod profile;
pub mod record;
pub mod regions;
pub mod spectral;
pub mod specular;

pub use detail::{extract, tile, PhotoDetail, PhotoParams, SkinTile, TileParams};
pub use image::Image;
pub use linalg::nnls;
pub use pigment::{apply_gain, color, gain, quick_color, reflectance, Compression, Pigment, PigmentColor};
pub use profile::{subsurface_color, CurvatureLut, Lobe, Profile};
pub use record::{LookRecord, OpenPbrEye, OpenPbrSkin, SkinLook, Subsurface};
pub use regions::{Anchor, Anchors, Modifiers, Role, SkinPoint};
pub use spectral::Spectrum;
pub use specular::DualSpecular;
