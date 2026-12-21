use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::crown::ToothKind;
use crate::mesh::Mesh;

const STEP: f32 = 0.1;
const STATION: f32 = 0.4;
const FLOOR: f32 = 2.0;
const REACH: f32 = 8.0;
const WALL: usize = 10;
const LEVELS: [f32; 15] = [0.0, 0.08, 0.25, 0.5, 0.85, 1.0, 1.0, 1.0, 0.85, 0.5, 0.25, 0.08, 0.0, 0.0, 0.0];

/// The gingival cuff, in millimetres: the papilla between teeth rises toward the bite by `papilla` (front teeth)
/// or `papilla_posterior` (premolars and molars) of the exposed crown height; the margin sits `margin` outside
/// the crown; the walls are `thickness` thick; the fold is `vestibule` beyond the gum line (the lower arch's is
/// 0.8 of it); `zenith` moves the deepest point of each scallop toward distal as a fraction of the half-width;
/// the cuff runs `retromolar` past the last tooth.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GumParams {
    pub papilla: f32,
    pub papilla_posterior: f32,
    pub margin: f32,
    pub thickness: f32,
    pub vestibule: f32,
    pub zenith: f32,
    pub retromolar: f32,
}

impl Default for GumParams {
    fn default() -> Self {
        GumParams { papilla: 0.4, papilla_posterior: 0.28, margin: 0.15, thickness: 1.6, vestibule: 10.0, zenith: 0.12, retromolar: 3.0 }
    }
}

pub(crate) struct Placed {
    pub kind: ToothKind,
    pub center: Vec2,
    pub u: Vec2,
    pub half_width: f32,
    pub height: f32,
    pub cervix: Vec<Vec3>,
    pub arc: [f32; 2],
}

impl Placed {
    fn zenith(&self) -> f32 {
        self.cervix.iter().map(|c| c.y).sum::<f32>() / self.cervix.len().max(1) as f32
    }
}

fn crossings(poly: &[Vec3], a: Vec2, n: Vec2) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let m = poly.len();
    for i in 0..m {
        let (p, q) = (poly[i], poly[(i + 1) % m]);
        let (p2, q2) = (Vec2::new(p.x, p.z), Vec2::new(q.x, q.z));
        let e = q2 - p2;
        let den = n.perp_dot(e);
        if den.abs() < 1e-9 {
            continue;
        }
        let s = (p2 - a).perp_dot(n) / den;
        if !(0.0..=1.0).contains(&s) {
            continue;
        }
        let w = (p2 + e * s - a).dot(n);
        out.push((w, p.y + (q.y - p.y) * s));
    }
    out
}

fn fill(v: &mut [Option<f32>]) {
    let known: Vec<usize> = (0..v.len()).filter(|i| v[*i].is_some()).collect();
    if known.is_empty() {
        return;
    }
    for i in 0..v.len() {
        if v[i].is_some() {
            continue;
        }
        let prev = known.iter().rev().find(|k| **k < i).copied();
        let next = known.iter().find(|k| **k > i).copied();
        v[i] = match (prev, next) {
            (Some(a), Some(b)) => {
                let f = (i - a) as f32 / (b - a) as f32;
                Some(v[a].unwrap_or(0.0) + (v[b].unwrap_or(0.0) - v[a].unwrap_or(0.0)) * f)
            }
            (Some(a), None) => v[a],
            (None, Some(b)) => v[b],
            _ => None,
        };
    }
}

fn blur(v: &[f32], radius: usize) -> Vec<f32> {
    (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(radius), (i + radius).min(v.len() - 1));
            v[a..=b].iter().sum::<f32>() / (b - a + 1) as f32
        })
        .collect()
}

fn spread(v: &[f32], radius: usize, outer: bool) -> Vec<f32> {
    let pick = |a: f32, b: f32| if outer { a.max(b) } else { a.min(b) };
    let maxed: Vec<f32> = (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(radius), (i + radius).min(v.len() - 1));
            v[a..=b].iter().copied().fold(v[i], pick)
        })
        .collect();
    let smooth = blur(&blur(&maxed, radius), radius);
    smooth.iter().zip(v).map(|(s, r)| pick(*s, *r)).collect()
}

