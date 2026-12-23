use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::brow::{Frontal, Ribbons};
use crate::curve;
use crate::head::Head;
use crate::pigment::Pigment;
use crate::rng::{hash, Rng};

const CELL: f32 = 0.0005;
const OPENING_DEPTH: f32 = 0.006;
const LID_POINTS: usize = 24;
const CARD_ROWS: usize = 5;

/// A lash style: lash length (mm) and lift (degrees of curl) at the inner corner, middle and outer corner (the
/// two profiles), lashes per millimetre of lid, clumping (0 to 1), root thickness (mm), the lower lashes' size
/// as a share of the upper (0 for none), the pigment, the seed of the coverage map and its size in pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LashStyle {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub length: [f32; 3],
    pub curl: [f32; 3],
    pub density: f32,
    #[serde(default)]
    pub clump: f32,
    #[serde(default = "thickness")]
    pub thickness: f32,
    #[serde(default)]
    pub lower: f32,
    #[serde(default)]
    pub pigment: Pigment,
    #[serde(default)]
    pub seed: u64,
    #[serde(default = "map_size")]
    pub map: [u32; 2],
}

fn thickness() -> f32 {
    0.1
}

fn map_size() -> [u32; 2] {
    [512, 128]
}

/// The lid margins of one eye, inner corner first (head frame, metres), and whether they came from an opening in
/// the skin or from the fitted lid curve.
#[derive(Debug, Clone, Default)]
pub struct Lids {
    pub upper: Vec<[f32; 3]>,
    pub lower: Vec<[f32; 3]>,
    pub from_opening: bool,
}

/// Grown lashes: the cards (texture coordinates into the coverage map: u along the lid, v from root to tip, the
/// upper lashes in the top half and the lower in the bottom half), the coverage map (RGBA8, colour in RGB,
/// coverage in A), its size, the lash colour and each eye's lids.
#[derive(Debug, Clone, Default)]
pub struct Lashes {
    pub cards: Ribbons,
    pub coverage: Vec<u8>,
    pub map: [u32; 2],
    pub colour: [f32; 3],
    pub lids: [Lids; 2],
    pub hairs: Vec<Vec<[f32; 3]>>,
    pub radius: Vec<f32>,
    pub colours: Vec<[f32; 3]>,
}

impl Lashes {
    /// The lashes as curved tapered strands rooted along the lid margins, eight points each.
    pub fn fibres(&self) -> crate::fibre::Fibres {
        crate::strands::short_fibres(&self.hairs, &self.radius, &self.colours, 8)
    }
}

const LASH_POINTS: usize = 7;
const LASH_RADIUS: f32 = 0.0009;

fn profile(v: [f32; 3], s: f32) -> f32 {
    if s < 0.5 {
        v[0] + (v[1] - v[0]) * (s / 0.5)
    } else {
        v[1] + (v[2] - v[1]) * ((s - 0.5) / 0.5)
    }
}

fn smooth_line(points: &[Vec3]) -> Vec<Vec3> {
    let mut p = points.to_vec();
    for _ in 0..3 {
        let old = p.clone();
        for i in 1..p.len().saturating_sub(1) {
            p[i] = 0.25 * old[i - 1] + 0.5 * old[i] + 0.25 * old[i + 1];
        }
    }
    curve::resample(&p, LID_POINTS)
}

