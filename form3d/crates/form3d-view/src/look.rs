use std::sync::Arc;

use frg_look::makeup::{composite, vertex_masks, FaceFrame, Surface as MakeupSurface};
use frg_look::{apply_gain, gain, quick_color, Anchors, CurvatureLut, LookRecord, SkinLook};

use crate::color::Rgb;

/// An 8-bit image for the GPU, rows top to bottom, RGBA.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// The colour channels are sRGB-encoded (decoded on sampling); false for data such as a lookup table.
    pub srgb: bool,
}

/// How an object is shaded. `Standard` is the physically based studio look; the others are previews of frg-look's
/// skin and eye, frg-toon's stylised look, and a tiled material from its maps.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Shading {
    #[default]
    Standard,
    Skin(SkinShading),
    Eye(EyeShading),
    Toon(ToonShading),
    Maps(MapShading),
}

/// A tiled material from pictures, under the standard look: the colour map times the object's own colour, and one
/// packed map with the tangent-space normal's x and y (0.5 is flat, +y toward the top row) in red and green, the
/// roughness in blue and the metalness in alpha. The pictures are projected from three sides in the object's rest
/// frame, so the mesh needs no texture coordinates and the pattern stays on the surface as it is posed.
#[derive(Clone, Debug, PartialEq)]
pub struct MapShading {
    pub color: Arc<Image>,
    pub surface: Arc<Image>,
    /// Metres one tile spans across and up.
    pub size: [f32; 2],
    /// The strength of the normal map: 1 as drawn, 0 flat.
    pub relief: f32,
    /// The reflectance of what is not metal (0.5 is 4 percent).
    pub reflectance: f32,
    /// Per vertex: the rest position in metres (the fourth value is unused).
    pub rest: Arc<Vec<[f32; 4]>>,
    /// Per vertex: the shares of the projections along x and y; the one along z has what is left.
    pub shares: Arc<Vec<[f32; 2]>>,
}

impl MapShading {
    /// The rest frame of a mesh whose rest positions and normals are given, as `rest` and `shares`.
    pub fn frame(positions: &[[f32; 3]], normals: &[[f32; 3]]) -> (Vec<[f32; 4]>, Vec<[f32; 2]>) {
        let rest = positions.iter().map(|p| [p[0], p[1], p[2], 0.0]).collect();
        let shares = normals
            .iter()
            .map(|n| {
                let w = n.map(|v| v.abs().powi(6));
                let sum = w[0] + w[1] + w[2];
                if sum > 1e-12 { [w[0] / sum, w[1] / sum] } else { [0.0, 0.0] }
            })
            .collect();
        (rest, shares)
    }
}

/// Skin: frg-look's pre-integrated curvature lookup (the signed change from Lambert by normal-light angle and
/// curvature, stored biased in 8 bits) and its two specular lobes under one Fresnel, with per-vertex oil, wetness,
/// fuzz and shimmer from the regional modifiers and makeup (`skin_vertices`).
#[derive(Clone, Debug, PartialEq)]
pub struct SkinShading {
    pub lut: Arc<Image>,
    /// The lookup's curvature range (1/mm at the bottom row) and the delta range its bytes encode.
    pub curvature_max: f32,
    pub lut_range: f32,
    pub ior: f32,
    pub broad_roughness: f32,
    pub oil_roughness: f32,
    pub oil_weight: f32,
    /// Per vertex: oil, wetness, fuzz, shimmer (0 to 1); None is none.
    pub params: Option<Arc<Vec<[f32; 4]>>>,
}

impl SkinShading {
    /// The shading of a skin look: its profile's curvature lookup (64 by 32, curvature up to 1.5 per mm) and its
    /// specular lobes.
    pub fn from_look(skin: &SkinLook) -> SkinShading {
        let lut = CurvatureLut::bake(&skin.profile(), 64, 32, 1.5);
        let range = lut.largest().max(1e-3);
        let rgba = lut.biased(range).iter().flat_map(|c| [enc(c[0]), enc(c[1]), enc(c[2]), 255]).collect();
        let s = skin.specular.clamped();
        SkinShading {
            lut: Arc::new(Image { width: lut.width as u32, height: lut.height as u32, rgba, srgb: false }),
            curvature_max: lut.curvature_max,
            lut_range: range,
            ior: s.ior,
            broad_roughness: s.broad_roughness,
            oil_roughness: s.oil_roughness,
            oil_weight: s.oil_weight,
            params: None,
        }
    }
}

