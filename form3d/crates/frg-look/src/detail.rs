use serde::{Deserialize, Serialize};

use crate::image::{normals_from_height, Image};
use crate::noise::{bump, cells2, fbm2, hash, hash2, smoothstep, unit};
use crate::spectral::srgb_decode;

pub const TILE_MM_RANGE: (f32, f32) = (40.0, 210.0);

/// The parameters of one tileable skin sample; lengths in millimetres, densities per square centimetre.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TileParams {
    pub size_px: usize,
    pub tile_mm: f32,
    pub pore_density: f32,
    pub pore_size_mm: f32,
    pub pore_depth_mm: f32,
    pub pore_angle_deg: f32,
    pub line_spacing_mm: f32,
    pub line_width_mm: f32,
    pub line_depth_mm: f32,
    pub line_angle_deg: f32,
    pub line_cross_deg: f32,
    pub dryness: f32,
    pub dry_cell_mm: f32,
    pub micro: f32,
    pub cavity_radius_mm: f32,
    pub seed: u32,
}

impl Default for TileParams {
    fn default() -> Self {
        TileParams {
            size_px: 512,
            tile_mm: 40.0,
            pore_density: 110.0,
            pore_size_mm: 0.11,
            pore_depth_mm: 0.05,
            pore_angle_deg: 20.0,
            line_spacing_mm: 0.75,
            line_width_mm: 0.06,
            line_depth_mm: 0.025,
            line_angle_deg: 15.0,
            line_cross_deg: 65.0,
            dryness: 0.15,
            dry_cell_mm: 0.32,
            micro: 0.5,
            cavity_radius_mm: 0.35,
            seed: 7,
        }
    }
}

impl TileParams {
    pub fn texel_mm(&self) -> f32 {
        self.tile_mm.clamp(TILE_MM_RANGE.0, TILE_MM_RANGE.1) / self.size_px.max(1) as f32
    }

    fn tile_mm(&self) -> f32 {
        self.tile_mm.clamp(TILE_MM_RANGE.0, TILE_MM_RANGE.1)
    }
}

/// A baked skin sample. Height is in millimetres (0 the surface, pits negative); normal is tangent space (x right,
/// y up) encoded in [0, 1]; cavity 1 on open skin and 0 deep in a pit; roughness is a modulation around 0.5; the
/// pore, line and dryness masks are 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinTile {
    pub height: Image,
    pub normal: Image,
    pub cavity: Image,
    pub roughness: Image,
    pub pores: Image,
    pub lines: Image,
    pub dryness: Image,
    pub texel_mm: f32,
}

fn cells_across(tile: f32, spacing: f32) -> i32 {
    ((tile / spacing.max(1e-3)).round() as i32).max(1)
}

/// The pore pit at a point of the tile (millimetres), 0 to 1: one candidate pore per cell of a periodic jittered
/// grid, each elongated along the flow angle with its own size and depth.
pub fn pore_field(p: &TileParams, x_mm: f32, y_mm: f32) -> f32 {
    let spacing = 10.0 / p.pore_density.max(1.0).sqrt();
    let n = cells_across(p.tile_mm(), spacing);
    let cs = p.tile_mm() / n as f32;
    let (gx, gy) = (x_mm / cs, y_mm / cs);
    let (ix, iy) = (gx.floor() as i32, gy.floor() as i32);
    let mut pit = 0.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (ix + dx, iy + dy);
            let h = hash2(cx.rem_euclid(n), cy.rem_euclid(n), p.seed);
            if unit(h) > 0.85 {
                continue;
            }
            let h1 = hash(h);
            let h2 = hash(h1);
            let h3 = hash(h2);
            let cxm = (cx as f32 + 0.15 + 0.7 * unit(h1)) * cs;
            let cym = (cy as f32 + 0.15 + 0.7 * unit(h2)) * cs;
            let size = 0.6 + 0.8 * unit(h3);
            let r = p.pore_size_mm * size;
            let e = 1.0 + 0.8 * unit(hash(h3));
            let a = (p.pore_angle_deg + (unit(hash(hash(h3))) - 0.5) * 35.0).to_radians();
            let (ox, oy) = (x_mm - cxm, y_mm - cym);
            let (u, v) = (ox * a.cos() + oy * a.sin(), -ox * a.sin() + oy * a.cos());
            let d = ((u / (r * e)).powi(2) + (v / r).powi(2)).sqrt();
            pit = pit.max(bump(d) * size.min(1.0));
        }
    }
    pit
}