/// The lid margins of eye `side` (0 left, 1 right): where the skin opens into the socket (a depth map from the
/// front, cells more than 6 mm behind the window's median depth), the upper and lower edges of the opening
/// column by column; where the skin is closed over the eye, an almond curve about the eye marker sized from the
/// distance between the eyes.
pub fn lids(head: &Head, side: usize) -> Lids {
    let eye = Vec3::from(head.anchors.eye[side]);
    let other = Vec3::from(head.anchors.eye[1 - side]);
    let ipd = (eye.x - other.x).abs().max(0.04);
    let lo = Vec2::new(eye.x - 0.022, eye.y - 0.012);
    let hi = Vec2::new(eye.x + 0.022, eye.y + 0.018);
    let front = Frontal::new(head, lo, hi);
    let nx = ((hi.x - lo.x) / CELL) as usize;
    let ny = ((hi.y - lo.y) / CELL) as usize;
    let mut depth = vec![None; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            depth[j * nx + i] = front.depth(lo.x + (i as f32 + 0.5) * CELL, lo.y + (j as f32 + 0.5) * CELL);
        }
    }
    let mut zs: Vec<f32> = depth.iter().flatten().copied().collect();
    zs.sort_by(|a, b| a.total_cmp(b));
    let median = zs.get(zs.len() / 2).copied().unwrap_or(eye.z);
    let deep: Vec<bool> = depth.iter().map(|d| d.is_some_and(|z| z < median - OPENING_DEPTH)).collect();
    let cx = ((eye.x - lo.x) / CELL) as usize;
    let cy = ((eye.y - lo.y) / CELL) as usize;
    let mut open = vec![false; nx * ny];
    let reach = (0.007 / CELL) as isize;
    let start = (-reach..=reach)
        .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
        .filter_map(|(dx, dy)| {
            let (i, j) = (cx as isize + dx, cy as isize + dy);
            (i >= 0 && j >= 0 && (i as usize) < nx && (j as usize) < ny && deep[j as usize * nx + i as usize]).then_some((dx * dx + dy * dy, j as usize * nx + i as usize))
        })
        .min()
        .map(|s| s.1);
    let mut touches_edge = false;
    if let Some(s) = start {
        let mut stack = vec![s];
        open[s] = true;
        while let Some(k) = stack.pop() {
            let (i, j) = (k % nx, k / nx);
            if i == 0 || j == 0 || i + 1 == nx || j + 1 == ny {
                touches_edge = true;
            }
            for (di, dj) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let (a, b) = (i as isize + di, j as isize + dj);
                if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny {
                    let q = b as usize * nx + a as usize;
                    if deep[q] && !open[q] {
                        open[q] = true;
                        stack.push(q);
                    }
                }
            }
        }
    }
    let span = {
        let cols: Vec<usize> = (0..nx).filter(|i| (0..ny).any(|j| open[j * nx + i])).collect();
        (cols.last().copied().unwrap_or(0) as f32 - cols.first().copied().unwrap_or(0) as f32) * CELL
    };
    if touches_edge || span < 0.3 * ipd || span > 0.75 * ipd {
        open.iter_mut().for_each(|o| *o = false);
    }
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    let area = open.iter().filter(|o| **o).count() as f32 * CELL * CELL;
    if area > 2.0e-5 {
        for i in 0..nx {
            let rows: Vec<usize> = (0..ny).filter(|j| open[j * nx + i]).collect();
            if rows.is_empty() || (i as isize - cx as isize).unsigned_abs() as f32 * CELL > 0.02 {
                continue;
            }
            let x = lo.x + (i as f32 + 0.5) * CELL;
            let top = lo.y + (*rows.last().unwrap_or(&0) as f32 + 1.0) * CELL;
            let bottom = lo.y + (rows[0] as f32) * CELL;
            if let Some(z) = front.depth(x, top + 0.0008) {
                upper.push(Vec3::new(x, top + 0.0002, z));
            }
            if let Some(z) = front.depth(x, bottom - 0.0008) {
                lower.push(Vec3::new(x, bottom - 0.0002, z));
            }
        }
    }
    let from_opening = upper.len() >= 8 && lower.len() >= 8;
    if !from_opening {
        upper.clear();
        lower.clear();
        let half = 0.22 * ipd;
        let up = 0.07 * ipd;
        let down = 0.055 * ipd;
        let centre = Vec2::new(eye.x, eye.y + 0.01 * ipd);
        for k in 0..LID_POINTS {
            let s = k as f32 / (LID_POINTS - 1) as f32;
            let x = centre.x + (2.0 * s - 1.0) * half;
            let bulge = (std::f32::consts::PI * s).sin();
            let skew = 1.0 + 0.25 * (s - 0.5);
            for (y, list) in [(centre.y + up * bulge * skew, &mut upper), (centre.y - down * bulge, &mut lower)] {
                if let Some(z) = front.depth(x, y) {
                    list.push(Vec3::new(x, y, z + 0.0003));
                }
            }
        }
    }
    let inner_first = |v: &mut Vec<Vec3>| {
        v.sort_by(|a, b| a.x.abs().total_cmp(&b.x.abs()));
    };
    inner_first(&mut upper);
    inner_first(&mut lower);
    Lids {
        upper: if upper.len() >= 2 { smooth_line(&upper).iter().map(|p| p.to_array()).collect() } else { Vec::new() },
        lower: if lower.len() >= 2 { smooth_line(&lower).iter().map(|p| p.to_array()).collect() } else { Vec::new() },
        from_opening,
    }
}