fn enc(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Per-vertex skin for a preview: the albedo (linear RGBA, for `Scene::set_colors`) of the look's pigment changed by
/// its regional modifiers at the anchors the app gives, then its makeup layers projected through `face` (frg-look's
/// face frame and the record's chart), and the oil, wetness, fuzz and shimmer for `SkinShading::params`.
pub fn skin_vertices(look: &LookRecord, anchors: &Anchors, face: Option<&FaceFrame>, positions: &[[f32; 3]], normals: &[[f32; 3]]) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let skin = &look.skin;
    let base = skin.base_color();
    let points = frg_look::regions::evaluate_all(&skin.pigment, &skin.modifiers, anchors, positions, normals);
    let masks = match face {
        Some(f) if !look.makeup.is_empty() => vertex_masks(&look.makeup, f, positions, normals),
        _ => Vec::new(),
    };
    let spec = skin.specular.clamped();
    let mut colours = Vec::with_capacity(positions.len());
    let mut params = Vec::with_capacity(positions.len());
    let mut last: Option<(frg_look::Pigment, [f32; 3])> = None;
    for (v, p) in points.iter().enumerate() {
        let albedo = match last {
            Some((pg, a)) if pg == p.pigment => a,
            _ => {
                let a = if p.pigment == skin.pigment {
                    base
                } else {
                    match skin.albedo {
                        Some(al) => apply_gain(al, gain(&p.pigment, &skin.reference, &skin.compression)),
                        None => quick_color(&p.pigment).linear_srgb.map(|c| c.clamp(0.0, 1.0)),
                    }
                };
                last = Some((p.pigment, a));
                a
            }
        };
        let mut s = MakeupSurface { albedo, roughness: spec.broad_roughness, oil: p.oil, shimmer: 0.0 };
        if !masks.is_empty() {
            let layers: Vec<(&frg_look::makeup::Layer, f32)> = look.makeup.iter().zip(&masks).map(|(l, m)| (l, m[v])).collect();
            s = composite(s, &layers);
        }
        colours.push([s.albedo[0], s.albedo[1], s.albedo[2], 1.0]);
        params.push([s.oil.clamp(0.0, 1.0), p.wetness.clamp(0.0, 1.0), p.fuzz.clamp(0.0, 1.0), s.shimmer.clamp(0.0, 1.0)]);
    }
    (colours, params)
}

/// An eye: frg-look's eye texture on the eyeball, read from the eyeball's own frame (centre at the object's
/// origin, looking along its +Z, the texture's u along +X and v down along -Y, radius 0.5 of the texture at 90
/// degrees off axis), so the mesh needs no texture coordinates. The cornea is a shell computed in the shader: a
/// view ray inside the limbus refracts at the cornea (one interface of index `cornea_ior`) and reads the iris where
/// it meets a plane recessed `iris_depth` (in eye radii) behind the limbus.
#[derive(Clone, Debug, PartialEq)]
pub struct EyeShading {
    pub texture: Arc<Image>,
    pub radius: f32,
    pub limbus: f32,
    pub cornea_ior: f32,
    pub iris_depth: f32,
    pub cornea_bulge: f32,
}

impl EyeShading {
    /// The eye of a look record: its eye texture at `size` pixels and the cornea size as the limbus; `radius` is
    /// the eyeball's in metres.
    pub fn from_look(look: &LookRecord, size: usize, radius: f32) -> EyeShading {
        let e = look.eyes.clamped();
        let size = size.clamp(32, 2048);
        let bands = frg_look::eye::IrisBands::new(e.seed, e.iris.pattern, (size / 2).max(64), (size / 8).max(16));
        let atlas = frg_look::eye::iris_atlas(&bands, &e.iris);
        let img = frg_look::eye::eye_texture(&e, &atlas, size);
        let rgba = img.data.chunks(img.channels).flat_map(|px| [srgb(px[0]), srgb(px[1]), srgb(px[2]), 255]).collect();
        EyeShading { texture: Arc::new(Image { width: img.width as u32, height: img.height as u32, rgba, srgb: true }), radius, limbus: e.cornea.size, cornea_ior: look.openpbr_eye().cornea_ior, iris_depth: 0.1, cornea_bulge: 0.08 }
    }
}

fn srgb(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// The stylised look: the key light's Lambert term cut into `bands` flat steps (the material's base colour lit,
/// `shadow` in the darkest), a rim light, and outlines from frg-toon (silhouettes and creases sharper than
/// `crease_deg`) drawn `outline_px` wide in `outline` colour; no outline when the width is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToonShading {
    pub bands: u32,
    pub shadow: Rgb,
    pub rim: f32,
    pub outline: Rgb,
    pub outline_px: f32,
    pub crease_deg: f32,
}

impl Default for ToonShading {
    fn default() -> Self {
        ToonShading { bands: 3, shadow: Rgb::bytes(120, 96, 120), rim: 0.35, outline: Rgb::bytes(30, 24, 32), outline_px: 2.0, crease_deg: 70.0 }
    }
}
