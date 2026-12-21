use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::image::Image;
use crate::noise::{bump, cells2, fbm2, hash, hash2, smoothstep, unit, value2, Rng};
use crate::spectral::{luminance, srgb_decode};

pub const LIMBAL_RING_SIZE: (f32, f32) = (0.6, 0.85);
pub const LIMBAL_RING_SOFTNESS: (f32, f32) = (0.02, 0.15);
pub const SATURATION: (f32, f32) = (0.0, 4.0);
pub const DILATION: (f32, f32) = (0.85, 1.2);
pub const CORNEA_SIZE: (f32, f32) = (0.145, 0.185);
pub const LIMBUS_SOFTNESS: (f32, f32) = (0.03, 0.15);
pub const TRANSMISSION_SPREAD: (f32, f32) = (0.03, 0.2);
pub const VASCULARITY: (f32, f32) = (0.0, 2.0);
pub const COVERAGE: (f32, f32) = (0.1, 0.4);

/// The pupil's radius as a fraction of the iris radius at dilation 1.
pub const PUPIL_RATIO: f32 = 0.34;

/// Where the secondary iris colour goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMethod {
    Radial,
    Sectoral,
    Speckled,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Iris {
    pub rotation_deg: f32,
    pub primary: [f32; 2],
    pub secondary: [f32; 2],
    pub blend: f32,
    pub blend_softness: f32,
    pub shadow_detail: f32,
    pub limbal_ring_size: f32,
    pub limbal_ring_softness: f32,
    pub saturation: f32,
    pub pattern: u32,
    pub blend_method: BlendMethod,
}

