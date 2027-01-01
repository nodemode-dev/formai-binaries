use std::cell::OnceCell;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::curve;
use crate::head::Head;
use crate::pigment::Pigment;
use crate::rng::{hash, Rng};
use crate::scalp::{vertex_normals, Binding};

/// Ribbon or card geometry for a renderer: per vertex position, normal, texture coordinates, alpha and linear
/// RGB colour, with triangle indices (head frame, metres).
#[derive(Debug, Clone, Default)]
pub struct Ribbons {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub alpha: Vec<f32>,
    pub colour: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Ribbons {
    /// Adds a strip along `spine` facing `facing` (per point), `width` per point, colour and alpha per point.
    pub fn strip(&mut self, spine: &[Vec3], facing: &[Vec3], width: &[f32], colour: [f32; 3], alpha: &[f32]) {
        let n = spine.len();
        if n < 2 {
            return;
        }
        let base = self.positions.len() as u32;
        for k in 0..n {
            let t = if k + 1 < n { spine[k + 1] - spine[k] } else { spine[k] - spine[k - 1] };
            let t = t.try_normalize().unwrap_or(Vec3::Y);
            let side = t.cross(facing[k]).try_normalize().unwrap_or(Vec3::X);
            let normal = side.cross(t).try_normalize().unwrap_or(facing[k]);
            let v = k as f32 / (n - 1) as f32;
            for (s, u) in [(-0.5f32, 0.0f32), (0.5, 1.0)] {
                self.positions.push((spine[k] + side * (s * width[k])).to_array());
                self.normals.push(normal.to_array());
                self.uvs.push([u, v]);
                self.alpha.push(alpha[k]);
                self.colour.push(colour);
            }
        }
        for k in 0..n as u32 - 1 {
            let (a, b, c, d) = (base + 2 * k, base + 2 * k + 1, base + 2 * k + 2, base + 2 * k + 3);
            self.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    pub fn append(&mut self, other: &Ribbons) {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.uvs.extend_from_slice(&other.uvs);
        self.alpha.extend_from_slice(&other.alpha);
        self.colour.extend_from_slice(&other.colour);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }
}

/// The head skin seen from the front (looking down -z): the frontmost skin point under a head-frame (x, y), its
/// binding to a head skin triangle and the skin normal there.
pub struct Frontal<'a> {
    head: &'a Head,
    normals: OnceCell<Vec<Vec3>>,
    triangles: Vec<u32>,
    lo: Vec2,
    step: Vec2,
    cells: Vec<Vec<u32>>,
}

const ACROSS: usize = 32;

impl<'a> Frontal<'a> {
    pub fn new(head: &'a Head, lo: Vec2, hi: Vec2) -> Frontal<'a> {
        let triangles: Vec<u32> = head
            .skin_triangles
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                let p = t.map(|v| head.skin[v as usize]);
                let (x0, x1) = (p[0].x.min(p[1].x).min(p[2].x), p[0].x.max(p[1].x).max(p[2].x));
                let (y0, y1) = (p[0].y.min(p[1].y).min(p[2].y), p[0].y.max(p[1].y).max(p[2].y));
                x1 >= lo.x && x0 <= hi.x && y1 >= lo.y && y0 <= hi.y
            })
            .map(|(i, _)| i as u32)
            .collect();
        let step = ((hi - lo) / ACROSS as f32).max(Vec2::splat(1e-9));
        let mut cells = vec![Vec::new(); ACROSS * ACROSS];
        for ti in &triangles {
            let [a, b, c] = head.skin_triangles[*ti as usize].map(|v| (head.skin[v as usize].truncate() - lo) / step);
            let least = (a.min(b).min(c) - 0.01).max(Vec2::ZERO).min(Vec2::splat(ACROSS as f32 - 1.0)).as_uvec2();
            let most = (a.max(b).max(c) + 0.01).max(Vec2::ZERO).min(Vec2::splat(ACROSS as f32 - 1.0)).as_uvec2();
            for j in least.y..=most.y {
                for i in least.x..=most.x {
                    cells[j as usize * ACROSS + i as usize].push(*ti);
                }
            }
        }
        Frontal { head, normals: OnceCell::new(), triangles, lo, step, cells }
    }

    fn over(&self, q: Vec2) -> &[u32] {
        let g = (q - self.lo) / self.step;
        let inside = g.cmpge(Vec2::ZERO).all() && g.cmplt(Vec2::splat(ACROSS as f32)).all();
        if inside { &self.cells[g.y as usize * ACROSS + g.x as usize] } else { &self.triangles }
    }

    fn found(&self, x: f32, y: f32) -> Option<(f32, u32, [f32; 3])> {
        let q = Vec2::new(x, y);
        let mut best: Option<(f32, u32, [f32; 3])> = None;
        for ti in self.over(q) {
            let t = self.head.skin_triangles[*ti as usize];
            let (a, b, c) = (self.head.skin[t[0] as usize], self.head.skin[t[1] as usize], self.head.skin[t[2] as usize]);
            let (a2, b2, c2) = (a.truncate(), b.truncate(), c.truncate());
            let d = (b2 - a2).perp_dot(c2 - a2);
            if d.abs() < 1e-14 {
                continue;
            }
            let u = (b2 - q).perp_dot(c2 - q) / d;
            let v = (c2 - q).perp_dot(a2 - q) / d;
            let w = 1.0 - u - v;
            if u < 0.0 || v < 0.0 || w < 0.0 {
                continue;
            }
            let z = u * a.z + v * b.z + w * c.z;
            if best.is_none_or(|b| z > b.0) {
                best = Some((z, *ti, [u, v, w]));
            }
        }
        best
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<(Vec3, Binding, Vec3)> {
        let (z, ti, bary) = self.found(x, y)?;
        let t = self.head.skin_triangles[ti as usize];
        let normals = self.normals.get_or_init(|| vertex_normals(&self.head.skin, &self.head.skin_triangles));
        let n = (normals[t[0] as usize] * bary[0] + normals[t[1] as usize] * bary[1] + normals[t[2] as usize] * bary[2]).try_normalize().unwrap_or(Vec3::Z);
        Some((Vec3::new(x, y, z), Binding { triangle: ti, bary }, n))
    }

    /// The frontmost depth under (x, y), if any skin is there.
    pub fn depth(&self, x: f32, y: f32) -> Option<f32> {
        self.found(x, y).map(|h| h.0)
    }
}

/// A brow style in millimetres on the brow chart of each side (u lateral from the eye's vertical line, v up from
/// the brow marker): the inner end, the arch peak and the tail, the brow's thickness at each, hairs per square
/// millimetre, hair length and angle (degrees from lateral, up positive) at the inner end, body and tail, how far
/// hairs lift off the skin (degrees), how much they bend back to it (0 to 1), jitter (0 to 1), root width (mm),
/// and the pigment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrowStyle {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub inner: [f32; 2],
    pub peak: [f32; 2],
    pub tail: [f32; 2],
    pub thickness: [f32; 3],
    pub density: f32,
    pub length: [f32; 3],
    pub angle: [f32; 3],
    #[serde(default)]
    pub lift: f32,
    #[serde(default)]
    pub bend: f32,
    #[serde(default)]
    pub jitter: f32,
    #[serde(default = "brow_width")]
    pub width: f32,
    #[serde(default)]
    pub pigment: Pigment,
    #[serde(default)]
    pub seed: u64,
}

fn brow_width() -> f32 {
    0.07
}

/// Grown brows: each hair's points (head frame, metres), its side (0 left, 1 right) and root binding to a head
/// skin triangle, its root radius (m) and colour, and the ribbon geometry with tapered silhouettes and vertex
/// alpha. `fibres` gives the hairs as strands for a strand renderer.
#[derive(Debug, Clone, Default)]
pub struct Brows {
    pub hairs: Vec<Vec<[f32; 3]>>,
    pub sides: Vec<u8>,
    pub bindings: Vec<Binding>,
    pub ribbons: Ribbons,
    pub radius: Vec<f32>,
    pub colours: Vec<[f32; 3]>,
}

impl Brows {
    /// The hairs as tapered strands of eight points each.
    pub fn fibres(&self) -> crate::fibre::Fibres {
        crate::strands::short_fibres(&self.hairs, &self.radius, &self.colours, 8)
    }

