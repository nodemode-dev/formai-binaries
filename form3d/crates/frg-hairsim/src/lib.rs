//! Hair dynamics for the Form family: frg-groom guides simulated on the CPU at 1/120 s by a linearised backward
//! Euler step per guide (springs at spans 1, 2 and 4, a rest-target pull rising toward the root, mass ramping in
//! from the hold point, wind, the head's inertial forces), contact with the head and upper-body fields and body
//! capsules inside the same implicit solve, hair-to-hair velocity contact, balance pins and the scripted shake
//! test. No I/O, no wall clock.
#![forbid(unsafe_code)]
#![allow(clippy::needless_range_loop)]

mod band;
mod shake;
mod sim;

pub use shake::Shake;
pub use sim::{Colliders, HeadPose, Params, Report, Sim, DT};
