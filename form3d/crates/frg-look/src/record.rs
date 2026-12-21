use serde::{Deserialize, Serialize};

use crate::eye::EyeLook;
use crate::makeup::{FaceChart, Layer};
use crate::pigment::{apply_gain, color, gain, Compression, Pigment};
use crate::profile::Profile;
use crate::regions::Modifiers;
use crate::specular::DualSpecular;
use crate::detail::TileParams;

/// The look record's format number; `from_bytes` refuses a newer one.
pub const FORMAT: u32 = 1;
pub const MAGIC: &[u8; 6] = b"F3LOOK";

pub const SUBSURFACE_SCALE: (f32, f32) = (0.0, 5.0);
pub const PENETRATION_MM: (f32, f32) = (0.5, 10.0);
pub const THICKNESS_CAP_MM: f32 = 32.0;

/// How the skin scatters light under the surface: the profile's global scale (0 to 5) and per-channel spread, and
/// the thin-region transmission for a raster preview (penetration depth, forward scatter, the thickness cap).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Subsurface {
    pub scale: f32,
    pub spread: [f32; 3],
    pub penetration_mm: f32,
    pub forward_scatter: f32,
    pub thickness_cap_mm: f32,
}

impl Default for Subsurface {
    fn default() -> Self {
        Subsurface { scale: 1.0, spread: [1.0, 1.0, 1.0], penetration_mm: 3.0, forward_scatter: 0.3, thickness_cap_mm: THICKNESS_CAP_MM }
    }
}

impl Subsurface {
    /// Light let through a region of `thickness_mm` (capped), per channel, by exponential attenuation over the
    /// penetration depth scaled by the channel's spread.
    pub fn transmittance(&self, thickness_mm: f32) -> [f32; 3] {
        let t = thickness_mm.clamp(0.0, self.thickness_cap_mm);
        let p = self.penetration_mm.clamp(PENETRATION_MM.0, PENETRATION_MM.1);
        self.spread.map(|s| (-t / (p * s.max(0.05))).exp())
    }
}

/// Everything about the skin: its pigment (and the reference pigment an authored albedo was made at), the regional
/// modifiers, the specular, the subsurface and the detail sample.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SkinLook {
    pub pigment: Pigment,
    pub reference: Pigment,
    pub albedo: Option<[f32; 3]>,
    pub compression: Compression,
    pub modifiers: Modifiers,
    pub specular: DualSpecular,
    pub subsurface: Subsurface,
    pub detail: TileParams,
    pub detail_tile: Option<String>,
}

impl SkinLook {
    /// The base colour (linear sRGB): the authored albedo carried by the pigment gain, or the pigment colour itself.
    pub fn base_color(&self) -> [f32; 3] {
        match self.albedo {
            Some(a) => apply_gain(a, gain(&self.pigment, &self.reference, &self.compression)),
            None => color(&self.pigment).linear_srgb.map(|v| v.clamp(0.0, 1.0)),
        }
    }

    pub fn profile(&self) -> Profile {
        Profile::skin(&self.pigment).scaled(self.subsurface.spread, self.subsurface.scale.clamp(SUBSURFACE_SCALE.0, SUBSURFACE_SCALE.1))
    }
}

/// A character's whole look, for FormShot to render and the apps to save.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookRecord {
    pub format: u32,
    pub name: String,
    pub skin: SkinLook,
    pub eyes: EyeLook,
    pub chart: FaceChart,
    pub makeup: Vec<Layer>,
}

impl Default for LookRecord {
    fn default() -> Self {
        LookRecord { format: FORMAT, name: String::new(), skin: SkinLook::default(), eyes: EyeLook::default(), chart: FaceChart::default(), makeup: Vec::new() }
    }
}

impl LookRecord {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<LookRecord, String> {
        let r: LookRecord = serde_json::from_str(text).map_err(|e| format!("look record: {e}"))?;
        if r.format > FORMAT {
            return Err(format!("look record format {} is newer than this reader's {FORMAT}", r.format));
        }
        Ok(r)
    }

