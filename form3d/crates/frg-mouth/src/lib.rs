//! The mouth of a frg-body head: procedural teeth with a continuous gingival cuff, the exact occlusion contact
//! between the arches, and a tongue fitted between the lingual crown support lines.

#![forbid(unsafe_code)]

mod crown;
mod gum;
mod mesh;
mod occlusion;
mod teeth;
mod tongue;

pub use crown::{fdi, parse_fdi, template, templates, Template, ToothKind};
pub use gum::GumParams;
pub use mesh::Mesh;
pub use occlusion::{close_on_hinge, contact, contact_meshes, hinge, Contact, HingeClosure, Occlusion};
pub use teeth::{upper_curve, ArchForm, Dentition, TeethParams, Tooth, ToothParams};
pub use tongue::{corridor, supports, Support, Tongue, TongueParams};
