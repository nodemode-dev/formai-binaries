//! Motion for the Form family's bodies: a clip format of our own (F3CLIP), sampling at any time, name maps (F3MAP)
//! and a library index (F3MIDX); retargeting onto frg-pose skeletons by joint name with chains matched by length
//! fraction and root travel scaled by pelvis height, then a position-based full-body IK and a stance pass that
//! keeps planted feet on the floor; aim goals without Euler singularities; loop crossfades; a seeded idle; and the
//! retargeting of a pose library's neutral poses onto any skeleton with a name map.
#![forbid(unsafe_code)]

mod clip;
mod codec;
mod idle;
mod ik;
mod index;
mod loops;
mod map;
mod poses;
mod retarget;

pub use clip::{Clip, ClipPose, ClipSkeleton, Moves, Playback, RootMotion, Track, FORMAT as CLIP_FORMAT};
pub use idle::{idle, IdleOptions};
pub use ik::{aim, solve_body, stance, yaw_pitch, Aim, BodyIk, Effector, Stance};
pub use index::{Entry, Index, Performer, FORMAT as INDEX_FORMAT};
pub use loops::crossfade;
pub use map::{NameMap, FORMAT as MAP_FORMAT, SLOTS};
pub use poses::{bake_poses, BakedPose};
pub use retarget::{clip_skeleton, retarget, retarget_planted, solved, Contacts, Options, Report, Retargeted};
