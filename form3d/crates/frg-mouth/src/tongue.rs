use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::mesh::Mesh;
use crate::teeth::{smoothstep, Dentition};

const BIG: f32 = 80.0;
const UNDERCUT: f32 = 0.15;

/// The tongue's shape in millimetres. It keeps `clearance` from every lingual support line; its lateral border
/// sits `border_drop` below the lower occlusal level; `dorsum` is the dorsum's greatest height above the border,
/// `underside` the depth below it; `length` runs from the tip back; `flatness` is the dorsum's superellipse
/// exponent; `groove` the median sulcus depth; `tip_lift` raises the tip; `root_drop` lowers the back toward the
/// throat; `band` is the height of crown (from each occlusal reference) whose lingual faces bound the corridor;
/// `tip_radius` is the length of the rounded tip, an elliptic cap as wide as the corridor where it ends, held
/// inside the corridor where the incisors' lines meet.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TongueParams {
    pub clearance: f32,
    pub tip_radius: f32,
    pub border_drop: f32,
    pub dorsum: f32,
    pub underside: f32,
    pub length: f32,
    pub max_width: f32,
    pub flatness: f32,
    pub groove: f32,
    pub tip_lift: f32,
    pub root_drop: f32,
    pub band: f32,
    pub stations: u32,
    pub around: u32,
}

impl Default for TongueParams {
    fn default() -> Self {
        TongueParams {
            clearance: 0.4,
            tip_radius: 13.0,
            border_drop: 1.5,
            dorsum: 9.0,
            underside: 8.0,
            length: 55.0,
            max_width: 52.0,
            flatness: 2.6,
            groove: 0.8,
            tip_lift: 0.0,
            root_drop: 7.0,
            band: 4.0,
            stations: 48,
            around: 36,
        }
    }
}

/// A lingual support line: inside the corridor `normal . (x, z) <= offset`; `tooth` is the crown it touches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Support {
    pub tooth: u8,
    pub normal: [f32; 2],
    pub offset: f32,
}

/// The fitted tongue in the mouth frame (it rides the lower jaw): its mesh, per vertex its place from the tip (0)
/// to the root (1) and how dorsal it is (1 on the dorsum, 0 underneath), the corridor polygon in the bite plane
/// (x, z), the support lines that bound it, the border height, and the smallest clearance the border kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tongue {
    pub mesh: Mesh,
    pub along: Vec<f32>,
    pub dorsal: Vec<f32>,
    pub corridor: Vec<[f32; 2]>,
    pub supports: Vec<Support>,
    pub border_y: f32,
    pub clearance: f32,
}

fn cut(poly: &[Vec2], n: Vec2, c: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sp, sq) = (c - n.dot(p), c - n.dot(q));
        if sp >= 0.0 {
            out.push(p);
        }
        if (sp >= 0.0) != (sq >= 0.0) {
            out.push(p + (q - p) * (sp / (sp - sq)));
        }
    }
    out
}

fn span(poly: &[Vec2], z: f32) -> Option<(f32, f32)> {
    let mut xs = Vec::new();
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        if (p.y - z) * (q.y - z) <= 0.0 && p.y != q.y {
            xs.push(p.x + (q.x - p.x) * (z - p.y) / (q.y - p.y));
        }
    }
    let lo = xs.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = xs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    (hi > lo).then_some((lo, hi))
}

/// The lingual support lines of every crown: each tooth's line faces its own outward direction and touches the
/// most lingual point of the crown within `band` of its occlusal reference.
pub fn supports(d: &Dentition, band: f32) -> Vec<Support> {
    d.teeth
        .iter()
        .filter_map(|t| {
            let n = Vec2::new(t.axes[1][0], t.axes[1][2]).try_normalize()?;
            let top = t.top[1];
            let c = t
                .mesh
                .positions
                .iter()
                .filter(|p| if t.upper { p[1] >= top - 0.01 && p[1] <= top + band } else { p[1] <= top + 0.01 && p[1] >= top - band })
                .map(|p| n.dot(Vec2::new(p[0], p[2])))
                .fold(f32::INFINITY, f32::min);
            c.is_finite().then(|| Support { tooth: t.id, normal: n.to_array(), offset: c })
        })
        .collect()
}

/// The convex corridor bounded by the support lines, closed `behind` millimetres past the last lower tooth.
pub fn corridor(d: &Dentition, supports: &[Support], behind: f32) -> Vec<[f32; 2]> {
    let back = d.teeth.iter().filter(|t| !t.upper).flat_map(|t| t.contacts.iter().map(|c| c[2])).fold(0.0f32, f32::min) - behind;
    let mut poly = vec![Vec2::new(-BIG, back), Vec2::new(BIG, back), Vec2::new(BIG, BIG), Vec2::new(-BIG, BIG)];
    for s in supports {
        poly = cut(&poly, Vec2::from(s.normal), s.offset);
        if poly.len() < 3 {
            return Vec::new();
        }
    }
    poly.iter().map(|p| p.to_array()).collect()
}