/// The fine-line furrows at tile coordinates (u, v in [0, 1)), 0 to 1: the edges of a periodic cellular network (the
/// polygons skin's furrows make), over two directional families of lines, each a whole number of cycles across the
/// tile so it tiles, warped by periodic noise and broken up along their length.
pub fn line_field(p: &TileParams, u: f32, v: f32) -> f32 {
    let tile = p.tile_mm();
    let n = cells_across(tile, 1.1 * p.line_spacing_mm);
    let wu = u + 0.25 / n as f32 * (fbm2(u * 7.0, v * 7.0, 7, 7, 2, 0.5, p.seed.wrapping_add(51)) - 0.5);
    let wv = v + 0.25 / n as f32 * (fbm2(u * 7.0, v * 7.0, 7, 7, 2, 0.5, p.seed.wrapping_add(52)) - 0.5);
    let (f1, f2, id) = cells2(wu * n as f32, wv * n as f32, n, n, 0.85, p.seed.wrapping_add(53));
    let edge_mm = 0.5 * (f2 - f1) * tile / n as f32;
    let strength = 0.55 + 0.45 * unit(hash(id));
    let mut total = strength * (-(edge_mm / p.line_width_mm.max(1e-4)).powi(2)).exp();
    for k in 0..2u32 {
        let angle = (p.line_angle_deg + k as f32 * p.line_cross_deg).to_radians();
        let spacing = p.line_spacing_mm * if k == 0 { 1.0 } else { 1.35 };
        let (nx, ny) = (-angle.sin(), angle.cos());
        let mut kx = (nx * tile / spacing).round();
        let ky = (ny * tile / spacing).round();
        if kx == 0.0 && ky == 0.0 {
            kx = 1.0;
        }
        let actual = tile / (kx * kx + ky * ky).sqrt();
        let warp = 0.9 * (fbm2(u * 5.0, v * 5.0, 5, 5, 3, 0.5, p.seed.wrapping_add(11 + k)) - 0.5);
        let phase = kx * u + ky * v + warp;
        let d = ((phase + 0.5).rem_euclid(1.0) - 0.5).abs() * actual;
        let valley = (-(d / p.line_width_mm.max(1e-4)).powi(2)).exp();
        let broken = smoothstep(0.4, 0.75, fbm2(u * 13.0, v * 13.0, 13, 13, 3, 0.5, p.seed.wrapping_add(21 + k)));
        total = total.max(valley * broken * if k == 0 { 0.6 } else { 0.4 });
    }
    total.min(1.0)
}

/// Dry flakes: the cell edges of a periodic cellular field (0 to 1) and each cell's lift (0 to 1).
pub fn dry_field(p: &TileParams, x_mm: f32, y_mm: f32) -> (f32, f32) {
    let n = cells_across(p.tile_mm(), p.dry_cell_mm);
    let cs = p.tile_mm() / n as f32;
    let (f1, f2, id) = cells2(x_mm / cs, y_mm / cs, n, n, 0.9, p.seed.wrapping_add(31));
    (1.0 - smoothstep(0.0, 0.12, f2 - f1), unit(id))
}

/// Bakes one tileable skin sample: pores, fine lines, dryness and micro relief into a height field, then its
/// normals, cavity and roughness modulation.
pub fn tile(p: &TileParams) -> SkinTile {
    let size = p.size_px.max(8);
    let texel = p.texel_mm();
    let tile = p.tile_mm();
    let mut height = Image::new(size, size, 1);
    let mut pores = Image::new(size, size, 1);
    let mut lines = Image::new(size, size, 1);
    let mut dryness = Image::new(size, size, 1);
    let micro_period = ((tile / 0.2).round() as i32).max(4);
    for y in 0..size {
        for x in 0..size {
            let (xm, ym) = ((x as f32 + 0.5) * texel, (y as f32 + 0.5) * texel);
            let (u, v) = (xm / tile, ym / tile);
            let pit = pore_field(p, xm, ym);
            let line = line_field(p, u, v);
            let (edge, lift) = dry_field(p, xm, ym);
            let dry = p.dryness.clamp(0.0, 1.0);
            let micro = fbm2(u * micro_period as f32, v * micro_period as f32, micro_period, micro_period, 3, 0.55, p.seed.wrapping_add(41)) - 0.5;
            let h = -p.pore_depth_mm * pit - p.line_depth_mm * line + dry * (0.006 * edge + 0.004 * lift) + p.micro * 0.008 * micro;
            height.set(x, y, 0, h);
            pores.set(x, y, 0, pit);
            lines.set(x, y, 0, line);
            dryness.set(x, y, 0, dry * edge);
        }
    }
    let normal = normals_from_height(&height, texel, true);
    let smooth = height.blur(p.cavity_radius_mm / texel, true);
    let depth = (0.8 * p.pore_depth_mm).max(1e-4);
    let mut cavity = Image::new(size, size, 1);
    let mut roughness = Image::new(size, size, 1);
    for i in 0..size * size {
        let c = (1.0 - (smooth.data[i] - height.data[i]).max(0.0) / depth).clamp(0.0, 1.0);
        cavity.data[i] = c;
        roughness.data[i] = (0.5 + 0.35 * dryness.data[i] + 0.1 * (1.0 - c)).clamp(0.0, 1.0);
    }
    SkinTile { height, normal, cavity, roughness, pores, lines, dryness, texel_mm: texel }
}

