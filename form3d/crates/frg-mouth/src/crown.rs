use std::collections::BTreeMap;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

const CROWNS: &str = include_str!("../data/crowns.json");
const WALL_RINGS: usize = 16;
const CAP_RINGS: usize = 8;
const TOP_RAMP: f32 = 0.3;

/// The eight tooth positions of a quadrant, from the midline back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToothKind {
    Central,
    Lateral,
    Canine,
    Premolar1,
    Premolar2,
    Molar1,
    Molar2,
    Molar3,
}

impl ToothKind {
    pub const ALL: [ToothKind; 8] = [
        ToothKind::Central,
        ToothKind::Lateral,
        ToothKind::Canine,
        ToothKind::Premolar1,
        ToothKind::Premolar2,
        ToothKind::Molar1,
        ToothKind::Molar2,
        ToothKind::Molar3,
    ];

    /// The position in the quadrant, 1 at the midline to 8 at the back.
    pub fn position(self) -> u8 {
        self as u8 + 1
    }

    pub fn name(self) -> &'static str {
        match self {
            ToothKind::Central => "central",
            ToothKind::Lateral => "lateral",
            ToothKind::Canine => "canine",
            ToothKind::Premolar1 => "premolar1",
            ToothKind::Premolar2 => "premolar2",
            ToothKind::Molar1 => "molar1",
            ToothKind::Molar2 => "molar2",
            ToothKind::Molar3 => "molar3",
        }
    }

    pub fn anterior(self) -> bool {
        matches!(self, ToothKind::Central | ToothKind::Lateral | ToothKind::Canine)
    }

    pub fn from_position(p: u8) -> Option<ToothKind> {
        ToothKind::ALL.get((p as usize).wrapping_sub(1)).copied()
    }
}

/// The two-digit FDI number of a tooth: quadrant 1 upper right, 2 upper left, 3 lower left, 4 lower right, then the
/// position from the midline.
pub fn fdi(upper: bool, left: bool, kind: ToothKind) -> u8 {
    let quadrant = match (upper, left) {
        (true, false) => 1,
        (true, true) => 2,
        (false, true) => 3,
        (false, false) => 4,
    };
    quadrant * 10 + kind.position()
}

/// What an FDI number names: (upper, left, kind).
pub fn parse_fdi(id: u8) -> Option<(bool, bool, ToothKind)> {
    let (q, p) = (id / 10, id % 10);
    let kind = ToothKind::from_position(p)?;
    match q {
        1 => Some((true, false, kind)),
        2 => Some((true, true, kind)),
        3 => Some((false, true, kind)),
        4 => Some((false, false, kind)),
        _ => None,
    }
}

/// One crown template: the default sizes and angles of the tooth and its shape as sections and occlusal relief.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Template {
    pub width: f32,
    pub depth: f32,
    pub exposed: f32,
    pub torque: f32,
    pub tip: f32,
    pub dome: f32,
    pub levels: Vec<[f32; 5]>,
    pub relief: Vec<[f32; 4]>,
}

#[derive(Deserialize)]
struct File {
    format: u32,
    kinds: BTreeMap<String, Template>,
}

/// The bundled crown templates by key (`upper_central`, `lower_molar1`, ...).
pub fn templates() -> &'static BTreeMap<String, Template> {
    static T: OnceLock<BTreeMap<String, Template>> = OnceLock::new();
    T.get_or_init(|| {
        let file: File = serde_json::from_str(CROWNS).unwrap_or(File { format: 0, kinds: BTreeMap::new() });
        if file.format == 1 {
            file.kinds
        } else {
            BTreeMap::new()
        }
    })
}

pub fn template(upper: bool, kind: ToothKind) -> Option<&'static Template> {
    templates().get(&format!("{}_{}", if upper { "upper" } else { "lower" }, kind.name()))
}

