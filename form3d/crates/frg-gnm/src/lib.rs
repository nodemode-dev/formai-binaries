//! Google's GNM Head (Apache-2.0) in form3d: the F3GNM reader for the form3d-gnm pack, the evaluation of identity,
//! expression, joint rotations and translation exactly as GNM's reference does, mesh components, vertex groups,
//! UDIM tiles, landmarks, mirror indices, the OpenXR-named expressions and the conversion to the full head, the
//! semantic samplers, the face for frg-facesolve's marker sculpting and precision layer, the face rig over the
//! named controls, and a GNM head joined onto an MHR or MPFB2 body's neck.

#![forbid(unsafe_code)]

mod adult;
mod attach;
mod eval;
mod face;
mod geom;
mod mesh;
mod mouth;
mod openxr;
mod pack;
mod sampler;

pub use adult::{AdultLayer, AdultMeasure, AdultScore, ADULT_MEASURES, ADULT_MEASURE_LIMIT, ADULT_SCORE_LIMIT, ADULT_SKIN_LIMIT};
pub use attach::{AttachOptions, GnmHead, Joined, Source, PART_BODY, PART_SKIN, SCALE_RANGE};
pub use eval::{axis_angle, Evaluated, Params};
pub use face::{control_openxr, unmapped_controls, GnmFace, GnmRig, IDENTITY_LIMIT, MASK_BAND_M, MASK_START_M};
pub use geom::{boundary_loops, neck_plane};
pub use mesh::{RenderMesh, GROUP_THRESHOLD, UDIM_TILES};
pub use mouth::{GnmMouth, GnmPart, TeethSource};
pub use openxr::{OpenXrToHead, OPENXR_GROUPS, OPENXR_LAMBDA};
pub use pack::{Component, Decoder, GnmModel, Layer, Rows, FORMAT, MAGIC};
pub use sampler::{ExpressionSampler, IdentitySampler, Normal, ETHNICITIES, EXPRESSIONS, GENDERS};