    /// These brows carried from `before` to `after`, two shapes of the same head (after a photo fit, a face
    /// sculpt or a body change): every hair rides its root triangle, and the ribbons are rebuilt.
    pub fn follow(&self, before: &Head, after: &Head) -> Brows {
        let hairs = crate::strands::carry(&self.hairs, &self.bindings, before, after);
        let mut ribbons = Ribbons::default();
        for (i, h) in hairs.iter().enumerate() {
            let spine: Vec<Vec3> = h.iter().map(|p| Vec3::from(*p)).collect();
            let n = spine.len();
            if n < 2 {
                continue;
            }
            let normal = self.bindings.get(i).and_then(|b| after.skin_triangles.get(b.triangle as usize)).map_or(Vec3::Z, |t| {
                let (a, b, c) = (after.skin[t[0] as usize], after.skin[t[1] as usize], after.skin[t[2] as usize]);
                (b - a).cross(c - a).normalize_or_zero()
            });
            let r = self.radius.get(i).copied().unwrap_or(3.5e-5);
            let width: Vec<f32> = (0..n).map(|k| 2.0 * r * (1.0 - (k as f32 / (n - 1) as f32).powf(1.5))).collect();
            let alpha: Vec<f32> = (0..n).map(|k| 0.95 - 0.6 * k as f32 / (n - 1) as f32).collect();
            ribbons.strip(&spine, &vec![normal; n], &width, self.colours.get(i).copied().unwrap_or([0.05; 3]), &alpha);
        }
        Brows { hairs, ribbons, ..self.clone() }
    }
}

fn profile(v: [f32; 3], s: f32) -> f32 {
    if s < 0.5 {
        v[0] + (v[1] - v[0]) * (s / 0.5)
    } else {
        v[1] + (v[2] - v[1]) * ((s - 0.5) / 0.5)
    }
}

const HAIR_POINTS: usize = 6;
const BROW_RADIUS: f32 = 0.00125;

impl BrowStyle {
    fn centres(&self) -> impl Fn(f32) -> Vec2 {
        let pts = [Vec2::from(self.inner), Vec2::from(self.peak), Vec2::from(self.tail)];
        let p3: Vec<Vec3> = pts.iter().map(|p| p.extend(0.0)).collect();
        let line = curve::spline(&p3, 16);
        let cum = curve::arc_lengths(&line);
        move |s| curve::at(&line, &cum, s * cum.last().copied().unwrap_or(0.0)).truncate()
    }

