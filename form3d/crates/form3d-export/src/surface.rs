use frg_look::eye::{eye_texture, iris_atlas, IrisBands};
use frg_look::LookRecord;
use serde_json::{json, Value};

use crate::glb::{finite, Gltf};
use crate::png;

/// An 8-bit sRGB RGBA image, rows top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A glTF metallic-roughness material with the ratified extensions a skin, an eye or a tooth needs: the index of
/// refraction, a clear coat (skin's oil lobe), a sheen (peach fuzz) and a base colour texture. `extras` carries what
/// glTF has no field for (the subsurface colour and radii from a look record).
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub ior: Option<f32>,
    pub clearcoat: Option<[f32; 2]>,
    pub sheen: Option<([f32; 3], f32)>,
    pub texture: Option<Texture>,
    pub vertex_colors: bool,
    pub double_sided: bool,
    pub blend: bool,
    pub alpha_cutoff: Option<f32>,
    pub extras: Value,
}

impl Surface {
    /// A plain dielectric of a linear colour and roughness.
    pub fn plain(name: &str, color: [f32; 3], roughness: f32) -> Surface {
        Surface {
            name: name.into(),
            base_color: [color[0], color[1], color[2], 1.0],
            metallic: 0.0,
            roughness,
            emissive: [0.0; 3],
            ior: None,
            clearcoat: None,
            sheen: None,
            texture: None,
            vertex_colors: false,
            double_sided: false,
            blend: false,
            alpha_cutoff: None,
            extras: Value::Null,
        }
    }

    /// A surface whose base colour comes from the mesh's vertex colours (teeth, gums, tongue).
    pub fn tinted(name: &str, roughness: f32, ior: f32) -> Surface {
        Surface { ior: Some(ior), vertex_colors: true, ..Surface::plain(name, [1.0; 3], roughness) }
    }

    /// Skin from a look record: the pigment's base colour, the broad lobe as roughness, the shared IOR, the oil lobe
    /// as a clear coat and fuzz as sheen, with the subsurface colour and per-channel radii (millimetres) in extras.
    pub fn skin(look: &LookRecord) -> Surface {
        let p = look.openpbr_skin();
        let mut s = Surface::plain("skin", p.base_color, p.specular_roughness);
        s.ior = Some(p.specular_ior);
        s.clearcoat = (p.coat_weight > 0.0).then_some([p.coat_weight, p.coat_roughness]);
        s.sheen = (p.fuzz_weight > 0.0).then_some(([p.fuzz_color[0] * p.fuzz_weight, p.fuzz_color[1] * p.fuzz_weight, p.fuzz_color[2] * p.fuzz_weight], p.fuzz_roughness));
        let radius = p.subsurface_radius_scale.map(|k| k * p.subsurface_radius);
        s.extras = json!({
            "form3d_look": look.name,
            "subsurface_color": p.subsurface_color,
            "subsurface_radius_mm": radius,
            "subsurface_anisotropy": p.subsurface_scatter_anisotropy,
        });
        s
    }

    /// The eye from a look record: frg-look's whole eye texture (sclera, vessels, limbus, iris, pupil) as the base
    /// colour on the front-hemisphere projection the eyeballs' texture coordinates follow, `size` pixels square.
    pub fn eye(look: &LookRecord, size: usize) -> Surface {
        let e = look.eyes.clamped();
        let size = size.clamp(32, 4096);
        let bands = IrisBands::new(e.seed, e.iris.pattern, (size / 2).max(64), (size / 8).max(16));
        let atlas = iris_atlas(&bands, &e.iris);
        let image = eye_texture(&e, &atlas, size);
        let mut rgba = Vec::with_capacity(image.width * image.height * 4);
        for px in image.data.chunks(image.channels) {
            rgba.extend(px[..3].iter().map(|v| encode(*v)));
            rgba.push(255);
        }
        let o = look.openpbr_eye();
        let mut s = Surface::plain("eye", [1.0; 3], 0.08);
        s.ior = Some(o.cornea_ior);
        s.texture = Some(Texture { width: image.width as u32, height: image.height as u32, rgba });
        s.extras = json!({ "cornea_ior": o.cornea_ior, "sclera_color": o.sclera_color, "sclera_subsurface_radius_mm": o.sclera_subsurface_radius });
        s
    }

    pub(crate) fn write(&self, g: &mut Gltf) -> Result<usize, String> {
        let mut pbr = json!({
            "baseColorFactor": self.base_color.map(finite),
            "metallicFactor": finite(self.metallic).clamp(0.0, 1.0),
            "roughnessFactor": finite(self.roughness).clamp(0.0, 1.0),
        });
        if let Some(t) = &self.texture {
            let bytes = png::encode(t.width, t.height, 4, &t.rgba)?;
            let view = g.view(&bytes, None);
            g.images.push(json!({ "bufferView": view, "mimeType": "image/png", "name": self.name }));
            if g.samplers.is_empty() {
                g.samplers.push(json!({ "magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071 }));
            }
            g.textures.push(json!({ "sampler": 0, "source": g.images.len() - 1 }));
            pbr["baseColorTexture"] = json!({ "index": g.textures.len() - 1 });
        }
        let mut m = json!({ "name": self.name, "pbrMetallicRoughness": pbr });
        if self.emissive.iter().any(|v| *v > 0.0) {
            m["emissiveFactor"] = json!(self.emissive.map(|v| finite(v).clamp(0.0, 1.0)));
        }
        if self.double_sided {
            m["doubleSided"] = json!(true);
        }
        if let Some(cut) = self.alpha_cutoff {
            m["alphaMode"] = json!("MASK");
            m["alphaCutoff"] = json!(finite(cut).clamp(0.0, 1.0));
        } else if self.blend {
            m["alphaMode"] = json!("BLEND");
        }
        let mut ext = serde_json::Map::new();
        if let Some(ior) = self.ior {
            ext.insert("KHR_materials_ior".into(), json!({ "ior": finite(ior).max(1.0) }));
        }
        if let Some([f, r]) = self.clearcoat {
            ext.insert("KHR_materials_clearcoat".into(), json!({ "clearcoatFactor": finite(f).clamp(0.0, 1.0), "clearcoatRoughnessFactor": finite(r).clamp(0.0, 1.0) }));
        }
        if let Some((c, r)) = self.sheen {
            ext.insert("KHR_materials_sheen".into(), json!({ "sheenColorFactor": c.map(|v| finite(v).clamp(0.0, 1.0)), "sheenRoughnessFactor": finite(r).clamp(0.0, 1.0) }));
        }
        for k in ext.keys() {
            g.extension(k);
        }
        if !ext.is_empty() {
            m["extensions"] = Value::Object(ext);
        }
        if !self.extras.is_null() {
            m["extras"] = self.extras.clone();
        }
        g.materials.push(m);
        Ok(g.materials.len() - 1)
    }
}

/// A linear value to an 8-bit sRGB code.
pub fn encode(v: f32) -> u8 {
    let c = finite(v).clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

/// An 8-bit sRGB code to a linear value.
pub fn decode(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
