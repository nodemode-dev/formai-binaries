//! Tape measures over a frg-body body (girths by plane sections, lengths along surface points, heights) and the
//! staged regularised least-squares solve that fits the body's shape to pinned measurements, with exact Jacobians
//! and the height pinned exactly.

mod cut;
mod fat;
mod linalg;
mod solve;
mod tape;

pub use fat::{FatAdjusted, FatAxis, FatOptions};
pub use linalg::cholesky_solve;
pub use solve::{Measurer, Reading, SolveOptions, Solved, Stage, VarKind, Variable};
pub use tape::{default_names, polyline, resolve, resolve_from, Group, Kind, Sample, Tape};
