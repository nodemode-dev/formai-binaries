use glam::{Vec2, Vec3};

use crate::curve;
use crate::groom::Groom;
use crate::pigment::GREY;
use crate::rng::{hash, Rng};
use crate::scalp::{closest_on_triangle, Scalp};

const CHEEK_REACH: f32 = 1.4;
const LEAST_CLEAR: f32 = 0.0005;

/// How fibres are generated: points per fibre, the share of each guide's followers made (a level of detail,
/// 0 to 1), and whether the guides themselves are added as fibres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FibreOptions {
    pub samples: usize,
    pub lod: f32,
    pub guides: bool,
}

impl Default for FibreOptions {
    fn default() -> Self {
        FibreOptions { samples: 32, lod: 1.0, guides: false }
    }
}

/// Rendered fibres, each `samples` points long (head frame, metres): per point a radius (m) and a linear RGB
/// colour; per fibre its root texture coordinates, lock, guide, a stable id (guide times 1024 plus child), its
/// end as a fraction of its uncut length, and whether it is a guide.
#[derive(Debug, Clone, Default)]
pub struct Fibres {
    pub samples: usize,
    pub points: Vec<[f32; 3]>,
    pub radius: Vec<f32>,
    pub colour: Vec<[f32; 3]>,
    pub root_uv: Vec<[f32; 2]>,
    pub lock: Vec<u32>,
    pub guide: Vec<u32>,
    pub id: Vec<u32>,
    pub end: Vec<f32>,
    pub is_guide: Vec<bool>,
}

/// The largest number of followers per guide (fibre ids leave room for 1024).
pub const MAX_CHILDREN: u32 = 1000;

impl Fibres {
    pub fn count(&self) -> usize {
        self.id.len()
    }

    pub fn fibre(&self, i: usize) -> &[[f32; 3]] {
        &self.points[i * self.samples..(i + 1) * self.samples]
    }

    /// Each fibre as a polyline, for a viewport's strands.
    pub fn strips(&self) -> Vec<Vec<[f32; 3]>> {
        (0..self.count()).map(|i| self.fibre(i).to_vec()).collect()
    }

    /// Pushes every fibre out of the head and body (refit against the character), keeping each span's length.
    pub fn refit(&mut self, ctx: &crate::edit::Context) {
        let s = self.samples;
        for i in 0..self.count() {
            let mut pts: Vec<Vec3> = self.points[i * s..(i + 1) * s].iter().map(|p| Vec3::from(*p)).collect();
            crate::edit::refit(&mut pts, ctx);
            for (k, p) in pts.iter().enumerate() {
                self.points[i * s + k] = p.to_array();
            }
        }
    }

    /// As `refit`, until nothing is left in the skin: `refit` twice, then any point still under 0.5 mm is moved
    /// straight out. Keeping each span's length can leave a point in a thin place such as an ear.
    pub fn push_out(&mut self, ctx: &crate::edit::Context) {
        self.refit(ctx);
        self.refit(ctx);
        let s = self.samples.max(1);
        for (_, p) in self.points.iter_mut().enumerate().filter(|(k, _)| k % s != 0) {
            let mut q = Vec3::from(*p);
            for f in [ctx.field, ctx.body, ctx.field].into_iter().flatten() {
                let d = f.distance(q);
                if d < LEAST_CLEAR {
                    q += f.gradient(q) * (LEAST_CLEAR - d);
                }
            }
            *p = q.to_array();
        }
    }

