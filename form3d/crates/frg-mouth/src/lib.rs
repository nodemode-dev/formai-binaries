//! The mouth of a frg-body head: procedural teeth with a continuous gingival cuff, the exact occlusion contact
//! between the arches, per-vertex crown shadow and tints, a tongue fitted between the lingual crown support lines,
//! the lip strips (height, pigment, roughness, wetness) with a lip contour fitted from a traced outline, and the
//! placement that makes the teeth and tongue ride the head and jaw of the MHR and MPFB2 bodies.

#![forbid(unsafe_code)]

mod bvh;
mod contour;
mod crown;
mod follow;
mod gnm;
mod gum;
mod lips;
mod mesh;
mod occlusion;
mod opening;
mod place;
mod rng;
mod shadow;
mod teeth;
mod tint;
mod tongue;

pub use contour::{LipContour, LipFit, LipTrace};
pub use crown::{fdi, parse_fdi, template, templates, Template, ToothKind};
pub use follow::ArchMotion;
pub use gnm::{GnmMouth, GnmPart, TeethSource};
pub use gum::GumParams;
pub use lips::{lip_maps, LipMaps, LipParams, Strip};
pub use mesh::Mesh;
pub use occlusion::{close_on_hinge, contact, contact_meshes, hinge, Contact, HingeClosure, Occlusion};
pub use opening::{MouthOpening, OpenMouth, BAG_DEPTH_MM, BAG_HALF_HEIGHT_MM, BAG_RINGS};
pub use place::{Jaw, Placement, PlacementParams, SEAT_LIMIT_MM, SKIN_CLEARANCE_MM};
pub use rng::Rng;
pub use shadow::{shadow, ShadowParams};
pub use teeth::{upper_curve, ArchForm, Dentition, TeethParams, Tooth, ToothParams};
pub use tint::{tints, tongue_tint, GumLook, TeethLook, Tints, TongueLook};
pub use tongue::{corridor, supports, Support, Tongue, TongueParams};