impl LashStyle {
    /// Grows the lashes of both eyes on `head` and draws the coverage map.
    pub fn grow(&self, head: &Head) -> Result<Lashes, String> {
        let colour = self.pigment.coarse_colour();
        let mut out = Lashes { colour, map: self.map, ..Default::default() };
        for side in 0..2usize {
            let l = lids(head, side);
            if l.upper.len() < 2 {
                return Err(format!("lash style {}: no lid line on eye {side}", self.name));
            }
            let sign = if side == 0 { 1.0 } else { -1.0 };
            self.card(&mut out.cards, &l.upper, sign, 1.0, 0.0, colour);
            self.strands(&mut out, &l.upper, sign, 1.0, colour, side as u64 * 2);
            if self.lower > 0.0 && l.lower.len() >= 2 {
                self.card(&mut out.cards, &l.lower, sign, -self.lower, 0.5, colour);
                self.strands(&mut out, &l.lower, sign, -self.lower, colour, side as u64 * 2 + 1);
            }
            out.lids[side] = l;
        }
        out.coverage = self.coverage(colour);
        Ok(out)
    }

    /// Lash strands along one lid line: lashes per millimetre of lid by the density (lower lids at 0.6 of it),
    /// each leaving the margin forward and a little up (down for the lower lid), curling by the profile's lift
    /// toward the tip, leaning outward toward the outer corner, gathered at the tips into small clumps.
    fn strands(&self, out: &mut Lashes, lid: &[[f32; 3]], sign: f32, scale: f32, colour: [f32; 3], stream: u64) {
        let lid: Vec<Vec3> = lid.iter().map(|p| Vec3::from(*p)).collect();
        let cum = curve::arc_lengths(&lid);
        let total = *cum.last().unwrap_or(&0.0);
        if total <= 0.0 {
            return;
        }
        let up = if scale >= 0.0 { Vec3::Y } else { Vec3::NEG_Y };
        let size = scale.abs();
        let count = (self.density * total * 1000.0 * if scale >= 0.0 { 1.0 } else { 0.6 }).round() as usize;
        let mut rng = Rng::new(hash(self.seed, 0x1A50 + stream));
        let per_clump = 3 + (4.0 * self.clump.clamp(0.0, 1.0)) as usize;
        let mut lashes: Vec<Vec<Vec3>> = Vec::with_capacity(count);
        for k in 0..count {
            let s = ((k as f32 + 0.5 + 0.35 * rng.signed()) / count.max(1) as f32).clamp(0.0, 1.0);
            let root = curve::at(&lid, &cum, s * total);
            let len = 0.001 * profile(self.length, s) * size * rng.range(0.7, 1.0) * (0.55 + 0.45 * (std::f32::consts::PI * s).sin().max(0.35));
            let lift = (profile(self.curl, s) * rng.range(0.85, 1.15)).to_radians();
            let out_dir = Vec3::new(sign * (0.08 + 0.45 * (s - 0.35).max(0.0)), 0.0, 1.0).normalize();
            let base = (if scale >= 0.0 { 8.0f32 } else { -4.0 }).to_radians();
            let mut p = root;
            let mut lash = vec![p];
            for j in 1..LASH_POINTS {
                let f = j as f32 / (LASH_POINTS - 1) as f32;
                let a = base + lift * f.powf(1.3);
                let dir = (out_dir * a.cos() + up * a.sin()).normalize();
                p += dir * (len / (LASH_POINTS - 1) as f32);
                lash.push(p);
            }
            lashes.push(lash);
        }
        let clump = self.clump.clamp(0.0, 1.0);
        for group in lashes.chunks_mut(per_clump) {
            let tip = group.iter().map(|l| *l.last().unwrap_or(&Vec3::ZERO)).sum::<Vec3>() / group.len().max(1) as f32;
            for l in group.iter_mut() {
                let n = l.len();
                let own = l[n - 1];
                for (j, q) in l.iter_mut().enumerate() {
                    let f = j as f32 / (n - 1) as f32;
                    *q += (tip - own) * (0.6 * clump * f * f);
                }
            }
        }
        for l in lashes {
            out.hairs.push(l.iter().map(|q| q.to_array()).collect());
            out.radius.push(LASH_RADIUS * self.thickness * rng.range(0.8, 1.1));
            out.colours.push(colour.map(|c| c * (1.0 + 0.1 * rng.signed())));
        }
    }

