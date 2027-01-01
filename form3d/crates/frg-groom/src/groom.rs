use std::collections::{BTreeMap, BTreeSet};

use glam::{Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::pigment::Pigment;
use crate::rng::Rng;
use crate::scalp::Binding;
use crate::{MAX_GUIDES, SAMPLES};

fn one() -> f32 {
    1.0
}

fn half() -> f32 {
    0.5
}

/// A helical offset along a lock: radius (m), turns per metre of hair, phase (turns), and the length over which
/// the radius grows in (m) once the curl starts. Where it starts and how it is shaped is the guide's `CurlShape`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Curl {
    pub radius: f32,
    pub frequency: f32,
    #[serde(default)]
    pub phase: f32,
    #[serde(default)]
    pub ramp: f32,
}

/// How a lock's curl is laid along it: `start`, the fraction of the length kept as combed before the curl
/// begins; `tip`, the radius scale at the tip (1 keeps it); `flatness`, from a round helix (0) to a wave in one
/// plane (1); `left`, wound the other way; `keep_length` (the default), the hair keeps its length and draws up
/// as it curls, where without it the curl is added on the hanging hair and lengthens it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurlShape {
    #[serde(default)]
    pub start: f32,
    #[serde(default = "one")]
    pub tip: f32,
    #[serde(default)]
    pub flatness: f32,
    #[serde(default)]
    pub left: bool,
    #[serde(default = "yes")]
    pub keep_length: bool,
}

fn yes() -> bool {
    true
}

impl Default for CurlShape {
    fn default() -> Self {
        CurlShape { start: 0.0, tip: 1.0, flatness: 0.0, left: false, keep_length: true }
    }
}

impl CurlShape {
    pub fn mix(&self, other: &CurlShape, w: f32) -> CurlShape {
        let w = w.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * w;
        CurlShape {
            start: lerp(self.start, other.start),
            tip: lerp(self.tip, other.tip),
            flatness: lerp(self.flatness, other.flatness),
            left: if w >= 0.5 { other.left } else { self.left },
            keep_length: if w >= 0.5 { other.keep_length } else { self.keep_length },
        }
    }
}

impl Curl {
    pub fn is_none(&self) -> bool {
        self.radius <= 0.0 || self.frequency <= 0.0
    }

    pub fn mix(&self, other: &Curl, w: f32) -> Curl {
        let w = w.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * w;
        if self.is_none() {
            return Curl { radius: other.radius * w, ..*other };
        }
        Curl { radius: lerp(self.radius, other.radius), frequency: lerp(self.frequency, other.frequency), phase: lerp(self.phase, other.phase), ramp: lerp(self.ramp, other.ramp) }
    }

    /// A named curl and its shape: `blowout` (a soft bend), `waves` (loose S waves in a plane), `beach` (looser
    /// waves), `hollywood` (big rounded curls), `curls` (defined curls), `ringlets` (spirals), `coils` (tight
    /// coils) and `kinks` (very tight coils with flattened turns), each starting a little way down the hair.
    pub fn preset(name: &str) -> Option<(Curl, CurlShape)> {
        let c = |radius: f32, frequency: f32, start: f32, ramp: f32, tip: f32, flatness: f32| (Curl { radius, frequency, phase: 0.0, ramp }, CurlShape { start, tip, flatness, ..Default::default() });
        Some(match name {
            "blowout" => c(0.012, 2.5, 0.45, 0.06, 1.2, 0.6),
            "waves" => c(0.011, 6.5, 0.12, 0.05, 0.9, 0.75),
            "beach" => c(0.014, 5.0, 0.2, 0.06, 1.1, 0.55),
            "hollywood" => c(0.016, 6.0, 0.3, 0.05, 1.15, 0.2),
            "curls" => c(0.009, 14.0, 0.05, 0.03, 0.9, 0.1),
            "ringlets" => c(0.007, 18.0, 0.08, 0.025, 0.85, 0.0),
            "coils" => c(0.0035, 45.0, 0.0, 0.008, 0.9, 0.05),
            "kinks" => c(0.0022, 80.0, 0.0, 0.004, 1.0, 0.45),
            _ => return None,
        })
    }

