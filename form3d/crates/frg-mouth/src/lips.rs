use serde::{Deserialize, Serialize};

use crate::rng::{cells, fbm, value, Rng};
use crate::teeth::smoothstep;

const SPAN_MM: f32 = 50.0;
const HEIGHT_MM: f32 = 9.0;
const WIGGLE: f32 = 9.0;
const FINE: f32 = 1.5;

/// How the lip strips are generated. Sizes are in pixels; the rest are 0 to 1 unless named otherwise.
/// `furrows` is the number of vertical lip lines across the mouth; `furrow_length` their reach from the opening
/// toward the rim (a fraction of the strip); `furrow_width` their width as a fraction of their spacing;
/// `irregularity` jitters spacing, slant and bend; `branching` is the chance a line forks. `bumps` is the fine
/// relief, `pigment_variation` the mottle, `border_light` the pale roll at the rim, `inner_dark` the deeper colour
/// at the opening, `roughness` the base roughness, `dryness` the extra roughness toward the rim, `chapping` the
/// raised dry flakes, `wetness` and `wet_extent` the wet band at the opening, `gloss` a film everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LipParams {
    pub width: u32,
    pub height: u32,
    pub seed: u64,
    pub furrows: f32,
    pub furrow_depth: f32,
    pub furrow_length: f32,
    pub furrow_width: f32,
    pub irregularity: f32,
    pub branching: f32,
    pub bumps: f32,
    pub pigment_variation: f32,
    pub border_light: f32,
    pub inner_dark: f32,
    pub roughness: f32,
    pub dryness: f32,
    pub chapping: f32,
    pub wetness: f32,
    pub wet_extent: f32,
    pub gloss: f32,
}

impl Default for LipParams {
    fn default() -> Self {
        LipParams {
            width: 512,
            height: 128,
            seed: 1,
            furrows: 64.0,
            furrow_depth: 0.6,
            furrow_length: 0.72,
            furrow_width: 0.3,
            irregularity: 0.5,
            branching: 0.25,
            bumps: 0.3,
            pigment_variation: 0.35,
            border_light: 0.3,
            inner_dark: 0.3,
            roughness: 0.42,
            dryness: 0.35,
            chapping: 0.0,
            wetness: 0.65,
            wet_extent: 0.32,
            gloss: 0.1,
        }
    }
}

/// Which strip: the upper (rim at v = 0 to the opening at v = 1) or the lower (opening at v = 0 to rim at v = 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strip {
    Upper,
    Lower,
}

/// The two lip strips as RGBA8, row-major, row 0 at v = 0, column 0 at u = 0 (the right mouth corner). R is
/// height (128 is level), G pigment variation (128 is the base), B roughness, A wetness.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LipMaps {
    pub width: u32,
    pub height: u32,
    pub upper: Vec<u8>,
    pub lower: Vec<u8>,
}

impl LipMaps {
    pub fn strip(&self, s: Strip) -> &[u8] {
        match s {
            Strip::Upper => &self.upper,
            Strip::Lower => &self.lower,
        }
    }

    /// The texel at (u, v) in 0..1 of one strip, nearest.
    pub fn sample(&self, s: Strip, u: f32, v: f32) -> [u8; 4] {
        let x = ((u.clamp(0.0, 1.0) * self.width as f32) as u32).min(self.width.saturating_sub(1));
        let y = ((v.clamp(0.0, 1.0) * self.height as f32) as u32).min(self.height.saturating_sub(1));
        let i = ((y * self.width + x) * 4) as usize;
        let d = self.strip(s);
        [d[i], d[i + 1], d[i + 2], d[i + 3]]
    }
}

struct Furrow {
    u: f32,
    d0: f32,
    d1: f32,
    depth: f32,
    slant: f32,
    bend: f32,
    width: f32,
    wiggle: f32,
    phase: f32,
    seed: u64,
}

impl Furrow {
    fn center(&self, d: f32) -> f32 {
        self.u + self.slant * d + self.bend * d * d + self.wiggle * (d * WIGGLE + self.phase).sin()
    }
}

