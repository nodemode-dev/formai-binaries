//! Soft tissue for form3d bodies: body tissue as two layers of prism tetrahedra moved by implicit Euler on a
//! rest-stable Neo-Hookean energy without an origin barrier, and facial tissue as a two-layer cage between the skin
//! and a registered skull atlas with small-strain linear elasticity, tension-only muscle cables and a reduced
//! quasi-static brow model. Bytes and values in and out; no I/O.

#![forbid(unsafe_code)]

mod atlas;
mod body;
mod brow;
mod face;
mod fem;
mod prism;
mod register;
mod sparse;

pub use atlas::{AtlasLandmark, Bone, CableDef, SkullAtlas, FORMAT, MAGIC};
pub use body::{region, Region, SoftTissue, Step, TissueSpec, REGIONS};
pub use brow::{BrowModel, BrowSolved};
pub use face::{Cable, CageSpec, Embedded, FaceTissue, JawCount, Solved};
pub use fem::{cofactor, neo_hookean, Element, Material};
pub use prism::{normals, Layers, DEEP, MID, SKIN};
pub use register::{register, similarity, similarity_checked, Pair, Registration, SCALE_RANGE};