impl Default for Iris {
    fn default() -> Self {
        Iris {
            rotation_deg: 0.0,
            primary: [0.2, 0.55],
            secondary: [0.75, 0.35],
            blend: 0.45,
            blend_softness: 0.3,
            shadow_detail: 0.6,
            limbal_ring_size: 0.74,
            limbal_ring_softness: 0.07,
            saturation: 1.0,
            pattern: 0,
            blend_method: BlendMethod::Radial,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pupil {
    pub dilation: f32,
    pub feather: f32,
}

impl Default for Pupil {
    fn default() -> Self {
        Pupil { dilation: 1.0, feather: 0.04 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cornea {
    pub size: f32,
    pub limbus_softness: f32,
}

impl Default for Cornea {
    fn default() -> Self {
        Cornea { size: 0.162, limbus_softness: 0.06 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sclera {
    pub rotation_deg: f32,
    pub transmission_spread: f32,
    pub vascularity: f32,
    pub coverage: f32,
    pub tint: [f32; 3],
    pub vessel_tint: [f32; 3],
}

impl Default for Sclera {
    fn default() -> Self {
        Sclera { rotation_deg: 0.0, transmission_spread: 0.08, vascularity: 0.8, coverage: 0.22, tint: [0.80, 0.76, 0.72], vessel_tint: [0.55, 0.06, 0.05] }
    }
}

/// The eye material of spec 4.6, every value clamped into its range on use.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EyeLook {
    pub iris: Iris,
    pub pupil: Pupil,
    pub cornea: Cornea,
    pub sclera: Sclera,
    pub seed: u32,
}

impl EyeLook {
    pub fn clamped(&self) -> EyeLook {
        let mut e = *self;
        let c = |v: f32, r: (f32, f32)| v.clamp(r.0, r.1);
        e.iris.primary = e.iris.primary.map(|v| v.clamp(0.0, 1.0));
        e.iris.secondary = e.iris.secondary.map(|v| v.clamp(0.0, 1.0));
        e.iris.blend = e.iris.blend.clamp(0.0, 1.0);
        e.iris.blend_softness = e.iris.blend_softness.clamp(0.0, 1.0);
        e.iris.shadow_detail = e.iris.shadow_detail.clamp(0.0, 1.0);
        e.iris.limbal_ring_size = c(e.iris.limbal_ring_size, LIMBAL_RING_SIZE);
        e.iris.limbal_ring_softness = c(e.iris.limbal_ring_softness, LIMBAL_RING_SOFTNESS);
        e.iris.saturation = c(e.iris.saturation, SATURATION);
        e.pupil.dilation = c(e.pupil.dilation, DILATION);
        e.pupil.feather = e.pupil.feather.clamp(0.0, 0.5);
        e.cornea.size = c(e.cornea.size, CORNEA_SIZE);
        e.cornea.limbus_softness = c(e.cornea.limbus_softness, LIMBUS_SOFTNESS);
        e.sclera.transmission_spread = c(e.sclera.transmission_spread, TRANSMISSION_SPREAD);
        e.sclera.vascularity = c(e.sclera.vascularity, VASCULARITY);
        e.sclera.coverage = c(e.sclera.coverage, COVERAGE);
        e
    }
}

const PALETTE_KEYS: [[u8; 3]; 4] = [[86, 110, 142], [106, 126, 96], [138, 108, 58], [96, 56, 30]];

/// The 2D iris palette (linear sRGB): hue runs slate blue, sage, hazel to warm brown along u, brightness rises with v.
pub fn palette(u: f32, v: f32) -> [f32; 3] {
    let x = u.clamp(0.0, 1.0) * 3.0;
    let i = (x.floor() as usize).min(2);
    let t = x - i as f32;
    let key = |k: [u8; 3]| k.map(|c| srgb_decode(c as f32 / 255.0));
    let (a, b) = (key(PALETTE_KEYS[i]), key(PALETTE_KEYS[i + 1]));
    let mid: [f32; 3] = [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t);
    let v = v.clamp(0.0, 1.0);
    let dark = mid.map(|c| c * 0.16);
    let light = mid.map(|c| (c * 2.4 * 0.78 + 0.22 * 0.62).min(1.0));
    let k = v.powf(0.9);
    [0, 1, 2].map(|c| dark[c] + (light[c] - dark[c]) * k)
}

/// The palette as an image, u across and brightness rising upwards, for a picker.
pub fn palette_image(width: usize, height: usize) -> Image {
    Image::from_fn(width, height, 3, |x, y, out| {
        let u = (x as f32 + 0.5) / width as f32;
        let v = 1.0 - (y as f32 + 0.5) / height as f32;
        out.copy_from_slice(&palette(u, v));
    })
}

/// The iris's procedural structure, independent of its colours, on the polar atlas: s in turns across the width,
/// t from the pupil margin (0) to the limbus (1) down the height. Each band is cached, so a colour change reshades
/// without regenerating noise.
#[derive(Debug, Clone, PartialEq)]
pub struct IrisBands {
    pub width: usize,
    pub height: usize,
    pub crypts: Image,
    pub fibres: Vec<Image>,
    pub furrows: Image,
    pub speckles: Image,
    pub sectors: Vec<f32>,
    pub collarette: Vec<f32>,
}

struct Style {
    crypts_around: i32,
    crypt_rows: i32,
    crypt_keep: f32,
    fibre_bend: f32,
    furrows: f32,
    speckles: f32,
}

fn style(pattern: u32) -> Style {
    match pattern % 4 {
        0 => Style { crypts_around: 26, crypt_rows: 5, crypt_keep: 0.45, fibre_bend: 0.55, furrows: 3.0, speckles: 0.04 },
        1 => Style { crypts_around: 34, crypt_rows: 6, crypt_keep: 0.75, fibre_bend: 0.8, furrows: 2.0, speckles: 0.02 },
        2 => Style { crypts_around: 18, crypt_rows: 4, crypt_keep: 0.2, fibre_bend: 0.3, furrows: 1.0, speckles: 0.01 },
        _ => Style { crypts_around: 24, crypt_rows: 5, crypt_keep: 0.4, fibre_bend: 0.5, furrows: 5.0, speckles: 0.1 },
    }
}

impl IrisBands {
    pub fn new(seed: u32, pattern: u32, width: usize, height: usize) -> IrisBands {
        let st = style(pattern);
        let seed = hash(seed ^ hash(pattern.wrapping_add(0x1715)));
        let (w, h) = (width.max(16), height.max(8));
        let collarette: Vec<f32> = (0..w).map(|x| 0.33 + 0.09 * (fbm2(x as f32 / w as f32 * 7.0, 0.5, 7, 0, 3, 0.55, seed ^ 7) - 0.5)).collect();
        let sectors: Vec<f32> = (0..w).map(|x| fbm2(x as f32 / w as f32 * 5.0, 0.25, 5, 0, 2, 0.5, seed ^ 9)).collect();
        let mut crypts = Image::new(w, h, 1);
        let mut bend = Image::new(w, h, 1);
        let (na, nr) = (st.crypts_around, st.crypt_rows);
        for y in 0..h {
            let t = (y as f32 + 0.5) / h as f32;
            for x in 0..w {
                let s = (x as f32 + 0.5) / w as f32;
                let (gx, gy) = (s * na as f32, t * nr as f32 * 1.0);
                let (ix, iy) = (gx.floor() as i32, gy.floor() as i32);
                let (mut depth, mut push) = (0.0f32, 0.0f32);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (cx, cy) = (ix + dx, iy + dy);
                        if cy < 0 || cy >= nr {
                            continue;
                        }
                        let hh = hash2(cx.rem_euclid(na), cy, seed ^ 0xc5);
                        let ct = (cy as f32 + 0.2 + 0.6 * unit(hash(hh))) / nr as f32;
                        let zone = bump((ct - 0.42) / 0.38);
                        if unit(hh) > st.crypt_keep * (0.35 + 0.65 * zone) {
                            continue;
                        }
                        let cxp = cx as f32 + 0.2 + 0.6 * unit(hash(hash(hh)));
                        let ra = 0.22 + 0.25 * unit(hash(hash(hash(hh))));
                        let rr = ra * 1.6;
                        let (ds, dt) = (gx - cxp, (gy - ct * nr as f32) / 1.0);
                        let d = ((ds / ra).powi(2) + (dt / rr).powi(2)).sqrt();
                        depth = depth.max(bump(d) * (0.6 + 0.4 * unit(hh ^ 0x55)));
                        let around = bump(d / 2.2);
                        push += ds.signum() * around * (1.0 - bump(d)) * 0.5;
                    }
                }
                crypts.set(x, y, 0, depth);
                bend.set(x, y, 0, push);
            }
        }
        let mut fibres = Vec::new();
        for band in 0..3u32 {
            let around: i32 = 40 << band;
            let rows = 2.0 * (1 << band) as f32;
            let mut img = Image::new(w, h, 1);
            for y in 0..h {
                let t = (y as f32 + 0.5) / h as f32;
                for x in 0..w {
                    let s = (x as f32 + 0.5) / w as f32;
                    let twist = 0.012 * (std::f32::consts::TAU * (t * 1.5 + s * 3.0)).sin();
                    let sb = s + (st.fibre_bend * bend.get(x, y, 0)) / st.crypts_around as f32 + twist;
                    let v = value2(sb * around as f32, t * rows, around, 0, seed.wrapping_add(100 + band));
                    img.set(x, y, 0, v);
                }
            }
            fibres.push(img);
        }
        let mut furrows = Image::new(w, h, 1);
        let mut speckles = Image::new(w, h, 1);
        for y in 0..h {
            let t = (y as f32 + 0.5) / h as f32;
            for x in 0..w {
                let s = (x as f32 + 0.5) / w as f32;
                let wobble = 0.6 * (fbm2(s * 9.0, t * 2.0, 9, 0, 2, 0.5, seed ^ 0xf0) - 0.5);
                let phase = (t - 0.55).max(0.0) / 0.45 * st.furrows + wobble;
                let ring = bump(((phase + 0.5).rem_euclid(1.0) - 0.5).abs() / 0.12);
                let arcs = smoothstep(0.45, 0.7, fbm2(s * 13.0, t * 3.0, 13, 0, 2, 0.5, seed ^ 0xf1));
                furrows.set(x, y, 0, if t > 0.55 && st.furrows > 0.0 { ring * arcs } else { 0.0 });
                let (f1, _, id) = cells2(s * 60.0, t * 9.0, 60, 0, 0.8, seed ^ 0x5b);
                let spot = if unit(id) < st.speckles * 6.0 { bump(f1 / (0.2 + 0.2 * unit(hash(id)))) } else { 0.0 };
                speckles.set(x, y, 0, spot);
            }
        }
        IrisBands { width: w, height: h, crypts, fibres, furrows, speckles, sectors, collarette }
    }

    /// The collarette's radius (0 to 1 from the pupil margin) at a column.
    pub fn collarette_at(&self, x: usize) -> f32 {
        self.collarette[x.min(self.width - 1)]
    }
}

fn saturate(rgb: [f32; 3], k: f32) -> [f32; 3] {
    let y = luminance(rgb);
    rgb.map(|c| (y + (c - y) * k).max(0.0))
}

/// The iris atlas shaded from its bands: linear RGB albedo and, in alpha, the relief (0.5 flat, higher raised).
pub fn iris_atlas(bands: &IrisBands, iris: &Iris) -> Image {
    let iris = EyeLook { iris: *iris, ..Default::default() }.clamped().iris;
    let (w, h) = (bands.width, bands.height);
    let primary = palette(iris.primary[0], iris.primary[1]);
    let secondary = palette(iris.secondary[0], iris.secondary[1]);
    let shift = (iris.rotation_deg / 360.0 * w as f32).round() as isize;
    let soft = 0.02 + 0.25 * iris.blend_softness;
    Image::from_fn(w, h, 4, |x, y, out| {
        let xs = (x as isize - shift).rem_euclid(w as isize) as usize;
        let t = (y as f32 + 0.5) / h as f32;
        let collar = bands.collarette_at(xs);
        let crypt = bands.crypts.get(xs, y, 0);
        let fib = 0.5 * bands.fibres[0].get(xs, y, 0) + 0.3 * bands.fibres[1].get(xs, y, 0) + 0.2 * bands.fibres[2].get(xs, y, 0);
        let furrow = bands.furrows.get(xs, y, 0);
        let mix = match iris.blend_method {
            BlendMethod::Radial => 1.0 - smoothstep(collar - soft, collar + soft, t),
            BlendMethod::Sectoral => smoothstep(0.5 - soft, 0.5 + soft, bands.sectors[xs] + 0.35 * (iris.blend - 0.5)),
            BlendMethod::Speckled => bands.speckles.get(xs, y, 0),
        };
        let k = (mix * if iris.blend_method == BlendMethod::Radial { iris.blend * 1.6 } else { 1.0 }).clamp(0.0, 1.0);
        let mut c: [f32; 3] = [0, 1, 2].map(|i| primary[i] + (secondary[i] - primary[i]) * k);
        let ridge = bump((t - collar) / 0.06);
        let ruff = 1.0 - smoothstep(0.0, 0.05, t);
        let light = (0.62 + 0.75 * (fib - 0.5) + 0.22 * ridge) * (1.0 - iris.shadow_detail * (0.75 * crypt + 0.35 * furrow));
        c = c.map(|v| v * light.max(0.05));
        c = c.map(|v| v * (1.0 - 0.85 * ruff));
        c = saturate(c, iris.saturation);
        out[..3].copy_from_slice(&c.map(|v| v.min(1.0)));
        out[3] = (0.5 + 0.28 * (fib - 0.5) + 0.2 * ridge - 0.35 * crypt - 0.15 * furrow).clamp(0.0, 1.0);
    })
}

fn draw_segment(img: &mut Image, a: Vec2, b: Vec2, width: f32, color: [f32; 3], alpha: f32) {
    let r = 0.5 * width + 1.0;
    let (x0, x1) = ((a.x.min(b.x) - r).floor().max(0.0) as usize, (a.x.max(b.x) + r).ceil().min(img.width as f32 - 1.0).max(0.0) as usize);
    let (y0, y1) = ((a.y.min(b.y) - r).floor().max(0.0) as usize, (a.y.max(b.y) + r).ceil().min(img.height as f32 - 1.0).max(0.0) as usize);
    let ab = b - a;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let d = (p - (a + ab * t)).length();
            let cover = (0.5 * width + 0.5 - d).clamp(0.0, 1.0) * alpha;
            if cover > 0.0 {
                let px = img.pixel_mut(x, y);
                for c in 0..3 {
                    px[c] += (color[c] - px[c]) * cover;
                }
            }
        }
    }
}

/// Sclera vessels as paths that start at the far edge and drift, branch and thin towards the limbus, on the eye
/// texture's front-hemisphere projection (see `eye_texture`), in two layers: sharp surface vessels and a wider deep
/// layer, defocused. Returns linear RGB over the sclera's tint.
pub fn sclera_texture(sclera: &Sclera, limbus: f32, size: usize, seed: u32) -> Image {
    let s = EyeLook { sclera: *sclera, ..Default::default() }.clamped().sclera;
    let size = size.max(32);
    let px = size as f32;
    let mut base = Image::from_fn(size, size, 3, |x, y, out| {
        let p = Vec2::new((x as f32 + 0.5) / px - 0.5, (y as f32 + 0.5) / px - 0.5);
        let r = p.length() / 0.5;
        let corner = bump((p.y / (0.18 + 0.3 * r)).abs()) * smoothstep(0.45, 1.0, r);
        let warm = smoothstep(0.35, 1.0, r);
        for c in 0..3 {
            let pink = [0.82, 0.55, 0.52][c];
            let yellow = [0.84, 0.76, 0.6][c];
            out[c] = s.tint[c] * (1.0 - 0.15 * warm) + (yellow - s.tint[c]) * 0.12 * warm + (pink - s.tint[c]) * 0.35 * corner;
        }
    });
    let mut deep = base.clone();
    let mut rng = Rng::new(seed as u64 ^ 0x5c1e_7a00);
    let rot = s.rotation_deg.to_radians();
    let reach = limbus * 1.08 + (0.5 - limbus * 1.08) * (1.0 - (s.coverage - COVERAGE.0) / (COVERAGE.1 - COVERAGE.0) * 0.85);
    let count = (10.0 + 40.0 * s.coverage) as usize;
    let alpha = (0.55 * s.vascularity).min(1.0);
    let to_px = |r: f32, phi: f32| Vec2::new(0.5 + r * (phi + rot).cos(), 0.5 + r * (phi + rot).sin()) * px;
    struct Walk {
        r: f32,
        phi: f32,
        dphi: f32,
        width: f32,
        depth: u32,
    }
    for layer in 0..2 {
        let target = if layer == 0 { &mut base } else { &mut deep };
        let n = if layer == 0 { count } else { count / 2 + 4 };
        let mut stack: Vec<Walk> = (0..n).map(|_| Walk { r: 0.5, phi: rng.range(0.0, std::f32::consts::TAU), dphi: 0.0, width: rng.range(0.0035, 0.006) * if layer == 0 { 1.0 } else { 2.2 }, depth: 0 }).collect();
        while let Some(mut w) = stack.pop() {
            let stop = reach + rng.range(-0.04, 0.06);
            let mut steps = 0;
            while w.r > stop && steps < 400 {
                let inward = rng.range(0.003, 0.006);
                w.dphi = (0.85 * w.dphi + rng.normal() * 0.35).clamp(-1.6, 1.6);
                let (r1, phi1) = (w.r - inward, w.phi + w.dphi * inward / w.r.max(0.05));
                let fade = smoothstep(stop, stop + 0.08, r1);
                let colour = if layer == 0 { s.vessel_tint } else { [0.45, 0.12, 0.2] };
                let thin = (w.width / 0.005).clamp(0.25, 1.0);
                draw_segment(target, to_px(w.r, w.phi), to_px(r1, phi1), (w.width * px).max(0.5), colour, alpha * thin * (0.3 + 0.7 * fade));
                w.r = r1;
                w.phi = phi1;
                w.width *= 0.99;
                steps += 1;
                if w.depth < 3 && rng.uniform() < 0.05 {
                    let side = if rng.uniform() < 0.5 { -1.0 } else { 1.0 };
                    stack.push(Walk { r: w.r, phi: w.phi, dphi: (w.dphi + side * rng.range(0.6, 1.2)).clamp(-1.6, 1.6), width: w.width * 0.68, depth: w.depth + 1 });
                }
            }
        }
    }
    let deep = deep.blur(px * 0.006, false);
    for i in 0..size * size {
        for c in 0..3 {
            let d = deep.data[i * 3 + c];
            let b = base.data[i * 3 + c];
            base.data[i * 3 + c] = b * (0.75 + 0.25 * (d / s.tint[c].max(1e-3)).min(1.2));
        }
    }
    base
}

/// The whole eye texture: an azimuthal equidistant projection of the eyeball's front hemisphere centred on the
/// corneal apex (texture radius 0.5 is 90 degrees off axis), with the sclera, its vessels, the limbus at the
/// cornea's size, the iris from the atlas and the pupil. Linear RGB, and the iris relief in alpha (0.5 elsewhere).
pub fn eye_texture(look: &EyeLook, atlas: &Image, size: usize) -> Image {
    let e = look.clamped();
    let size = size.max(32);
    let limbus = e.cornea.size;
    let sclera = sclera_texture(&e.sclera, limbus, size, e.seed);
    let pupil = limbus * PUPIL_RATIO * e.pupil.dilation;
    let px = size as f32;
    let soft = e.cornea.limbus_softness * limbus;
    let feather = (e.pupil.feather * limbus).max(0.5 / px);
    Image::from_fn(size, size, 4, |x, y, out| {
        let p = Vec2::new((x as f32 + 0.5) / px - 0.5, (y as f32 + 0.5) / px - 0.5);
        let r = p.length();
        let base = sclera.pixel(x, y);
        let mut c = [base[0], base[1], base[2]];
        let mut relief = 0.5;
        let inside = 1.0 - smoothstep(limbus - soft, limbus + soft, r);
        if inside > 0.0 {
            let half = 0.5 / atlas.height as f32;
            let t = ((r - pupil) / (limbus - pupil)).clamp(half, 1.0 - half);
            let s = (p.y.atan2(p.x) / std::f32::consts::TAU).rem_euclid(1.0);
            let ia: [f32; 4] = [0, 1, 2, 3].map(|ch| atlas.sample(s, t, ch, true));
            let ring = smoothstep(e.iris.limbal_ring_size - e.iris.limbal_ring_softness, e.iris.limbal_ring_size + e.iris.limbal_ring_softness, r / limbus);
            let mut ic = [ia[0], ia[1], ia[2]].map(|v| v * (1.0 - 0.8 * ring));
            let open = smoothstep(pupil - feather, pupil + feather, r);
            ic = ic.map(|v| v * open + 0.012 * (1.0 - open));
            for ch in 0..3 {
                c[ch] = c[ch] * (1.0 - inside) + ic[ch] * inside;
            }
            relief = 0.5 + (ia[3] - 0.5) * inside * open;
        }
        out[..3].copy_from_slice(&c);
        out[3] = relief;
    })
}