    /// Grows both brows on `head`.
    pub fn grow(&self, head: &Head) -> Result<Brows, String> {
        let mut out = Brows::default();
        let colour = self.pigment.coarse_colour();
        let centre = self.centres();
        for side in 0..2usize {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let origin = Vec2::new(head.anchors.eye[side][0], head.anchors.brow[side][1]);
            let to_head = |c: Vec2| origin + Vec2::new(sign * c.x, c.y) * 0.001;
            let corners = [self.inner, self.peak, self.tail].map(|c| to_head(Vec2::from(c)));
            let lo = corners.iter().fold(Vec2::splat(f32::INFINITY), |m, c| m.min(*c)) - Vec2::splat(0.02);
            let hi = corners.iter().fold(Vec2::splat(f32::NEG_INFINITY), |m, c| m.max(*c)) + Vec2::splat(0.02);
            let front = Frontal::new(head, lo, hi);
            let span: f32 = Vec2::from(self.inner).distance(Vec2::from(self.peak)) + Vec2::from(self.peak).distance(Vec2::from(self.tail));
            let mean_thick = (self.thickness[0] + 2.0 * self.thickness[1] + self.thickness[2]) / 4.0;
            let count = (span * mean_thick * self.density.max(0.0)).round() as usize;
            let mut rng = Rng::new(hash(self.seed, side as u64));
            for k in 0..count {
                let s = (k as f32 + rng.unit()) / count.max(1) as f32;
                let across = rng.signed();
                let thick = profile(self.thickness, s) * (1.0 - 0.6 * smooth_end(s));
                let c = centre(s) + Vec2::new(0.0, across * 0.5 * thick);
                let at = to_head(c);
                let Some((root, binding, normal)) = front.hit(at.x, at.y) else { continue };
                let jitter = self.jitter.clamp(0.0, 1.0);
                let angle = (profile(self.angle, s) - 14.0 * across + 18.0 * jitter * rng.signed()).to_radians();
                let length = 0.001 * profile(self.length, s) * (1.0 + 0.25 * jitter * rng.signed());
                let screen = Vec3::new(sign * angle.cos(), angle.sin(), 0.0);
                let along = (screen - normal * screen.dot(normal)).try_normalize().unwrap_or(Vec3::Y);
                let lift = self.lift.to_radians();
                let mut dir = (along * lift.cos() + normal * lift.sin()).normalize();
                let mut p = root + normal * 0.0002;
                let mut hair = vec![p];
                for _ in 1..HAIR_POINTS {
                    p += dir * (length / (HAIR_POINTS - 1) as f32);
                    dir = (dir - normal * (self.bend * 0.35)).try_normalize().unwrap_or(dir);
                    if let Some(d) = head.whole.distance_within(p, 0.0002).filter(|d| *d < 0.0002) {
                        p += head.whole.gradient(p) * (0.0002 - d);
                    }
                    hair.push(p);
                }
                let width: Vec<f32> = (0..HAIR_POINTS).map(|i| 0.001 * self.width * (1.0 - (i as f32 / (HAIR_POINTS - 1) as f32).powf(1.5))).collect();
                let alpha: Vec<f32> = (0..HAIR_POINTS).map(|i| 0.95 - 0.6 * i as f32 / (HAIR_POINTS - 1) as f32).collect();
                out.ribbons.strip(&hair, &[normal; HAIR_POINTS], &width, colour, &alpha);
                out.hairs.push(hair.iter().map(|q| q.to_array()).collect());
                out.sides.push(side as u8);
                out.bindings.push(binding);
                out.radius.push(BROW_RADIUS * self.width * (1.0 + 0.2 * jitter * rng.signed()));
                out.colours.push(colour.map(|c| c * (1.0 + 0.15 * rng.signed())));
            }
        }
        if out.hairs.is_empty() {
            return Err(format!("brow style {}: no hair landed on the head", self.name));
        }
        Ok(out)
    }
}

fn smooth_end(s: f32) -> f32 {
    let t = ((s - 0.8) / 0.2).clamp(0.0, 1.0);
    t * t
}
