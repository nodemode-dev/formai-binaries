use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::rng::{fbm, Rng};
use crate::teeth::{smoothstep, Dentition};
use crate::tongue::Tongue;

/// Enamel tints, each 0 to 1: `lightness`, `yellow` (warmth of the body colour), `translucency` (the grey-blue of
/// thin incisal edges, also given as the vertex alpha), `cervical` (warmer, deeper colour toward the gum),
/// `canine` (the extra chroma of canines), `variation` (per-tooth jitter, seeded), and `shadow_floor`, how dark a
/// fully shadowed vertex gets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TeethLook {
    pub lightness: f32,
    pub yellow: f32,
    pub translucency: f32,
    pub cervical: f32,
    pub canine: f32,
    pub variation: f32,
    pub shadow_floor: f32,
    pub seed: u64,
}

impl Default for TeethLook {
    fn default() -> Self {
        TeethLook { lightness: 0.78, yellow: 0.3, translucency: 0.5, cervical: 0.45, canine: 0.25, variation: 0.03, shadow_floor: 0.3, seed: 1 }
    }
}

/// Gum tints, each 0 to 1: `lightness`, `redness`, `pigment` (patchy melanin in the attached gum), `margin` (the
/// paler free edge), `mucosa` (the darker, redder lining toward the fold).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GumLook {
    pub lightness: f32,
    pub redness: f32,
    pub pigment: f32,
    pub margin: f32,
    pub mucosa: f32,
    pub seed: u64,
}

impl Default for GumLook {
    fn default() -> Self {
        GumLook { lightness: 0.6, redness: 0.45, pigment: 0.0, margin: 0.3, mucosa: 0.5, seed: 1 }
    }
}

/// Tongue tints, each 0 to 1: `lightness`, `redness`, `coating` (the pale coat toward the back of the dorsum),
/// `mottle` (the papillae's speckle).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TongueLook {
    pub lightness: f32,
    pub redness: f32,
    pub coating: f32,
    pub mottle: f32,
    pub seed: u64,
}

impl Default for TongueLook {
    fn default() -> Self {
        TongueLook { lightness: 0.55, redness: 0.5, coating: 0.3, mottle: 0.35, seed: 1 }
    }
}

/// Vertex colours as sRGB bytes with alpha, per tooth (in `Dentition::teeth` order) and per cuff (upper, lower).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tints {
    pub teeth: Vec<Vec<[u8; 4]>>,
    pub gums: [Vec<[u8; 4]>; 2],
}