fn furrows(p: &LipParams, seed: u64) -> Vec<Furrow> {
    let n = p.furrows.max(1.0);
    let count = n.round() as usize;
    let irr = p.irregularity.clamp(0.0, 1.0);
    let mut r = Rng::new(seed);
    let mut out = Vec::new();
    let line = |r: &mut Rng, u: f32, d0: f32, length: f32, depth: f32, width: f32, slant: f32| Furrow {
        u,
        d0,
        d1: (d0 + length).min(1.0),
        depth,
        slant,
        bend: irr * 1.2 / n * r.signed(),
        width,
        wiggle: irr * 0.3 / n * r.unit(),
        phase: r.range(0.0, std::f32::consts::TAU),
        seed: r.next_u64(),
    };
    for k in 0..count {
        let u = (k as f32 + 0.5 + irr * 0.45 * r.signed()) / n;
        let length = (p.furrow_length * r.range(0.5, 1.15)).clamp(0.05, 0.98);
        let d0 = r.range(0.0, 0.12);
        let depth = p.furrow_depth * r.range(0.4, 1.0);
        let width = p.furrow_width / n * r.range(0.7, 1.3);
        let slant = irr * 0.8 / n * r.signed() + (u - 0.5) * 0.05;
        let f = line(&mut r, u, d0, length, depth, width, slant);
        if r.unit() < p.branching.clamp(0.0, 1.0) {
            let at = f.d0 + (f.d1 - f.d0) * r.range(0.3, 0.6);
            let side = if r.unit() < 0.5 { -1.0 } else { 1.0 };
            let s = f.slant + side * r.range(0.6, 1.2) / n;
            let start = f.center(at) - s * at;
            out.push(line(&mut r, start, at, (f.d1 - f.d0) * 0.45, depth * 0.6, width * 0.8, s));
        }
        out.push(f);
    }
    for _ in 0..(count as f32 * FINE) as usize {
        let u = r.unit();
        let length = (p.furrow_length * r.range(0.15, 0.4)).clamp(0.03, 0.6);
        let d0 = r.range(0.0, 0.7);
        let s = irr * 1.0 / n * r.signed();
        let depth = p.furrow_depth * r.range(0.15, 0.4);
        let width = p.furrow_width / n * r.range(0.4, 0.7);
        out.push(line(&mut r, u, d0, length, depth, width, s));
    }
    out
}

fn strip(p: &LipParams, seed: u64, upper: bool) -> Vec<u8> {
    let (w, h) = (p.width.max(1), p.height.max(1));
    let lines = furrows(p, seed);
    let mut out = vec![0u8; (w * h * 4) as usize];
    let byte = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        let d = if upper { 1.0 - v } else { v };
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let corner = (2.0 * u - 1.0).abs();
            let (mx, my) = (u * SPAN_MM, d * HEIGHT_MM);
            let mut groove = 0.0f32;
            for f in &lines {
                if d < f.d0 || d > f.d1 {
                    continue;
                }
                let du = u - f.center(d);
                if du.abs() > 4.0 * f.width {
                    continue;
                }
                let len = f.d1 - f.d0;
                let env = smoothstep(f.d0, f.d0 + 0.08_f32.min(len * 0.4), d) * (1.0 - smoothstep(f.d1 - 0.35 * len, f.d1, d));
                let along = 0.65 + 0.35 * value(f.seed, d * 6.0, 0.0);
                groove -= f.depth * along * env * (-(du / f.width).powi(2)).exp();
            }
            groove *= 1.0 - 0.6 * corner.powi(4);
            let chap_patch = smoothstep(0.1, 0.5, fbm(seed ^ 0xC4A9, mx * 0.12, my * 0.12, 2));
            let (wx, wy) = (fbm(seed ^ 0x77A1, mx * 0.3, my * 0.3, 2), fbm(seed ^ 0x1F3D, mx * 0.3, my * 0.3, 2));
            let scale = smoothstep(0.62, 0.78, 1.0 - cells(seed ^ 0x51ED, mx * 0.8 + 0.6 * wx, my * 0.8 + 0.6 * wy));
            let chap = p.chapping.clamp(0.0, 1.0) * chap_patch * scale * smoothstep(0.1, 0.4, d);
            let bump = p.bumps * 0.25 * fbm(seed ^ 0xB0B5, mx * 1.2, my * 1.2, 3);
            let height = 0.5 + 0.5 * (groove * 0.8 + bump + 0.16 * chap).clamp(-1.0, 1.0);
            let wet_line = p.wet_extent * (1.0 + 0.3 * fbm(seed ^ 0x3E7, mx * 0.25, 0.0, 2));
            let wet = (p.wetness * (1.0 - smoothstep(wet_line * 0.35, (wet_line * 1.15).max(1e-3), d)) + p.gloss * 0.5 - 0.6 * chap).clamp(0.0, 1.0);
            let pigment = 0.5 + p.pigment_variation * 0.35 * fbm(seed ^ 0x9161, mx * 0.35, my * 0.35, 3) + p.border_light * 0.3 * smoothstep(0.82, 1.0, d) - p.inner_dark * 0.25 * (1.0 - smoothstep(0.0, 0.25, d)) + 0.12 * groove;
            let rough = p.roughness + p.dryness * 0.3 * smoothstep(0.3, 1.0, d) + 0.12 * groove.abs() + 0.35 * chap - 0.3 * wet;
            let i = ((y * w + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&[byte(height), byte(pigment), byte(rough), byte(wet)]);
        }
    }
    out
}

/// Generates both lip strips from `p`, the same bytes for the same parameters on every target.
pub fn lip_maps(p: &LipParams) -> Result<LipMaps, String> {
    if p.width == 0 || p.height == 0 || p.width > 4096 || p.height > 4096 {
        return Err(format!("lip strips of {} by {} pixels are outside 1 to 4096", p.width, p.height));
    }
    if !(1.0..=400.0).contains(&p.furrows) {
        return Err(format!("{} furrows is outside 1 to 400", p.furrows));
    }
    Ok(LipMaps { width: p.width, height: p.height, upper: strip(p, p.seed.wrapping_mul(2).wrapping_add(1), true), lower: strip(p, p.seed.wrapping_mul(2).wrapping_add(2), false) })
}