    /// The names `preset` knows.
    pub const PRESETS: [&'static str; 8] = ["blowout", "waves", "beach", "hollywood", "curls", "ringlets", "coils", "kinks"];
}

/// A key colour (linear RGB) painted onto a zone of a lock with a weight (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Tint {
    pub colour: [f32; 3],
    pub weight: f32,
}

/// The zones a tint paints: near the root, the middle, the tip, or accent fibres scattered through the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Root,
    Mid,
    Tip,
    Accent,
    All,
}

/// One guide: its root binding, `SAMPLES` stations in the head frame (metres, the first at the root), its lock,
/// the hold (fraction of the length held near the root in dynamics), and the per-lock values edits paint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub root: Binding,
    pub points: Vec<[f32; 3]>,
    pub lock: u32,
    pub hold: f32,
    #[serde(default = "one")]
    pub end: f32,
    #[serde(default)]
    pub pin: f32,
    #[serde(default)]
    pub curl: Curl,
    #[serde(default = "one")]
    pub thickness: f32,
    #[serde(default)]
    pub gather: f32,
    #[serde(default)]
    pub stagger: f32,
    #[serde(default)]
    pub tint: [Tint; 4],
    #[serde(default)]
    pub plait: Option<Plait>,
    #[serde(default)]
    pub shape: CurlShape,
}

/// A three-strand plait along a lock: from `start` (a fraction of the length) the lock is strand `strand` (0 to
/// 2) of a plait `width` metres across that crosses over once every `period` metres of hair; its followers keep
/// to the guides of their own strand.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Plait {
    pub start: f32,
    pub strand: u32,
    pub width: f32,
    pub period: f32,
}

impl Guide {
    pub fn new(root: Binding, points: &[Vec3], lock: u32, hold: f32) -> Guide {
        Guide { root, points: points.iter().map(|p| p.to_array()).collect(), lock, hold, end: 1.0, pin: 0.0, curl: Curl::default(), thickness: 1.0, gather: 0.0, stagger: 0.0, tint: [Tint::default(); 4], plait: None, shape: CurlShape::default() }
    }

    pub fn stations(&self) -> Vec<Vec3> {
        self.points.iter().map(|p| Vec3::from(*p)).collect()
    }

    pub fn set_stations(&mut self, p: &[Vec3]) {
        self.points = p.iter().map(|q| q.to_array()).collect();
    }

    pub fn length(&self) -> f32 {
        crate::curve::length(&self.stations())
    }

    pub fn root_point(&self) -> Vec3 {
        Vec3::from(self.points[0])
    }
}

/// A named mask over guides; edits can be limited to one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockGroup {
    pub name: String,
    pub guides: Vec<u32>,
}

