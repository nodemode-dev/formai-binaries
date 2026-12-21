//! Hair grooming for the Form family: guides bound to a scalp, followers made from them, every grooming edit as a
//! replayable record, hairstyle recipes that grow on any MHR or MPFB2 head, mesh-to-groom from hair cards or a
//! blockout, brows as strand ribbons, lashes as cards with coverage maps, and the `.fgroom` file. Bytes in,
//! values out: no I/O, deterministic from seeds.
#![forbid(unsafe_code)]

mod brow;
mod curve;
mod edit;
mod fibre;
mod field;
mod file;
mod groom;
mod head;
mod lash;
mod mesh;
mod pigment;
mod recipe;
mod rng;
mod scalp;

/// Stations per guide.
pub const SAMPLES: usize = 24;
/// The most guides a groom holds.
pub const MAX_GUIDES: usize = 480;

pub use brow::{BrowStyle, Brows, Frontal, Ribbons};
pub use curve::{arc_lengths, frames, resample, smooth_resample, soften, spline, truncate, Frame};
pub use edit::{apply, refit, replay, root_length_trace, scissors, sculpt, snapshot, Context, Edit, Fit, GroupMode, PartMode, Station, ROOT_LENGTH_LIMIT_MM, UNIT_M};
pub use fibre::{fibres, FibreOptions, Fibres, MAX_CHILDREN};
pub use field::{Capsule, Field};
pub use file::{GroomFile, Kind, FORMAT, MAGIC};
pub use groom::{Brush, Curl, Followers, Groom, Guide, LockGroup, Section, Selection, Side, Sweep, Tint, View, Zone, WIDTH};
pub use head::{chart_centre, hairline_density, Anchors, Head};
pub use lash::{lids, LashStyle, Lashes, Lids};
pub use mesh::{mesh_to_groom, Converted, MeshOptions, PartKind, Parting};
pub use pigment::{Pigment, GREY};
pub use recipe::{Flow, Fringe, Hem, Lengths, Part, Recipe, Texture, Updo};
pub use rng::{hash, Rng};
pub use scalp::{closest_on_triangle, rigid_fit, vertex_normals, Binding, Scalp};
