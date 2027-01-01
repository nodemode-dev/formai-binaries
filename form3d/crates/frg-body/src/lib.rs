//! The parametric body of the Form family: the Momentum Human Rig and the MPFB2 (MakeHuman) base, read from the
//! form3d-bodies data pack, evaluated from shape parameters and a pose, and skinned through frg-drive.

mod blend;
mod eval;
mod pack;
mod pose;
mod shape;
mod sliders;
mod tree;

pub use blend::{Blended, RegionWeights, REGIONS};
pub use eval::{Evaluated, Options, RenderMesh, CORRECTIVES_WARNING};
pub use pack::{digest, Axis, BodyModel, Component, Control, Kind, FORMAT, MAGIC};
pub use pose::{Pose, Preset};
pub use shape::{adult_age_macro, age_macro, age_years, Rest, Shape, ADULT_YEARS};
pub use sliders::{Abduction, Drive, Limit, Row, Side, SliderBody, SliderDef, SliderGroup, SliderTable, SliderValues};
pub use tree::{Closest, Tree};