impl Tongue {
    /// Fits a tongue into the corridor of `d`'s lingual crown support lines.
    pub fn fit(d: &Dentition, p: &TongueParams) -> Result<Tongue, String> {
        let lower: Vec<_> = d.teeth.iter().filter(|t| !t.upper).collect();
        if lower.is_empty() {
            return Err("a tongue needs lower teeth to bound it".into());
        }
        let sup = supports(d, p.band.max(0.5));
        let poly = corridor(d, &sup, 14.0);
        if poly.len() < 3 {
            return Err("the lingual support lines leave no corridor".into());
        }
        let poly2: Vec<Vec2> = poly.iter().map(|q| Vec2::from(*q)).collect();
        let border = lower.iter().map(|t| t.top[1]).sum::<f32>() / lower.len() as f32 - p.border_drop;
        let front_line = |x: f32| -> f32 {
            let mut best = f32::NEG_INFINITY;
            for i in 0..poly2.len() {
                let (a, b) = (poly2[i], poly2[(i + 1) % poly2.len()]);
                if (a.x - x) * (b.x - x) <= 0.0 && a.x != b.x {
                    best = best.max(a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x));
                }
            }
            best
        };
        let apex = front_line(0.0) - p.clearance;
        if !apex.is_finite() {
            return Err("the corridor does not cross the midline".into());
        }
        let z_back = poly2.iter().map(|q| q.y).fold(f32::INFINITY, f32::min);
        let half = |z: f32| -> (f32, f32) {
            let z = z.max(z_back + 1e-3);
            span(&poly2, z).map_or((0.0, 0.0), |(lo, hi)| (0.5 * (lo + hi), (0.5 * (hi - lo) - p.clearance).clamp(0.0, p.max_width * 0.5)))
        };
        let r = p.tip_radius.clamp(1.0, 0.5 * p.max_width);
        let tip = apex;
        let base = half(tip - r).1;
        let width = |z: f32| -> (f32, f32) {
            let (xc, hw) = half(z);
            if tip - z >= r {
                return (xc, hw);
            }
            let f = 1.0 - ((tip - z) / r).clamp(0.0, 1.0);
            (xc, hw.min(base * (1.0 - f * f).max(0.0).sqrt()))
        };
        let stations = p.stations.max(8) as usize;
        let around = p.around.max(8) as usize;
        let mut mesh = Mesh::default();
        let mut along = Vec::new();
        let mut dorsal = Vec::new();
        let mut starts = Vec::new();
        let ef = 2.0 / p.flatness.max(1.0);
        let mut worst = f32::INFINITY;
        fn pole(mesh: &mut Mesh, along: &mut Vec<f32>, dorsal: &mut Vec<f32>, q: Vec3, a: f32, dors: f32) -> u32 {
            mesh.positions.push(q.to_array());
            along.push(a);
            dorsal.push(dors);
            mesh.positions.len() as u32 - 1
        }
        let tip_pole = pole(&mut mesh, &mut along, &mut dorsal, Vec3::new(width(tip).0, border + 0.1 * p.dorsum + p.tip_lift, tip), 0.0, 0.5);
        for k in 1..stations {
            let a = (k as f32 / stations as f32).powf(1.25);
            let z = tip - a * p.length;
            let (xc, hw) = width(z);
            let top = p.dorsum * (0.3 + 0.7 * smoothstep(0.0, 0.45, a)) * (1.0 - 0.45 * smoothstep(0.7, 1.0, a));
            let under = p.underside * (0.35 + 0.65 * smoothstep(0.0, 0.4, a));
            let yb = border + p.tip_lift * (1.0 - smoothstep(0.0, 0.35, a)) - p.root_drop * smoothstep(0.55, 1.0, a).powi(2);
            starts.push(mesh.positions.len() as u32);
            for j in 0..around {
                let phi = std::f32::consts::TAU * j as f32 / around as f32;
                let (s, c) = phi.sin_cos();
                let (x, y, dors) = if s >= 0.0 {
                    let x = hw * c.signum() * c.abs().powf(ef);
                    let groove = p.groove * (-(x / (0.18 * hw.max(1.0))).powi(2)).exp() * s.powf(0.5);
                    (xc + x, yb + top * s.powf(ef) - groove, s.powf(0.5))
                } else {
                    (xc + hw * c * (1.0 + UNDERCUT * s), yb - under * (-s).powf(0.9), 0.0)
                };
                if (yb - y).abs() < 0.5 {
                    for sp in &sup {
                        let n = Vec2::from(sp.normal);
                        worst = worst.min(sp.offset - n.dot(Vec2::new(x, z)));
                    }
                }
                mesh.positions.push([x, y, z]);
                along.push(a);
                dorsal.push(dors);
            }
        }
        let end = tip - p.length;
        let root = Vec3::new(width(end).0, border - p.root_drop * 0.9, end - 1.0);
        let root_pole = pole(&mut mesh, &mut along, &mut dorsal, root, 1.0, 0.5);
        mesh.loft(&starts, around as u32, [Some(tip_pole), Some(root_pole)]);
        mesh.orient_outward();
        mesh.compute_normals();
        Ok(Tongue { mesh, along, dorsal, corridor: poly, supports: sup, border_y: border, clearance: worst })
    }
}