/// A pore set on its own (the pit mask), for layering over another sample.
pub fn pore_set(p: &TileParams) -> Image {
    let size = p.size_px.max(8);
    let texel = p.texel_mm();
    Image::from_fn(size, size, 1, |x, y, out| out[0] = pore_field(p, (x as f32 + 0.5) * texel, (y as f32 + 0.5) * texel))
}

/// A fine-line set on its own (the furrow mask).
pub fn line_set(p: &TileParams) -> Image {
    let size = p.size_px.max(8);
    Image::from_fn(size, size, 1, |x, y, out| out[0] = line_field(p, (x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32))
}

/// How detail is pulled from a front photo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoParams {
    pub low_pass_px: f32,
    pub strength: f32,
    pub depth_mm: f32,
    pub texel_mm: f32,
}

impl Default for PhotoParams {
    fn default() -> Self {
        PhotoParams { low_pass_px: 0.0, strength: 1.0, depth_mm: 0.06, texel_mm: 0.1 }
    }
}

/// Detail from a photo: the albedo with its low-frequency shading divided out, a relative height field (mm), its
/// normals, a cavity mask, and the shading that was removed (1 on average).
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoDetail {
    pub albedo: Image,
    pub height: Image,
    pub normal: Image,
    pub cavity: Image,
    pub shading: Image,
}

/// Extracts skin detail from a front photo given as 8-bit sRGB pixels (3 or 4 channels, rows top to bottom): the log
/// of luminance minus its low-pass (so smooth shading cancels), normalised by its mean absolute deviation, becomes
/// height with dark read as deep.
pub fn extract(pixels: &[u8], width: usize, height: usize, channels: usize, params: &PhotoParams) -> Option<PhotoDetail> {
    if !(3..=4).contains(&channels) || width < 4 || height < 4 || pixels.len() != width * height * channels {
        return None;
    }
    let mut linear = Image::new(width, height, 3);
    let mut lum = Image::new(width, height, 1);
    for i in 0..width * height {
        let rgb = [0, 1, 2].map(|c| srgb_decode(pixels[i * channels + c] as f32 / 255.0));
        linear.data[i * 3..i * 3 + 3].copy_from_slice(&rgb);
        lum.data[i] = crate::spectral::luminance(rgb);
    }
    let sigma = if params.low_pass_px > 0.0 { params.low_pass_px } else { (width.min(height) as f32 / 48.0).max(2.0) };
    let low = lum.blur(sigma, false);
    let mut detail = Image::new(width, height, 1);
    for i in 0..width * height {
        detail.data[i] = ((lum.data[i] + 1e-3).ln() - (low.data[i] + 1e-3).ln()).clamp(-2.0, 2.0);
    }
    let spread = (detail.data.iter().map(|d| d.abs()).sum::<f32>() / detail.data.len() as f32).max(1e-4);
    let mean_low = (low.data.iter().sum::<f32>() / low.data.len() as f32).max(1e-4);
    let mut relief = Image::new(width, height, 1);
    let mut cavity = Image::new(width, height, 1);
    let mut shading = Image::new(width, height, 1);
    let mut albedo = Image::new(width, height, 3);
    for i in 0..width * height {
        let d = (detail.data[i] / spread).clamp(-4.0, 4.0);
        relief.data[i] = d / 3.0 * params.depth_mm * params.strength;
        cavity.data[i] = (1.0 + d.min(0.0) / 2.5).clamp(0.0, 1.0);
        let s = low.data[i].max(1e-4) / mean_low;
        shading.data[i] = s;
        for c in 0..3 {
            albedo.data[i * 3 + c] = (linear.data[i * 3 + c] / s).clamp(0.0, 1.0);
        }
    }
    let normal = normals_from_height(&relief, params.texel_mm.max(1e-4), false);
    Some(PhotoDetail { albedo, height: relief, normal, cavity, shading })
}