/// How followers (the rendered fibres) are made: with a scalp, roots spread over it at `per_cm2` strands per
/// square centimetre (0 gives `children` per guide), each interpolated from the nearby guides that comb the same
/// way, then gathered into clumps. `density` keeps a share; `clump` (0 to 1.5) pulls each fibre toward its clump,
/// rising from the root by `clump_profile` (0 at the tips only, 1 from the root) and varied by `clump_noise`;
/// `clumps` sets how many clumps (0: one per guide); `sub_clumps` per clump with their own pull `sub_clump`;
/// `plies` (2 or 3) winds each clump into that many plies at `twist` turns per metre of hair (twists, ropes);
/// `rope` (metres, 0 for none) holds every fibre of a clump inside a cylinder of that radius round the clump past
/// the first few centimetres, rounded at the tip, so locs and twists read as ropes.
/// `keep` (0 to 1) holds each fibre to the lock of its nearest guide: at 1 it follows no guide and joins no clump of
/// another lock, so the grooves between locks stay open.
/// `flyaways` (0 to 2) and `frizz` (0 to 1) are sparse and fine; `radius_scale` scales the fibre width (0.2 to 3);
/// without a scalp, `fill` and `spread` shape the fan of each guide's followers across its root.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Followers {
    pub children: u32,
    #[serde(default = "one")]
    pub density: f32,
    #[serde(default)]
    pub clump: f32,
    #[serde(default)]
    pub flyaways: f32,
    #[serde(default = "one")]
    pub radius_scale: f32,
    #[serde(default = "half")]
    pub fill: f32,
    #[serde(default = "one")]
    pub spread: f32,
    #[serde(default)]
    pub frizz: f32,
    #[serde(default)]
    pub per_cm2: f32,
    #[serde(default)]
    pub clumps: u32,
    #[serde(default)]
    pub clump_profile: f32,
    #[serde(default = "noise")]
    pub clump_noise: f32,
    #[serde(default)]
    pub sub_clumps: u32,
    #[serde(default)]
    pub sub_clump: f32,
    #[serde(default)]
    pub plies: u32,
    #[serde(default)]
    pub twist: f32,
    #[serde(default)]
    pub rope: f32,
    #[serde(default, skip_serializing_if = "none")]
    pub keep: f32,
}

fn noise() -> f32 {
    0.3
}

fn none(x: &f32) -> bool {
    *x == 0.0
}

impl Default for Followers {
    fn default() -> Self {
        Followers { children: 24, density: 1.0, clump: 0.3, flyaways: 0.3, radius_scale: 1.0, fill: 0.5, spread: 1.0, frizz: 0.0, per_cm2: 0.0, clumps: 0, clump_profile: 0.0, clump_noise: 0.3, sub_clumps: 0, sub_clump: 0.0, plies: 0, twist: 0.0, rope: 0.0, keep: 0.0 }
    }
}

/// A sweep that cut strays: sphere centres along a path and their radius (metres, head frame).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sweep {
    pub path: Vec<[f32; 3]>,
    pub radius: f32,
}

impl Sweep {
    /// The first arc fraction of `p` that lies inside the sweep, if any.
    pub fn first_inside(&self, p: &[Vec3]) -> Option<f32> {
        let cum = crate::curve::arc_lengths(p);
        let total = *cum.last()?;
        if total <= 0.0 {
            return None;
        }
        let r2 = self.radius * self.radius;
        let inside = |q: Vec3| -> bool {
            if self.path.len() == 1 {
                return q.distance_squared(Vec3::from(self.path[0])) <= r2;
            }
            self.path.windows(2).any(|w| {
                let (a, b) = (Vec3::from(w[0]), Vec3::from(w[1]));
                let ab = b - a;
                let t = if ab.length_squared() > 0.0 { ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
                (a + ab * t).distance_squared(q) <= r2
            })
        };
        p.iter().enumerate().skip(1).find(|(_, q)| inside(**q)).map(|(i, _)| (cum[i - 1] / total).max(0.02))
    }
}

/// A groom: guides, lock groups, how followers are made, colour, and the per-fibre cuts that edits recorded.
/// `growth`, when it has a value (0 to 1) for every scalp vertex, thins the scalp's own density, so an undercut or a
/// bare patch stays bare; `across_face` lets hair fall before the face (a fringe over the eyes, a beard), where
/// `fibres_on` otherwise parts it to the temples; `gone` lists the guides an edit removed and `plucked` the fibre ids:
/// both stay counted, so later records still name the same guides, and neither grows hair.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Groom {
    pub name: String,
    pub guides: Vec<Guide>,
    #[serde(default)]
    pub centre: [f32; 3],
    #[serde(default)]
    pub groups: Vec<LockGroup>,
    #[serde(default)]
    pub followers: Followers,
    #[serde(default)]
    pub pigment: Pigment,
    #[serde(default)]
    pub tip_lighten: f32,
    #[serde(default)]
    pub grey: f32,
    #[serde(default = "width")]
    pub width: f32,
    #[serde(default)]
    pub cuts: Vec<Sweep>,
    #[serde(default)]
    pub fibre_ends: BTreeMap<u32, f32>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub growth: Vec<f32>,
    #[serde(default, skip_serializing_if = "off")]
    pub across_face: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub gone: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub plucked: BTreeSet<u32>,
}

