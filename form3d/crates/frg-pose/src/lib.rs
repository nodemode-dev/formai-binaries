//! Posing for the Form family's bodies: stances as named templates, per-joint Euler deltas, mirroring, two-link limb
//! IK with bend-plane transport, hip, chest and head drags, the two-leg floor and seat solves, and joint limits.
#![forbid(unsafe_code)]

mod ik;
mod limits;
mod mirror;
mod skeleton;
mod solve;
mod stance;

pub use ik::{clamp_reach, two_link, Reach, ViewPlane};
pub use limits::{from_degrees, to_degrees, to_degrees_near, Follower, Kind, Limits, Range};
pub use mirror::{mirror_delta, mirror_edit, reflect, Mirror};
pub use skeleton::{Abduction, Bone, Frame, Limb, Skeleton, ROLES};
pub use solve::{evaluate, evaluate_layered, PoseState, Posed, Solved, StanceRef, FORMAT};
pub use stance::{apply as apply_stance, EndValues, Ground, Library, LimbValues, Posture, SideValues, Stance, Values};