/// The cuff of one arch along its centre line `half` (the left half, mirrored for the right), around `teeth`.
pub(crate) fn build(half: &[Vec2], teeth: &[Placed], upper: bool, p: &GumParams) -> (Mesh, Vec<f32>) {
    if teeth.is_empty() || half.len() < 3 {
        return (Mesh::default(), Vec::new());
    }
    let n = half.len();
    let full: Vec<Vec2> = half.iter().skip(1).rev().map(|q| Vec2::new(-q.x, q.y)).chain(half.iter().copied()).collect();
    let mid = (n - 1) as f32;
    let reach = |side: f32| teeth.iter().filter(|t| t.arc[1] * side > 0.0).map(|t| t.arc[1].abs()).fold(5.0f32, f32::max) + p.retromolar;
    let (s0, s1) = (-reach(-1.0), reach(1.0));
    let count = ((s1 - s0) / STATION).ceil() as usize + 1;
    let rootward = if upper { 1.0 } else { -1.0 };
    let vestibule = if upper { p.vestibule } else { p.vestibule * 0.8 };
    let at = |s: f32| {
        let f = (s / STEP + mid).clamp(0.0, (full.len() - 2) as f32);
        let i = f as usize;
        let a = full[i] + (full[i + 1] - full[i]) * (f - i as f32);
        let t = (full[(i + 1).min(full.len() - 1)] - full[i.saturating_sub(1)]).normalize_or(Vec2::X);
        (a, Vec2::new(-t.y, t.x))
    };
    let pap = |t: &Placed| if t.kind.anterior() { p.papilla } else { p.papilla_posterior } * t.height;
    let boundary = |s: f32| -> f32 {
        let near: Vec<&Placed> = teeth.iter().filter(|t| (t.arc[0] - s).abs() < 0.25 || (t.arc[1] - s).abs() < 0.25 || (s.abs() < 0.25 + t.arc[0].abs() && t.kind == ToothKind::Central && t.arc[0].abs() < 1.0)).collect();
        let lone = if near.len() < 2 { 0.5 } else { 1.0 };
        near.iter().map(|t| t.zenith() - rootward * pap(t) * lone).sum::<f32>() / near.len().max(1) as f32
    };
    let mut margin: Vec<Option<f32>> = Vec::with_capacity(count);
    let mut base: Vec<Option<f32>> = Vec::with_capacity(count);
    let mut wmax: Vec<Option<f32>> = Vec::with_capacity(count);
    let mut wmin: Vec<Option<f32>> = Vec::with_capacity(count);
    let mut frames = Vec::with_capacity(count);
    for k in 0..count {
        let s = s0 + (s1 - s0) * k as f32 / (count - 1) as f32;
        let (a, nrm) = at(s);
        frames.push((a, nrm));
        let mut lo: Option<f32> = None;
        let mut hi: Option<f32> = None;
        for t in teeth {
            let d = a - t.center;
            if d.dot(t.u).abs() > t.half_width * 1.15 || d.length() > t.half_width + REACH {
                continue;
            }
            for (w, _) in crossings(&t.cervix, a, nrm) {
                hi = Some(hi.map_or(w, |h| h.max(w)));
                lo = Some(lo.map_or(w, |l| l.min(w)));
            }
        }
        wmax.push(hi);
        wmin.push(lo);
        let inside = teeth.iter().find(|t| (t.arc[0].abs() - 1e-4..=t.arc[1].abs() + 1e-4).contains(&s.abs()) && t.arc[1] * s >= 0.0);
        match inside {
            Some(t) => {
                let un = 2.0 * (s.abs() - t.arc[0].abs()) / (t.arc[1].abs() - t.arc[0].abs()).max(1e-3) - 1.0;
                let z = p.zenith.clamp(-0.6, 0.6);
                let (g, edge) = if un >= z { (((un - z) / (1.0 - z)).clamp(0.0, 1.0), t.arc[1]) } else { (((z - un) / (1.0 + z)).clamp(0.0, 1.0), t.arc[0]) };
                let edge = if t.kind == ToothKind::Central && edge == t.arc[0] { 0.0 } else { edge };
                let zen = t.zenith();
                let g = g.powf(2.2);
                margin.push(Some(zen + (boundary(edge) - zen) * g));
                base.push(Some(zen));
            }
            None => {
                margin.push(None);
                base.push(None);
            }
        }
    }
    fill(&mut margin);
    fill(&mut base);
    fill(&mut wmax);
    fill(&mut wmin);
    let margin: Vec<f32> = margin.into_iter().map(|v| v.unwrap_or(0.0)).collect();
    let base: Vec<f32> = blur(&blur(&base.into_iter().map(|v| v.unwrap_or(0.0)).collect::<Vec<_>>(), 5), 5);
    let raw_hi: Vec<f32> = wmax.into_iter().map(|v| v.unwrap_or(FLOOR).max(FLOOR)).collect();
    let raw_lo: Vec<f32> = wmin.into_iter().map(|v| v.unwrap_or(-FLOOR).min(-FLOOR)).collect();
    let wmax = spread(&raw_hi, 2, true);
    let wmin = spread(&raw_lo, 2, false);
    let wall_hi = spread(&raw_hi, WALL, true);
    let wall_lo = spread(&raw_lo, WALL, false);
    let mut mesh = Mesh::default();
    let mut level = Vec::new();
    let mut starts = Vec::with_capacity(count);
    let th = p.thickness.max(0.3);
    let m = p.margin;
    for k in 0..count {
        let (a, nrm) = frames[k];
        let (hi, lo, ym, yb) = (wmax[k], wmin[k], margin[k], base[k]);
        let (whi, wlo) = (wall_hi[k].max(hi), wall_lo[k].min(lo));
        let r = rootward;
        let ring: [(f32, f32); 15] = [
            (hi + m, ym),
            (hi + 0.45 * th, ym + r * 0.9),
            (0.5 * (hi + whi) + 0.8 * th, yb + r * 2.4),
            (whi + 1.05 * th, yb + r * 5.0),
            (whi + th, yb + r * (vestibule - 1.2)),
            (whi + 0.4 * th, yb + r * vestibule),
            ((whi + wlo) * 0.5, yb + r * (vestibule + 0.8)),
            (wlo - 0.4 * th, yb + r * vestibule),
            (wlo - th, yb + r * (vestibule - 1.2)),
            (wlo - 1.05 * th, yb + r * 5.0),
            (0.5 * (lo + wlo) - 0.8 * th, yb + r * 2.4),
            (lo - 0.45 * th, ym + r * 0.9),
            (lo - m, ym),
            (lo + 0.3 * (hi - lo), ym + r * 0.5),
            (lo + 0.7 * (hi - lo), ym + r * 0.5),
        ];
        starts.push(mesh.positions.len() as u32);
        for (j, (w, y)) in ring.iter().enumerate() {
            let q = a + nrm * *w;
            mesh.positions.push([q.x, *y, q.y]);
            level.push(LEVELS[j]);
        }
    }
    let mut cap = |ring: u32| {
        let c = (0..15).map(|j| Vec3::from(mesh.positions[(ring + j) as usize])).sum::<Vec3>() / 15.0;
        mesh.positions.push(c.to_array());
        level.push(0.6);
        mesh.positions.len() as u32 - 1
    };
    let c0 = cap(starts[0]);
    let c1 = cap(*starts.last().unwrap_or(&0));
    mesh.loft(&starts, 15, [Some(c0), Some(c1)]);
    mesh.orient_outward();
    mesh.compute_normals();
    (mesh, level)
}
