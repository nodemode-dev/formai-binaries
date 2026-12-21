use glam::{Vec3, Vec4};

use crate::color::Rgb;

/// The most area lights and flags a frame carries.
pub const MAX_AREA_LIGHTS: usize = 4;
pub const MAX_FLAGS: usize = 4;

/// The shape of an area light: a rectangular softbox (width and height in metres) or a round key disk (radius).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AreaShape {
    Softbox { width: f32, height: f32 },
    Disk { radius: f32 },
}

/// An area light in the world: its centre, the point it aims at (its face turns toward it), its colour and its
/// radiance scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaLight {
    pub shape: AreaShape,
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub color: Rgb,
    pub intensity: f32,
}

/// A flag: a black rectangle (width and height in metres) at `position`, facing `target`, that blocks the area
/// lights behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flag {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub width: f32,
    pub height: f32,
}

/// A photographic light setup previewed in the viewport: up to four area lights and four flags in world space, and
/// whether the style's three-light rig stays on beside them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StudioLights {
    pub lights: Vec<AreaLight>,
    pub flags: Vec<Flag>,
    pub keep_rig: bool,
}

/// The frame of a rectangle facing `target` from `position`: its unit right and up axes (up kept near world up).
fn axes(position: Vec3, target: Vec3) -> (Vec3, Vec3, Vec3) {
    let n = (target - position).try_normalize().unwrap_or(Vec3::NEG_Z);
    let helper = if n.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
    let u = helper.cross(n).try_normalize().unwrap_or(Vec3::X);
    let v = n.cross(u);
    (u, v, n)
}

impl StudioLights {
    /// The rows the frame uniform carries: four per light (centre and shape kind, right axis and half width, up axis
    /// and half height, radiance), three per flag (centre, right axis and half width, up axis and half height).
    pub(crate) fn rows(&self) -> (Vec<Vec4>, Vec<Vec4>) {
        let mut lights = Vec::with_capacity(MAX_AREA_LIGHTS * 4);
        for l in self.lights.iter().take(MAX_AREA_LIGHTS) {
            let (u, v, _) = axes(Vec3::from(l.position), Vec3::from(l.target));
            let (kind, hw, hh) = match l.shape {
                AreaShape::Softbox { width, height } => (0.0, width * 0.5, height * 0.5),
                AreaShape::Disk { radius } => (1.0, radius, radius),
            };
            let c = l.color.scaled(l.intensity);
            lights.push(Vec3::from(l.position).extend(kind));
            lights.push(u.extend(hw.max(1e-4)));
            lights.push(v.extend(hh.max(1e-4)));
            lights.push(Vec4::new(c[0], c[1], c[2], 1.0));
        }
        let mut flags = Vec::with_capacity(MAX_FLAGS * 3);
        for f in self.flags.iter().take(MAX_FLAGS) {
            let (u, v, _) = axes(Vec3::from(f.position), Vec3::from(f.target));
            flags.push(Vec3::from(f.position).extend(1.0));
            flags.push(u.extend(f.width.max(0.0) * 0.5));
            flags.push(v.extend(f.height.max(0.0) * 0.5));
        }
        (lights, flags)
    }
}
