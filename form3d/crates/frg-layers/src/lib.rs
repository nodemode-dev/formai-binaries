//! Edit layers on a frg-body body, all in bind space so they survive posing and re-shaping: proportions,
//! contours, arm sections, shin relief, back surface, foot profile, breasts and glutes, stacked in a fixed order
//! into rest-space offsets for `BodyModel::evaluate_with`; and crease clearance at the inner thighs and armpits
//! for a pose. Every layer serialises to versioned bytes.

#![forbid(unsafe_code)]

mod body;
mod contour;
mod crease;
mod patch;
mod proportions;
mod record;
mod relief;
mod segment;
mod stack;
mod util;

pub use contour::{profile, Contour, Facing, MAX_SAMPLES, OFFSET_MM, STEP_MM};
pub use crease::{Clearance, Contact, Crease, Pair};
pub use patch::{Breasts, Glutes, Patch};
pub use proportions::{Landmark, Proportions, Scale};
pub use record::{header, name, Record, FORMAT, MAGIC};
pub use relief::{ArmSection, ArmSide, BackSurface, Foot, FootProfile, Section, Shin, ShinRelief};
pub use segment::{Axis, Segment, Segments, SEGMENTS};
pub use stack::{Applied, LayerKind, Layered, Layers, ORDER};
