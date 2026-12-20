//! The parametric body of the Form family: the Momentum Human Rig and the MPFB2 (MakeHuman) base, read from the
//! form3d-bodies data pack, evaluated from shape parameters and a pose, and skinned through frg-drive.

mod eval;
mod pack;
mod pose;
mod shape;

pub use eval::{Evaluated, Options, RenderMesh};
pub use pack::{Axis, BodyModel, Component, Control, Kind, FORMAT, MAGIC};
pub use pose::{Pose, Preset};
pub use shape::{Rest, Shape};