fn off(x: &bool) -> bool {
    !*x
}

fn width() -> f32 {
    WIDTH
}

/// The default fibre width at the root (metres).
pub const WIDTH: f32 = 7.0e-5;

impl Groom {
    pub fn new(name: &str) -> Groom {
        Groom { name: name.into(), guides: Vec::new(), centre: [0.0; 3], groups: Vec::new(), followers: Followers::default(), pigment: Pigment::default(), tip_lighten: 0.0, grey: 0.0, width: WIDTH, cuts: Vec::new(), fibre_ends: BTreeMap::new(), seed: 0, growth: Vec::new(), across_face: false, gone: BTreeSet::new(), plucked: BTreeSet::new() }
    }

    /// Whether an edit removed guide `i`.
    pub fn is_gone(&self, i: usize) -> bool {
        self.gone.contains(&(i as u32))
    }

    /// Checks the guide count, the station count and that every value is finite.
    pub fn check(&self) -> Result<(), String> {
        if self.guides.len() > MAX_GUIDES {
            return Err(format!("{} guides, at most {MAX_GUIDES}", self.guides.len()));
        }
        for (i, g) in self.guides.iter().enumerate() {
            if g.points.len() != SAMPLES {
                return Err(format!("guide {i} has {} stations, not {SAMPLES}", g.points.len()));
            }
            if g.points.iter().flatten().any(|x| !x.is_finite()) {
                return Err(format!("guide {i} has a value that is not finite"));
            }
        }
        Ok(())
    }

    /// Azimuth and elevation (radians) of `p` about the groom's chart centre.
    pub fn chart(&self, p: Vec3) -> (f32, f32) {
        let d = p - Vec3::from(self.centre);
        (d.x.atan2(d.z), d.y.atan2((d.x * d.x + d.z * d.z).sqrt()))
    }

    pub fn group(&self, name: &str) -> Option<&LockGroup> {
        self.groups.iter().find(|g| g.name == name)
    }

    /// Groups the guides into `count` locks of neighbouring roots: farthest-point seeds, then nearest seed.
    pub fn assign_locks(&mut self, count: usize, seed: u64) {
        let n = self.guides.len();
        if n == 0 {
            return;
        }
        let count = count.clamp(1, n);
        let roots: Vec<Vec3> = self.guides.iter().map(|g| g.root_point()).collect();
        let mut seeds = vec![Rng::new(seed).below(n)];
        let mut best: Vec<f32> = roots.iter().map(|r| r.distance(roots[seeds[0]])).collect();
        while seeds.len() < count {
            let (k, _) = best.iter().enumerate().fold((0, -1.0f32), |m, (i, d)| if *d > m.1 { (i, *d) } else { m });
            seeds.push(k);
            for (i, r) in roots.iter().enumerate() {
                best[i] = best[i].min(r.distance(roots[k]));
            }
        }
        for (i, g) in self.guides.iter_mut().enumerate() {
            let lock = seeds.iter().enumerate().min_by(|a, b| roots[i].distance_squared(roots[*a.1]).total_cmp(&roots[i].distance_squared(roots[*b.1]))).map_or(0, |s| s.0);
            g.lock = lock as u32;
        }
    }

    /// The mean distance from each root to its nearest neighbouring root (metres).
    pub fn spacing(&self) -> f32 {
        let roots: Vec<Vec3> = self.guides.iter().map(|g| g.root_point()).collect();
        if roots.len() < 2 {
            return 0.01;
        }
        let total: f32 = roots.iter().enumerate().map(|(i, r)| roots.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, q)| r.distance(*q)).fold(f32::INFINITY, f32::min)).sum();
        total / roots.len() as f32
    }
}

