//! Face solving on a frg-body head: our landmarks on each base, marker sculpting as a regularised solve over a face
//! shape basis with pinned markers held exactly and depth-only dragging, the radial-kernel precision layer, and
//! fairing of the result; and the face rig: named controls over MHR's expression basis, jaw edits on the neutral
//! face, eye joints and the eye motion channels.

mod controls;
mod eyelids;
mod fair;
mod fairing;
mod head;
mod jaw;
mod linalg;
mod marker;
mod precision;
mod rig;

pub use controls::{capture_schemes, controls, eye_channel_controls, from_capture, mirror_control, opposed_controls, pose, pose_names, Control};
pub use eyelids::{EyeOpening, EyeSeat, BAND_SHRINK, LID_CLEARANCE_MM};
pub use jaw::{JawEdit, JawMotion, JawRig, JAW_LIMITS};
pub use rig::{FaceInput, FaceRig};

pub use fair::fair;
pub use fairing::{FairOptions, Fairing};
pub use head::{basis, landmarks, Basis, Head, Landmark};
pub use linalg::{Cholesky, Lu};
pub use marker::{drag_delta, MarkerSolve, LAMBDA, SPEED};
pub use precision::{
    mask_factor, wendland, Handle, HandleRecord, Precision, PrecisionRecord, HANDLE_MASK_MIN, LENGTH_LIMIT_M, MAX_HANDLES, OFFSET_LIMIT_M, RADIUS_M,
    RADIUS_RANGE_M, RECORD_FORMAT,
};

use frg_body::BodyModel;
use glam::Vec3;

/// A base's face, ready to sculpt: its head, its markers and its shape basis.
#[derive(Debug, Clone)]
pub struct Face {
    pub head: Head,
    pub landmarks: Vec<Landmark>,
    pub basis: Basis,
    pub vertices: usize,
}

impl Face {
    pub fn new(model: &BodyModel) -> Result<Face, String> {
        let head = Head::new(model)?;
        let landmarks = landmarks(model, &head)?;
        let basis = basis(model, &head)?;
        Ok(Face { head, landmarks, basis, vertices: model.vertex_count() })
    }

    /// A fairing operator over this head, built once from the base's default rest mesh and its head mask.
    pub fn fairing(&self, model: &BodyModel, opts: &FairOptions) -> Fairing {
        let rest = model.rest(&frg_body::Shape::default()).positions;
        Fairing::new(&rest, model.triangles(), &self.head.mask, opts)
    }

    /// The marker index by name.
    pub fn marker(&self, name: &str) -> Option<usize> {
        self.landmarks.iter().position(|l| l.name == name)
    }

    /// The rest-space offsets of a face state for `BodyModel::evaluate_with`: the basis at `coefficients` plus an
    /// extra layer (the precision layer's displacement, for example), in model units.
    pub fn offsets(&self, coefficients: &[f32], layer: Option<&[Vec3]>) -> Vec<Vec3> {
        let mut out = self.basis.offsets(coefficients, self.vertices);
        if let Some(extra) = layer {
            for (o, d) in out.iter_mut().zip(extra) {
                *o += *d;
            }
        }
        out
    }
}
