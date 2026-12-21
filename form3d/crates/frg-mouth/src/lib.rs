//! The mouth of a frg-body head: procedural teeth with a continuous gingival cuff and the exact occlusion contact
//! between the arches.

#![forbid(unsafe_code)]

mod crown;
mod gum;
mod mesh;
mod occlusion;
mod teeth;

pub use crown::{fdi, parse_fdi, template, templates, Template, ToothKind};
pub use gum::GumParams;
pub use mesh::Mesh;
pub use occlusion::{close_on_hinge, contact, contact_meshes, hinge, Contact, HingeClosure, Occlusion};
pub use teeth::{upper_curve, ArchForm, Dentition, TeethParams, Tooth, ToothParams};