    fn card(&self, cards: &mut Ribbons, lid: &[[f32; 3]], sign: f32, scale: f32, v0: f32, colour: [f32; 3]) {
        let lid: Vec<Vec3> = lid.iter().map(|p| Vec3::from(*p)).collect();
        let n = lid.len();
        let base = cards.positions.len() as u32;
        let up = if scale >= 0.0 { Vec3::Y } else { Vec3::NEG_Y };
        let size = scale.abs();
        for (k, p) in lid.iter().enumerate() {
            let s = k as f32 / (n - 1) as f32;
            let len = 0.001 * profile(self.length, s) * size;
            let lift = profile(self.curl, s).to_radians();
            let out_dir = Vec3::new(sign * 0.25 * (s - 0.3).max(0.0), 0.0, 1.0).normalize();
            let tangent = if k + 1 < n { lid[k + 1] - lid[k] } else { lid[k] - lid[k - 1] };
            for r in 0..CARD_ROWS {
                let f = r as f32 / (CARD_ROWS - 1) as f32;
                let ang = lift * f;
                let dir = (out_dir * ang.cos() + up * ang.sin()).normalize();
                let q = *p + (out_dir * 0.6 + dir * 0.4) * len * f + up * (len * f * f * 0.25 * lift.sin());
                let normal = tangent.cross(dir).try_normalize().unwrap_or(Vec3::Z);
                let normal = if normal.z < 0.0 { -normal } else { normal };
                cards.positions.push(q.to_array());
                cards.normals.push(normal.to_array());
                cards.uvs.push([s, v0 + 0.5 * f]);
                cards.alpha.push(1.0);
                cards.colour.push(colour);
            }
        }
        let rows = CARD_ROWS as u32;
        for k in 0..n as u32 - 1 {
            for r in 0..rows - 1 {
                let a = base + k * rows + r;
                let b = a + 1;
                let c = a + rows;
                let d = c + 1;
                cards.indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }

    /// The coverage map: each lash a tapered stroke from its root on the lid edge of the band toward its tip,
    /// leaning outward toward the outer corner, gathered into clumps; upper lashes in the top half, lower lashes
    /// in the bottom half.
    pub fn coverage(&self, colour: [f32; 3]) -> Vec<u8> {
        let [w, h] = [self.map[0].max(16) as usize, self.map[1].max(16) as usize];
        let mut a = vec![0.0f32; w * h];
        let band = h / 2;
        let mut rng = Rng::new(hash(self.seed, 0x1A5));
        let lid_mm = 30.0f32;
        for (half, size) in [(0usize, 1.0f32), (1, self.lower)] {
            if size <= 0.0 {
                continue;
            }
            let count = (self.density * lid_mm * if half == 0 { 1.0 } else { 0.6 }).round() as usize;
            let clump_every = 3 + (4.0 * self.clump) as usize;
            let mut clump_tip = 0.0f32;
            for k in 0..count {
                let u = (k as f32 + 0.5 + 0.4 * rng.signed()) / count.max(1) as f32;
                if k % clump_every == 0 {
                    clump_tip = (u + 0.03 * rng.signed() + 0.04 * u).clamp(0.0, 1.0);
                }
                let tip_len = rng.range(0.65, 1.0);
                let lean = 0.06 * u + 0.015 * rng.signed();
                let tip_u = (u + lean) * (1.0 - self.clump) + clump_tip * self.clump;
                let root = Vec2::new(u * w as f32, (half * band) as f32);
                let tip = Vec2::new(tip_u * w as f32, (half * band) as f32 + tip_len * (band as f32 - 2.0));
                let r0 = (self.thickness * 0.012 * w as f32).max(0.8);
                let steps = (tip.distance(root) * 2.0) as usize + 2;
                for sidx in 0..=steps {
                    let t = sidx as f32 / steps as f32;
                    let c = root.lerp(tip, t);
                    let r = r0 * (1.0 - 0.9 * t);
                    let (x0, x1) = ((c.x - r - 1.0).max(0.0) as usize, ((c.x + r + 1.0) as usize).min(w - 1));
                    let (y0, y1) = ((c.y - r - 1.0).max(0.0) as usize, ((c.y + r + 1.0) as usize).min(h - 1));
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(c);
                            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                            let px = &mut a[y * w + x];
                            *px = px.max(cov);
                        }
                    }
                }
            }
        }
        let rgb = colour.map(|c| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8);
        let mut out = Vec::with_capacity(w * h * 4);
        for v in a {
            out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], (v * 255.0).round() as u8]);
        }
        out
    }
}
