use std::collections::BTreeMap;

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

/// A helical offset along a lock: radius (m), turns per metre of travelled length, phase (turns), and the length
/// from the root over which the radius grows in (m).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Curl {
    pub radius: f32,
    pub frequency: f32,
    #[serde(default)]
    pub phase: f32,
    #[serde(default)]
    pub ramp: f32,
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
}

impl Guide {
    pub fn new(root: Binding, points: &[Vec3], lock: u32, hold: f32) -> Guide {
        Guide { root, points: points.iter().map(|p| p.to_array()).collect(), lock, hold, end: 1.0, pin: 0.0, curl: Curl::default(), thickness: 1.0, gather: 0.0, stagger: 0.0, tint: [Tint::default(); 4] }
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

/// How followers (the rendered fibres) are made from each guide: fibres per guide, the share kept (density),
/// clumping toward the guide at the tip (0 to 1.5), strays (0 to 2), a fibre width scale (0.2 to 3), how far the
/// lock fans across its tangent plane (fill, 0 to 1), the lock radius as a share of the guide spacing (spread),
/// and fine per-fibre waviness (frizz, 0 to 1).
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
}

impl Default for Followers {
    fn default() -> Self {
        Followers { children: 24, density: 1.0, clump: 0.3, flyaways: 0.3, radius_scale: 1.0, fill: 0.5, spread: 1.0, frizz: 0.0 }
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
}

fn width() -> f32 {
    WIDTH
}

/// The default fibre width at the root (metres).
pub const WIDTH: f32 = 7.0e-5;

impl Groom {
    pub fn new(name: &str) -> Groom {
        Groom { name: name.into(), guides: Vec::new(), centre: [0.0; 3], groups: Vec::new(), followers: Followers::default(), pigment: Pigment::default(), tip_lighten: 0.0, grey: 0.0, width: WIDTH, cuts: Vec::new(), fibre_ends: BTreeMap::new(), seed: 0 }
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
