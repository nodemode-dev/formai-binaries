//! The Form family's real-time 3D viewport: wgpu from Rust, onto a native window surface or an offscreen RGBA frame.

mod bytes;
mod camera;
mod color;
mod device;
mod hair;
mod look;
mod mesh;
mod pick;
mod render;
mod ribbon;
mod scene;
mod studio;
mod style;
mod surface;

pub use camera::{Camera, CameraMode, Ray};
pub use color::Rgb;
pub use device::{block_on, AdapterSummary, Gpu, GpuOptions};
pub use look::{skin_vertices, EyeShading, Image, MapShading, Shading, SkinShading, ToonShading};
pub use mesh::{Bounds, MeshData};
pub use pick::Pick;
pub use render::{Frame, Viewport, ViewportOptions};
pub use ribbon::Fibres;
pub use scene::{Material, Object, ObjectId, Scene, SkinBinding, SkinMethod, Strands, StrandsId};
pub use studio::{AreaLight, AreaShape, Flag, StudioLights, MAX_AREA_LIGHTS, MAX_FLAGS};
pub use style::{Light, Studio, Style};
pub use surface::WindowSurface;
pub use wgpu;
pub use wgpu::rwh as raw_window_handle;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NoAdapter(String),
    Device(String),
    Surface(String),
    Readback(String),
    Scene(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoAdapter(m) => write!(f, "no usable graphics adapter: {m}"),
            Error::Device(m) => write!(f, "the graphics device could not be opened: {m}"),
            Error::Surface(m) => write!(f, "the window surface failed: {m}"),
            Error::Readback(m) => write!(f, "the frame could not be read back: {m}"),
            Error::Scene(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