fn encode(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn rgba(c: Vec3, a: f32) -> [u8; 4] {
    [encode(c.x), encode(c.y), encode(c.z), (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8]
}

/// The tints of a dentition. With `shadow` (from `shadow::shadow`), each tooth's colour is darkened toward
/// `shadow_floor` where its neighbours hide it.
pub fn tints(d: &Dentition, look: &TeethLook, gum: &GumLook, shadow: Option<&[Vec<f32>]>) -> Tints {
    let l = look.lightness.clamp(0.0, 1.0);
    let white = Vec3::new(0.86, 0.84, 0.79);
    let warm = Vec3::new(0.82, 0.64, 0.42);
    let neck = Vec3::new(0.72, 0.52, 0.30);
    let edge = Vec3::new(0.50, 0.56, 0.66);
    let gain = 0.4 + 0.6 * l;
    let teeth = d
        .teeth
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut r = Rng::new(look.seed ^ (t.id as u64).wrapping_mul(0x9E37_79B9));
            let jitter = Vec3::new(r.signed(), r.signed(), r.signed()) * look.variation + Vec3::splat(r.signed() * look.variation);
            let mut body = white.lerp(warm, look.yellow.clamp(0.0, 1.0) * 0.6) * gain;
            if t.kind == crate::ToothKind::Canine {
                body = body.lerp(warm * gain, look.canine.clamp(0.0, 1.0) * 0.45);
            }
            if !t.kind.anterior() {
                body *= 0.96;
            }
            body *= Vec3::ONE + jitter;
            let thin = if t.kind.anterior() && t.kind != crate::ToothKind::Canine { 1.0 } else { 0.3 };
            t.level
                .iter()
                .enumerate()
                .map(|(v, lv)| {
                    let mut c = body.lerp(neck * gain, look.cervical.clamp(0.0, 1.0) * smoothstep(0.5, 1.0, *lv));
                    let incisal = look.translucency.clamp(0.0, 1.0) * thin * (1.0 - smoothstep(0.0, 0.2, *lv));
                    c = c.lerp(edge * gain, incisal * 0.7);
                    if let Some(s) = shadow.and_then(|s| s.get(i)).and_then(|s| s.get(v)) {
                        c *= look.shadow_floor + (1.0 - look.shadow_floor) * s.clamp(0.0, 1.0);
                    }
                    rgba(c, incisal)
                })
                .collect()
        })
        .collect();
    let gums = [0, 1].map(|g| {
        let mesh = &d.gums[g];
        d.gum_level[g]
            .iter()
            .zip(&mesh.positions)
            .map(|(lv, p)| {
                let gl = 0.45 + 0.55 * gum.lightness.clamp(0.0, 1.0);
                let pink = Vec3::new(0.74, 0.30, 0.30);
                let red = Vec3::new(0.66, 0.14, 0.16);
                let mut c = pink.lerp(red, gum.redness.clamp(0.0, 1.0) * 0.6) * gl;
                c = c.lerp(Vec3::new(0.50, 0.12, 0.15) * gl, gum.mucosa.clamp(0.0, 1.0) * smoothstep(0.55, 1.0, *lv));
                c = c.lerp(Vec3::new(0.84, 0.48, 0.47) * gl, gum.margin.clamp(0.0, 1.0) * (1.0 - smoothstep(0.0, 0.12, *lv)));
                let patch = 0.5 + 0.5 * fbm(gum.seed, p[0] * 0.35, p[2] * 0.35 + p[1] * 0.2, 3);
                let band = smoothstep(0.05, 0.25, *lv) * (1.0 - smoothstep(0.5, 0.8, *lv));
                let m = gum.pigment.clamp(0.0, 1.0) * band * smoothstep(0.3, 0.7, patch);
                c = c.lerp(Vec3::new(0.24, 0.12, 0.10), m * 0.8);
                rgba(c, 1.0)
            })
            .collect()
    });
    Tints { teeth, gums }
}

/// The tongue's vertex colours (sRGB bytes, alpha 1).
pub fn tongue_tint(t: &Tongue, look: &TongueLook) -> Vec<[u8; 4]> {
    let gl = 0.45 + 0.55 * look.lightness.clamp(0.0, 1.0);
    let base = Vec3::new(0.66, 0.26, 0.27).lerp(Vec3::new(0.70, 0.13, 0.16), look.redness.clamp(0.0, 1.0) * 0.6) * gl;
    let coat = Vec3::new(0.78, 0.68, 0.64) * gl;
    t.mesh
        .positions
        .iter()
        .zip(&t.along)
        .zip(&t.dorsal)
        .map(|((p, a), dorsal)| {
            let speck = fbm(look.seed, p[0] * 1.3, p[2] * 1.3, 2);
            let mut c = base * (1.0 + 0.18 * look.mottle.clamp(0.0, 1.0) * speck);
            c = c.lerp(Vec3::new(0.72, 0.16, 0.18) * gl, 0.35 * (1.0 - smoothstep(0.0, 0.25, *a)));
            let back = smoothstep(0.35, 0.85, *a) * dorsal * (1.0 - (p[0].abs() / 14.0).min(1.0));
            c = c.lerp(coat, look.coating.clamp(0.0, 1.0) * back * (0.7 + 0.3 * speck));
            rgba(c, 1.0)
        })
        .collect()
}