impl Template {
    /// The section at level `t`: (md half-width fraction, bl half-width fraction, outward shift, exponent).
    fn section(&self, t: f32) -> (f32, f32, f32, f32) {
        let l = &self.levels;
        let at = |r: &[f32; 5]| (r[1], r[2], r[3], r[4]);
        if l.is_empty() {
            return (1.0, 1.0, 0.0, 2.0);
        }
        if t <= l[0][0] {
            return at(&l[0]);
        }
        for w in l.windows(2) {
            if t <= w[1][0] {
                let f = (t - w[0][0]) / (w[1][0] - w[0][0]).max(1e-6);
                let (a, b) = (at(&w[0]), at(&w[1]));
                return (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f, a.3 + (b.3 - a.3) * f);
            }
        }
        at(&l[l.len() - 1])
    }

    fn relief(&self, p: Vec2) -> f32 {
        self.relief.iter().map(|r| r[2] * (-((p.x - r[0]).powi(2) + (p.y - r[1]).powi(2)) / (r[3] * r[3]).max(1e-6)).exp()).sum()
    }

    fn ring(&self, t: f32, theta: f32) -> Vec2 {
        let (md, bl, shift, n) = self.section(t);
        let (s, c) = theta.sin_cos();
        let e = 2.0 / n.max(0.5);
        Vec2::new(md * c.signum() * c.abs().powf(e), bl * s.signum() * s.abs().powf(e) + shift)
    }
}

/// A crown in its own frame (u toward distal, w outward, h rootward, millimetres): the occlusal reference (the
/// highest point) at h = 0 and the gum line at h = exposed. `level` is h over exposed per vertex; `cervix` is the
/// section at the gum line.
#[derive(Debug, Clone, Default)]
pub(crate) struct Crown {
    pub positions: Vec<Vec3>,
    pub level: Vec<f32>,
    pub indices: Vec<u32>,
    pub cervix: Vec<Vec3>,
}

pub(crate) fn crown(t: &Template, width: f32, depth: f32, exposed: f32, segments: usize) -> Crown {
    let n = segments.max(8);
    let t0 = t.levels.first().map_or(0.0, |l| l[0]);
    let t_end = t.levels.last().map_or(1.35, |l| l[0]).max(1.05);
    let thetas: Vec<f32> = (0..n).map(|j| std::f32::consts::TAU * j as f32 / n as f32).collect();
    let top: Vec<Vec2> = thetas.iter().map(|th| t.ring(t0, *th)).collect();
    let top_relief: Vec<f32> = top.iter().map(|p| t.relief(*p)).collect();
    let center = Vec2::new(0.0, t.section(t0).2);
    let mut pts: Vec<(Vec2, f32)> = Vec::new();
    let mut rings = Vec::new();
    let pole_top = pts.len() as u32;
    pts.push((center, t0 - t.relief(center) - t.dome));
    for m in (1..CAP_RINGS).rev() {
        let r = m as f32 / CAP_RINGS as f32;
        rings.push(pts.len() as u32);
        for p in &top {
            let q = center + (*p - center) * r;
            pts.push((q, t0 - t.relief(q) - t.dome * (1.0 - r * r)));
        }
    }
    for k in 0..WALL_RINGS {
        let f = k as f32 / (WALL_RINGS - 1) as f32;
        let tk = t0 + (t_end - t0) * f.powf(1.35);
        let ramp = (1.0 - (tk - t0) / TOP_RAMP).clamp(0.0, 1.0).powi(2);
        rings.push(pts.len() as u32);
        for (j, th) in thetas.iter().enumerate() {
            pts.push((t.ring(tk, *th), tk - ramp * top_relief[j]));
        }
    }
    let pole_bottom = pts.len() as u32;
    pts.push((Vec2::new(0.0, t.section(t_end).2), t_end));
    let t_min = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let span = (1.0 - t_min).max(1e-3);
    let level = |tv: f32| (tv - t_min) / span;
    let to_mm = |p: Vec2, tv: f32| Vec3::new(p.x * width * 0.5, p.y * depth * 0.5, level(tv) * exposed);
    let mut c = Crown {
        positions: pts.iter().map(|(p, tv)| to_mm(*p, *tv)).collect(),
        level: pts.iter().map(|(_, tv)| level(*tv)).collect(),
        cervix: thetas.iter().map(|th| to_mm(t.ring(1.0, *th), 1.0)).collect(),
        ..Default::default()
    };
    let mut m = crate::Mesh::default();
    m.loft(&rings, n as u32, [Some(pole_top), Some(pole_bottom)]);
    c.indices = m.indices;
    c
}
