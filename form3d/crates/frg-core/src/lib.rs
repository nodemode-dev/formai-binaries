mod anim;
mod doc;
pub mod host;
mod mesh;
mod rig;

pub use anim::{Clip, MorphTrack, ScaleTrack, Track};
pub use doc::{AlphaMode, Bounds, Document, Image, Joint, Material, Node, Skeleton, Units};
pub use mesh::{Mesh, Morph, SkinSet};
pub use rig::{Marker, Rig, Side, Source, Stage, Template, TemplateKind};

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ENGINE_NAME: &str = "formrig";

pub type Mat = [f32; 16];

pub const IDENTITY: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