    /// `F3LOOK`, the format (u32 little-endian), the JSON's length (u32 little-endian), then the JSON.
    pub fn to_bytes(&self) -> Vec<u8> {
        let json = serde_json::to_vec(self).unwrap_or_default();
        let mut out = Vec::with_capacity(json.len() + 14);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&json);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<LookRecord, String> {
        if bytes.len() < 14 || &bytes[..6] != MAGIC {
            return Err("not a look record".into());
        }
        let format = u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]);
        if format > FORMAT {
            return Err(format!("look record format {format} is newer than this reader's {FORMAT}"));
        }
        let len = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
        let body = bytes.get(14..14 + len).ok_or("the look record is cut short")?;
        let text = std::str::from_utf8(body).map_err(|_| "the look record's JSON is not UTF-8".to_string())?;
        LookRecord::from_json(text)
    }

    /// The skin as OpenPBR surface parameters for a path tracer.
    pub fn openpbr_skin(&self) -> OpenPbrSkin {
        let s = &self.skin;
        let spec = s.specular.clamped();
        let base = s.base_color();
        let mfp = s.profile().mean_free_path_for(base);
        let radius = mfp.iter().fold(1e-4f32, |m, v| m.max(*v));
        let fuzz = (s.modifiers.fuzz * 0.5).clamp(0.0, 1.0);
        OpenPbrSkin {
            base_weight: 1.0,
            base_color: base,
            specular_weight: 1.0,
            specular_ior: spec.ior,
            specular_roughness: spec.broad_roughness,
            coat_weight: (spec.oil_weight + s.modifiers.t_zone_oil * 0.5).clamp(0.0, 1.0),
            coat_roughness: spec.oil_roughness,
            coat_ior: spec.ior,
            subsurface_weight: 1.0,
            subsurface_color: base,
            dermis_color: crate::profile::subsurface_color(&s.pigment),
            subsurface_radius: radius,
            subsurface_radius_scale: mfp.map(|v| v / radius),
            subsurface_scatter_anisotropy: s.subsurface.forward_scatter.clamp(-1.0, 1.0),
            fuzz_weight: fuzz,
            fuzz_color: base.map(|c| (0.5 + 0.5 * c).min(1.0)),
            fuzz_roughness: 0.5,
        }
    }

    /// The eye's surfaces as OpenPBR parameters: the clear cornea shell and the sclera's scattering.
    pub fn openpbr_eye(&self) -> OpenPbrEye {
        let e = self.eyes.clamped();
        OpenPbrEye {
            cornea_ior: 1.376,
            cornea_roughness: 0.0,
            sclera_color: e.sclera.tint,
            sclera_subsurface_radius: e.sclera.transmission_spread * 10.0,
            sclera_specular_roughness: 0.18,
        }
    }
}

/// OpenPBR surface fields for skin; colours linear sRGB, radius in millimetres. `subsurface_color` is the skin's
/// whole diffuse albedo (the multiple-scattering albedo OpenPBR asks for, equal to `base_color`); `dermis_color` is
/// only the part that passed through the dermis, for a renderer that draws the epidermis itself.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OpenPbrSkin {
    pub base_weight: f32,
    pub base_color: [f32; 3],
    pub specular_weight: f32,
    pub specular_ior: f32,
    pub specular_roughness: f32,
    pub coat_weight: f32,
    pub coat_roughness: f32,
    pub coat_ior: f32,
    pub subsurface_weight: f32,
    pub subsurface_color: [f32; 3],
    #[serde(default)]
    pub dermis_color: [f32; 3],
    pub subsurface_radius: f32,
    pub subsurface_radius_scale: [f32; 3],
    pub subsurface_scatter_anisotropy: f32,
    pub fuzz_weight: f32,
    pub fuzz_color: [f32; 3],
    pub fuzz_roughness: f32,
}

/// OpenPBR fields for the eye's cornea shell and sclera; radius in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OpenPbrEye {
    pub cornea_ior: f32,
    pub cornea_roughness: f32,
    pub sclera_color: [f32; 3],
    pub sclera_subsurface_radius: f32,
    pub sclera_specular_roughness: f32,
}
