//! Blender Studio's Human Base Meshes (CC0) in form3d: the F3BASE reader for the form3d-basemeshes pack. An index of
//! the entries by category, style and sex; each entry's parts as the authored quad cage or any refined level up to
//! the finest, with texture coordinates, face sets, creases and shape keys; triangulated frg-core meshes and
//! documents; the eyes carried along with a sculpt of the skin; and, on the four sculpting bodies, joint and marker
//! positions that follow the cage as it is sculpted, and in one call the body rigged with frg-rig's humanoid, skinned, and ready for frg-pose.

#![forbid(unsafe_code)]

mod follow;
mod index;
mod joints;
mod mesh;
mod pack;
mod refine;
mod rig;

pub use index::{Category, Entry, Index, Sex, Style};
pub use joints::{JointAt, MarkerAt};
pub use mesh::{triangulate, PolyMesh};
pub use pack::{BaseMesh, Detail, Key, Part, Role, FORMAT, MAGIC};
pub use refine::Refined;
pub use rig::{Rigged, Weights, TEMPLATE};