/// A round brush on the head (metres, head frame) with a soft edge: `falloff` 0 is hard, 1 fades from the centre.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Brush {
    pub centre: [f32; 3],
    pub radius: f32,
    #[serde(default = "half")]
    pub falloff: f32,
}

impl Brush {
    pub fn weight(&self, d: f32) -> f32 {
        if d >= self.radius {
            return 0.0;
        }
        let inner = self.radius * (1.0 - self.falloff.clamp(0.0, 1.0));
        if d <= inner {
            return 1.0;
        }
        let t = ((d - inner) / (self.radius - inner).max(1e-9)).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

/// Which side of the head a section keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Both,
    Left,
    Right,
}

/// A section of the scalp by the roots' chart: elevation band (degrees), side and front or back half.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Section {
    #[serde(default)]
    pub min_elevation: Option<f32>,
    #[serde(default)]
    pub max_elevation: Option<f32>,
    #[serde(default)]
    pub side: Side,
    #[serde(default)]
    pub front: Option<bool>,
}

/// Which guides an edit touches and how much: a brush by root, a lock group, a section and an explicit list,
/// multiplied together; nothing set means every guide at full weight.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Selection {
    #[serde(default)]
    pub brush: Option<Brush>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub section: Option<Section>,
    #[serde(default)]
    pub guides: Option<Vec<u32>>,
    #[serde(default)]
    pub invert: bool,
}

impl Selection {
    pub fn all() -> Selection {
        Selection::default()
    }

    pub fn group(name: &str) -> Selection {
        Selection { group: Some(name.into()), ..Default::default() }
    }

    pub fn section(section: Section) -> Selection {
        Selection { section: Some(section), ..Default::default() }
    }

    /// The weight of every guide of `groom` (0 to 1).
    pub fn weights(&self, groom: &Groom) -> Vec<f32> {
        let group = self.group.as_ref().map(|name| groom.group(name).map(|g| g.guides.clone()).unwrap_or_default());
        groom
            .guides
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let root = g.root_point();
                let mut w = 1.0f32;
                if let Some(b) = &self.brush {
                    w *= b.weight(root.distance(Vec3::from(b.centre)));
                }
                if let Some(list) = &group {
                    w *= if list.contains(&(i as u32)) { 1.0 } else { 0.0 };
                }
                if let Some(list) = &self.guides {
                    w *= if list.contains(&(i as u32)) { 1.0 } else { 0.0 };
                }
                if let Some(s) = &self.section {
                    let (az, el) = groom.chart(root);
                    let el = el.to_degrees();
                    let keep = s.min_elevation.is_none_or(|m| el >= m)
                        && s.max_elevation.is_none_or(|m| el <= m)
                        && match s.side {
                            Side::Both => true,
                            Side::Left => az >= 0.0,
                            Side::Right => az <= 0.0,
                        }
                        && s.front.is_none_or(|f| (az.abs() <= std::f32::consts::FRAC_PI_2) == f);
                    w *= if keep { 1.0 } else { 0.0 };
                }
                if self.invert {
                    1.0 - w
                } else {
                    w
                }
            })
            .collect()
    }
}

/// A camera's view of the head frame for screen-space tools: a column-major view-projection matrix from the
/// head frame to clip space, and the viewport size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub matrix: [f32; 16],
    pub width: f32,
    pub height: f32,
}

impl View {
    pub fn new(matrix: Mat4, width: f32, height: f32) -> View {
        View { matrix: matrix.to_cols_array(), width, height }
    }

    /// Pixel position (origin top left) and depth (0 to 1) of `p`, or None behind the camera.
    pub fn project(&self, p: Vec3) -> Option<(Vec2, f32)> {
        let c = Mat4::from_cols_array(&self.matrix) * p.extend(1.0);
        if c.w <= 1e-9 {
            return None;
        }
        let ndc = c.truncate() / c.w;
        Some((Vec2::new((ndc.x + 1.0) * 0.5 * self.width, (1.0 - ndc.y) * 0.5 * self.height), ndc.z))
    }
}