    /// The fibres whose index satisfies `keep`, as a new set.
    pub fn filtered(&self, keep: impl Fn(usize) -> bool) -> Fibres {
        let mut out = Fibres { samples: self.samples, ..Default::default() };
        for i in (0..self.count()).filter(|i| keep(*i)) {
            let r = i * self.samples..(i + 1) * self.samples;
            out.points.extend_from_slice(&self.points[r.clone()]);
            out.radius.extend_from_slice(&self.radius[r.clone()]);
            out.colour.extend_from_slice(&self.colour[r]);
            out.root_uv.push(self.root_uv[i]);
            out.lock.push(self.lock[i]);
            out.guide.push(self.guide[i]);
            out.id.push(self.id[i]);
            out.end.push(self.end[i]);
            out.is_guide.push(self.is_guide[i]);
        }
        out
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// The fibres of `groom`: each guide's curve (cut at its end) resampled smoothly, its lock curl added as a helix
/// in the guide's rotation-minimising frame (angle by travelled length, radius growing in by the chord from the
/// root), then followers placed in that frame round the curled axis, fanned across the scalp's tangent plane by
/// `fill`, drawn in toward the tip by clump and gather, with strays, frizz, trim stagger, cuts, scissors ends,
/// the 1 - 0.92 t^4 taper and colour from the pigment, tip lightening, grey and the four tint zones.
pub fn fibres(groom: &Groom, scalp: Option<&Scalp>, opts: &FibreOptions) -> Fibres {
    if let Some(s) = scalp {
        return crate::follow::grow(groom, s, opts);
    }
    let samples = crate::follow::samples_for(groom, opts.samples);
    let f = groom.followers;
    let children = ((f.children.min(MAX_CHILDREN) as f32) * opts.lod.clamp(0.0, 1.0)).round() as u32;
    let spacing = groom.spacing();
    let lock_radius = (0.6 * spacing * f.spread).max(1e-4);
    let base = groom.pigment.colour();
    let tip = groom.pigment.lightened(groom.tip_lighten).colour();
    let centre = Vec3::from(groom.centre);
    let mut out = Fibres { samples, ..Default::default() };
    for (gi, g) in groom.guides.iter().enumerate().filter(|(i, _)| !groom.is_gone(*i)) {
        let stations = g.stations();
        let axis = curve::smooth_resample(&stations, samples);
        let root = axis[0];
        let normal = scalp.map_or_else(|| (root - centre).try_normalize().unwrap_or(Vec3::Y), |s| s.normal(&g.root));
        let frames = curve::frames(&axis, normal);
        let cum = curve::arc_lengths(&axis);
        let len = *cum.last().unwrap_or(&0.0);
        let curled: Vec<Vec3> = crate::coil::curl_path(&axis, &frames, &g.curl, &g.shape, samples);
        let uv = scalp.map_or_else(|| {
            let d = root - centre;
            [0.5 + d.x.atan2(d.z) / std::f32::consts::TAU, 0.5 + d.y.atan2((d.x * d.x + d.z * d.z).sqrt()) / std::f32::consts::PI]
        }, |s| s.uv(root));
        let nearby: Vec<[Vec3; 3]> = scalp.map_or_else(Vec::new, |s| {
            let reach = 3.0 * lock_radius + 0.01;
            s.triangles.iter().map(|t| t.map(|v| s.positions[v as usize])).filter(|t| ((t[0] + t[1] + t[2]) / 3.0).distance(root) < reach).collect()
        });
        let seat = |q: Vec3| -> Vec3 {
            let mut best = (f32::INFINITY, Vec3::ZERO);
            for t in &nearby {
                let w = closest_on_triangle(q, t[0], t[1], t[2]);
                let at = t[0] * w[0] + t[1] * w[1] + t[2] * w[2];
                let d = at.distance_squared(q);
                if d < best.0 {
                    best = (d, at - q);
                }
            }
            if best.0.is_finite() {
                best.1
            } else {
                Vec3::ZERO
            }
        };
        let first = if opts.guides { 0 } else { 1 };
        for child in first..=children {
            let id = gi as u32 * 1024 + child;
            let mut rng = Rng::derive(hash(groom.seed, 0xF1B2), id as u64);
            if (child > 0 && rng.unit() > f.density) || groom.plucked.contains(&id) {
                continue;
            }
            let is_guide = child == 0;
            let disc = if is_guide { Vec2::ZERO } else { rng.disc() * lock_radius };
            let along = (frames[0].t - normal * frames[0].t.dot(normal)).try_normalize().unwrap_or(frames[0].n);
            let across = normal.cross(along);
            let spot = along * (disc.x * (1.0 - 0.85 * f.fill.clamp(0.0, 1.0))) + across * disc.y;
            let offset = Vec2::new(spot.dot(frames[0].n), spot.dot(frames[0].b));
            let slide = frames[0].t * spot.dot(frames[0].t);
            let clump = f.clump.clamp(0.0, 1.5);
            let gather = 1.0 - g.gather.clamp(-1.0, 1.0);
            let stray = !is_guide && rng.unit() < 0.04 * f.flyaways;
            let stray_dir = Vec2::new(rng.signed(), rng.signed()).normalize_or_zero();
            let stray_amp = 0.015 * f.flyaways * rng.range(0.3, 1.0);
            let frizz_amp = 0.0025 * f.frizz * rng.range(0.4, 1.0);
            let frizz_freq = rng.range(35.0, 70.0);
            let frizz_phase = rng.unit();
            let path: Vec<Vec3> = curled
                .iter()
                .zip(&frames)
                .zip(&cum)
                .map(|((p, fr), s)| {
                    let t = if len > 0.0 { s / len } else { 0.0 };
                    let k = ((1.0 - clump * smoothstep(0.1, 1.0, t)) * gather).max(-0.4);
                    let mut o = offset * k;
                    if stray {
                        o += stray_dir * stray_amp * t * t;
                    }
                    if frizz_amp > 0.0 {
                        let a = std::f32::consts::TAU * (frizz_freq * s + frizz_phase);
                        o += Vec2::new(a.cos(), a.sin()) * frizz_amp * smoothstep(0.0, 0.2, t);
                    }
                    *p + fr.n * o.x + fr.b * o.y + slide * k
                })
                .collect();
            let shift = if is_guide { Vec3::ZERO } else { seat(path[0]) };
            let path: Vec<Vec3> = path.iter().map(|p| *p + shift).collect();
            let mut end = g.end;
            if !is_guide {
                end *= 1.0 - 0.2 * g.stagger.clamp(0.0, 1.0) * rng.unit();
                if stray {
                    end *= rng.range(0.5, 1.0);
                }
            }
            if let Some(e) = groom.fibre_ends.get(&id) {
                end = end.min(*e);
            }
            for c in &groom.cuts {
                if let Some(fr) = c.first_inside(&curve::truncate(&path, end)) {
                    end *= fr;
                }
            }
            let pts = curve::truncate(&path, end.clamp(0.01, 1.0));
            let grey = rng.unit() < groom.grey;
            let accent = rng.unit() < 0.25;
            let width = groom.width * f.radius_scale * g.thickness;
            for (k, p) in pts.iter().enumerate() {
                let t = k as f32 / (samples - 1) as f32;
                out.points.push(p.to_array());
                out.radius.push(width * (1.0 - 0.92 * t.powi(4)));
                let mut c = if grey { GREY } else { mix(base, tip, t.powf(1.5)) };
                let zone = [1.0 - smoothstep(0.1, 0.35, t), 0.0, smoothstep(0.6, 0.9, t), if accent { 1.0 } else { 0.0 }];
                let zone = [zone[0], (1.0 - zone[0] - zone[2]).max(0.0), zone[2], zone[3]];
                for (z, tint) in g.tint.iter().enumerate() {
                    if tint.weight > 0.0 {
                        c = mix(c, tint.colour, tint.weight * zone[z]);
                    }
                }
                out.colour.push(c);
            }
            out.root_uv.push(uv);
            out.lock.push(g.lock);
            out.guide.push(gi as u32);
            out.id.push(id);
            out.end.push(end);
            out.is_guide.push(is_guide);
        }
    }
    out
}

/// The fibres of `groom` grown on `head`'s scalp, then kept off the eyes and out of the head and the upper body:
/// points in front of the face between the temples, from 4 mm under the brow line to below the chin, move toward
/// the nearer temple (a fringe above the brows stays) and back to 2.5 cm behind the eyes, as do points beside the
/// face out to 1.4 temple widths, so hair falls beside the face and not before it seen from the side; then every
/// point after the root is pushed out of both
/// distance fields to 1.5 mm, keeping each span's length, so interpolated and clumped fibres rest on the head,
/// shoulders and back as their guides do. A groom that may cross the face (`Groom::across_face`) is only pushed out.
pub fn fibres_on(groom: &Groom, head: &crate::head::Head, opts: &FibreOptions) -> Fibres {
    let mut f = fibres(groom, Some(&head.scalp), opts);
    let a = &head.anchors;
    let half_width = head.skin.iter().map(|p| p.x.abs()).fold(0.0f32, f32::max).max(0.05);
    let temple = 0.6 * half_width + 0.25 * (a.eye[0][0] - a.eye[1][0]).abs();
    let front = 0.5 * (a.eye[0][2] + a.eye[1][2]) - 0.025;
    let brow = 0.5 * (a.brow[0][1] + a.brow[1][1]) - 0.004;
    for p in f.points.iter_mut().filter(|_| !groom.across_face) {
        if p[2] < front || p[1] > brow || p[1] < a.chin[1] - 0.03 || p[0].abs() >= CHEEK_REACH * temple {
            continue;
        }
        let depth = ((p[2] - front) / 0.005).clamp(0.0, 1.0) * ((brow - p[1]) / 0.008).clamp(0.0, 1.0);
        let beside = ((CHEEK_REACH * temple - p[0].abs()) / ((CHEEK_REACH - 1.0) * temple)).clamp(0.0, 1.0);
        if p[0].abs() < temple {
            let side = if p[0] >= 0.0 { 1.0 } else { -1.0 };
            p[0] += (side * temple - p[0]) * depth;
        }
        let aside = ((p[0].abs() / temple - 0.8) / 0.2).clamp(0.0, 1.0);
        p[2] -= (p[2] - front) * depth * beside * aside;
    }
    let ctx = crate::edit::Context { field: Some(&head.whole), body: Some(&head.body), capsules: &[] };
    if groom.across_face {
        f.push_out(&ctx);
    } else {
        f.refit(&ctx);
    }
    f
}
