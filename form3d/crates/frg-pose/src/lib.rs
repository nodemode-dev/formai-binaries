//! Posing for the Form family's bodies: stances as named templates, per-joint Euler deltas, mirroring, two-link limb
//! IK with bend-plane transport, hip, chest and head drags, the two-leg floor and seat solves, joint limits, and pose
//! libraries (full, hand, face, eye and mouth poses) read from the form3d-poses pack.
#![forbid(unsafe_code)]

mod ik;
mod library;
mod limits;
mod mirror;
mod skeleton;
mod solve;
mod stance;

pub use ik::{clamp_reach, two_link, Reach, ViewPlane};
pub use library::{Category, Credit, FacePose, Hands, LibraryPose, PoseLibrary, PoseSource, PoseTarget, SourceFace, SourceJoint, SourcePose, SourceRoot, LIBRARY_FORMAT, LIBRARY_STANCE};
pub use limits::{from_degrees, to_degrees, to_degrees_near, Follower, Kind, Limits, Range, BASE_MESHES};
pub use mirror::{mirror_delta, mirror_edit, reflect, Mirror};
pub use skeleton::{Abduction, Bone, Frame, Limb, Skeleton, ROLES};
pub use solve::{evaluate, evaluate_layered, PoseState, Posed, Solved, StanceRef, FORMAT};
pub use stance::{apply as apply_stance, EndValues, Ground, Library, LimbValues, Posture, SideValues, Stance, Values};
