use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::curve;
use crate::distance::Field;
use crate::edit::{apply, Context, Edit};
use crate::groom::{Curl, CurlShape, Followers, Groom, Guide, Plait, WIDTH};
use crate::head::{over_ear, Head};
use crate::pigment::Pigment;
use crate::rng::{hash, Rng};
use crate::scalp::Binding;
use crate::{MAX_GUIDES, SAMPLES};

const STEP: f32 = 0.004;
const REGION_SIGMA: f32 = 0.6;
const BODY_SKIN: f32 = 0.004;
const FACE_AVOID: f32 = 1.3;
const TAIL_BAND: f32 = 0.011;
const TAIL_FAN: f32 = 0.03;
const PUSH_PASSES: usize = 8;
const CHEEK_REACH: f32 = 1.4;
const PART_FADE: f32 = 0.03;
const PART_STEP: f32 = 0.008;
const PART_HALF: f32 = 0.003;
const PART_CLEAR: f32 = 0.006;
const LIFT_OVER: f32 = 0.045;
const CLIPPED: f32 = 0.08;
const DRAPE_FROM: f32 = 0.14;
const DRAPE_ROUNDS: usize = 5;
const DRAPE_PASSES: usize = 14;

fn one() -> f32 {
    1.0
}

fn d_volume() -> f32 {
    0.006
}

fn d_hold() -> f32 {
    0.08
}

fn d_width() -> f32 {
    WIDTH
}

fn d_guides() -> u32 {
    320
}

/// Hair length (metres) at six regions of the scalp; roots in between blend smoothly, which is how fades,
/// undercuts and layers are written.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lengths {
    pub front: f32,
    pub top: f32,
    pub crown: f32,
    pub side: f32,
    pub back: f32,
    pub nape: f32,
}

impl Lengths {
    pub fn even(l: f32) -> Lengths {
        Lengths { front: l, top: l, crown: l, side: l, back: l, nape: l }
    }

    /// The length at chart azimuth and elevation (radians): Gaussian weights by angle to each region's centre.
    pub fn at(&self, az: f32, el: f32) -> f32 {
        let dir = |a: f32, e: f32| Vec3::new(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
        let p = dir(az, el);
        let side = if az >= 0.0 { 90f32 } else { -90.0 };
        let regions = [
            (dir(0.0, 25f32.to_radians()), self.front),
            (dir(0.0, 75f32.to_radians()), self.top),
            (dir(std::f32::consts::PI, 55f32.to_radians()), self.crown),
            (dir(side.to_radians(), 5f32.to_radians()), self.side),
            (dir(std::f32::consts::PI, 10f32.to_radians()), self.back),
            (dir(std::f32::consts::PI, -40f32.to_radians()), self.nape),
        ];
        let (mut s, mut w) = (0.0f32, 0.0f32);
        for (c, l) in regions {
            let ang = p.dot(c).clamp(-1.0, 1.0).acos();
            let k = (-(ang / REGION_SIGMA).powi(2)).exp() + 1e-6;
            s += k * l;
            w += k;
        }
        s / w
    }
}

/// Where the hair parts: none, the centre, or a side part at an angle (degrees, positive to the body's left).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Part {
    #[default]
    None,
    Centre,
    Side {
        angle: f32,
    },
}

/// The main combing direction away from the part. `Up` combs as `Back` and lets the recipe's lift act on the top
/// only, so the sides lie down under brushed-up hair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flow {
    #[default]
    Down,
    Back,
    Forward,
    Up,
    Out,
}

/// A fringe: roots within `width` degrees of the front and `depth` degrees of elevation behind the hairline comb
/// forward and end `drop` metres below the brow line (negative above); `sweep` (-1 to 1) carries them to one side
/// and `curtain` parts them in the middle and sweeps each half outward.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fringe {
    pub width: f32,
    pub depth: f32,
    pub drop: f32,
    #[serde(default)]
    pub sweep: f32,
    #[serde(default)]
    pub curtain: bool,
}

/// A blunt cut: strands end where they pass below the plane `height` metres above the chin, rising `slope`
/// metres per metre toward the back (negative is longer in front).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hem {
    pub height: f32,
    #[serde(default)]
    pub slope: f32,
}

/// The lock texture a recipe gives every guide: a helix radius (m), turns per metre of hair, how much both vary
/// from lock to lock (0 to 1), the grow-in length (m), and as in `Curl` the start fraction, the tip scale and the
/// flatness (0 round to 1 a flat wave).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub radius: f32,
    pub frequency: f32,
    #[serde(default)]
    pub variance: f32,
    #[serde(default)]
    pub ramp: f32,
    #[serde(default)]
    pub start: f32,
    #[serde(default = "one")]
    pub tip: f32,
    #[serde(default)]
    pub flatness: f32,
}

impl Default for Texture {
    fn default() -> Self {
        Texture { radius: 0.0, frequency: 0.0, variance: 0.0, ramp: 0.0, start: 0.0, tip: 1.0, flatness: 0.0 }
    }
}

/// Hair gathered to one point of the head, given by chart azimuth and elevation (degrees): a ponytail hangs
/// `tail` metres from the band; a bun coils `tail` metres of hair into a knot of `size` metres radius.
/// Braids gather each side's hair to the point at `azimuth` (mirrored for the right side) and `elevation` and plait
/// it in three strands `width` metres across, one crossing every `period` metres, for `tail` metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Updo {
    Ponytail { azimuth: f32, elevation: f32, tail: f32, #[serde(default)] lift: f32 },
    Bun { azimuth: f32, elevation: f32, tail: f32, size: f32 },
    Braids { azimuth: f32, elevation: f32, tail: f32, width: f32, period: f32 },
}

/// The crown whorl: hair near the point at chart `azimuth` and `elevation` (degrees) turns round it within about
/// `radius` metres, by `strength` (0 to 1), clockwise seen from above unless `anticlockwise`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Whorl {
    pub azimuth: f32,
    pub elevation: f32,
    pub radius: f32,
    pub strength: f32,
    #[serde(default)]
    pub anticlockwise: bool,
}

fn d_whorl() -> Option<Whorl> {
    Some(Whorl { azimuth: 165.0, elevation: 58.0, radius: 0.03, strength: 0.45, anticlockwise: false })
}

/// A hairstyle as a recipe: the procedural cut, then edit records replayed in order. It grows the same on any
/// head `Head::from_body` makes, so one recipe serves MHR and MPFB2 and any shape of either.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "d_guides")]
    pub guides: u32,
    pub lengths: Lengths,
    #[serde(default)]
    pub part: Part,
    #[serde(default)]
    pub flow: Flow,
    #[serde(default)]
    pub fringe: Option<Fringe>,
    #[serde(default)]
    pub hem: Option<Hem>,
    #[serde(default)]
    pub texture: Texture,
    #[serde(default)]
    pub updo: Option<Updo>,
    #[serde(default = "d_whorl")]
    pub whorl: Option<Whorl>,
    #[serde(default = "d_volume")]
    pub volume: f32,
    #[serde(default)]
    pub lift: f32,
    #[serde(default = "one")]
    pub gravity: f32,
    #[serde(default)]
    pub locks: u32,
    #[serde(default = "d_hold")]
    pub hold: f32,
    #[serde(default)]
    pub followers: Followers,
    #[serde(default)]
    pub pigment: Pigment,
    #[serde(default)]
    pub tip_lighten: f32,
    #[serde(default)]
    pub grey: f32,
    #[serde(default = "d_width")]
    pub width: f32,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub edits: Vec<Edit>,
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn tangent(v: Vec3, n: Vec3) -> Vec3 {
    (v - n * v.dot(n)).try_normalize().unwrap_or(Vec3::ZERO)
}

struct Grower<'a> {
    head: &'a Head,
    recipe: &'a Recipe,
    centre: Vec3,
    brow_y: f32,
    chin_y: f32,
    half_width: f32,
    crown_z: f32,
    whorl_at: Option<Vec3>,
}

impl<'a> Grower<'a> {
    fn new(head: &'a Head, recipe: &'a Recipe) -> Grower<'a> {
        let a = &head.anchors;
        let half_width = head.skin.iter().map(|p| p.x.abs()).fold(0.0f32, f32::max).max(0.05);
        let mut g = Grower { head, recipe, centre: head.scalp.centre, brow_y: 0.5 * (a.brow[0][1] + a.brow[1][1]), chin_y: a.chin[1], half_width, crown_z: head.scalp.centre.z - 0.3 * half_width, whorl_at: None };
        g.whorl_at = recipe.whorl.map(|w| g.anchor(w.azimuth, w.elevation));
        g
    }

    fn surface_normal(&self, p: Vec3) -> Vec3 {
        self.head.whole.gradient(p)
    }

    fn in_fringe(&self, az: f32, el: f32, hairline_el: f32) -> bool {
        self.recipe.fringe.is_some_and(|f| az.to_degrees().abs() <= f.width && el <= hairline_el + f.depth.to_radians())
    }

    fn part_x(&self) -> Option<f32> {
        match self.recipe.part {
            Part::None => None,
            Part::Centre => Some(0.0),
            Part::Side { angle } => Some(self.half_width * angle.to_radians().sin()),
        }
    }

    /// Roots in pairs mirrored across the part, so followers, which take the way of the nearest guide, change sides
    /// along a straight line; with roots spread at random the part ran along the edges of their cells in a zigzag.
    fn part_pairs(&self) -> Vec<Binding> {
        let Some(x) = self.part_x() else { return Vec::new() };
        let scalp = &self.head.scalp;
        let mut out = Vec::new();
        let mut z = self.crown_z - 0.5 * PART_FADE + 0.002;
        while z < self.head.anchors.forehead[2] {
            let mut p = Vec3::new(x, self.centre.y + 0.2, z);
            while p.y > self.centre.y && self.head.whole.distance(p) > 0.0 {
                p.y -= 0.001;
            }
            let pair = [1.0f32, -1.0].map(|s| scalp.nearest(p + Vec3::X * (s * PART_HALF)));
            if p.y > self.centre.y && pair.iter().all(|b| scalp.density_at(b) > 0.2) {
                out.extend(pair);
            }
            z += PART_STEP;
        }
        out
    }

    /// Which way a root's hair falls (1 to the body's left, -1 to its right): by its side of the part where the
    /// part runs, else by its side of the head.
    fn side_of(&self, p: Vec3) -> f32 {
        let x = self.part_x().filter(|_| p.z > self.crown_z - 0.5 * PART_FADE).unwrap_or(0.0);
        if p.x >= x {
            1.0
        } else {
            -1.0
        }
    }

    fn comb(&self, p: Vec3, n: Vec3, fringe: bool, side: f32) -> Vec3 {
        let r = self.recipe;
        let radial = Vec3::new(p.x - self.centre.x, 0.0, p.z - self.centre.z).normalize_or_zero();
        let base = match r.flow {
            Flow::Down => Vec3::new(0.0, -1.0, -0.25) + radial * (1.5 * n.y.max(0.0)),
            Flow::Back | Flow::Up => {
                let behind = ((-n.z - 0.1) / 0.5).clamp(0.0, 1.0);
                (Vec3::new(0.0, -0.35, -1.0) + Vec3::Y * (1.6 * n.z.max(0.0))) * (1.0 - behind) + Vec3::NEG_Y * behind
            }
            Flow::Forward => Vec3::new(0.0, -0.3, 1.0) + Vec3::Y * (1.6 * (-n.z).max(0.0)),
            Flow::Out => n,
        };
        let mut v = base;
        if fringe {
            if let Some(f) = r.fringe {
                let side = if f.curtain { p.x.signum() * 0.9 } else { f.sweep };
                v = Vec3::new(side, -0.7, 1.0);
            }
        } else {
            if let Some(x) = self.part_x() {
                if p.y > self.centre.y - 0.01 {
                    let along = smoothstep(self.crown_z - 0.3 * PART_FADE, self.crown_z + 1.5 * PART_FADE, p.z);
                    let w = 1.4 * along * (-((p.x - x) / (0.6 * self.half_width)).powi(2)).exp();
                    v += Vec3::new(side * w, 0.0, 0.0);
                }
            }
            if matches!(r.flow, Flow::Down | Flow::Out) && p.z > self.centre.z && p.y > self.brow_y - 0.02 {
                let front = ((p.z - self.centre.z) / (0.7 * self.half_width)).clamp(0.0, 1.0);
                v += Vec3::new(side * 0.8, 0.25, -0.7) * (FACE_AVOID * front);
            }
            if let Some(w) = r.whorl {
                let c = self.whorl_at.unwrap_or(self.centre);
                let d = p - c;
                let dist = d.length();
                if dist < 3.0 * w.radius.max(1e-3) && w.strength > 0.0 {
                    let up = (c - self.centre).normalize_or_zero();
                    let turn = if w.anticlockwise { -1.0 } else { 1.0 };
                    let swirl = up.cross(d).normalize_or_zero() * turn;
                    let k = w.strength.clamp(0.0, 1.0) * (-(dist / w.radius.max(1e-3)).powi(2)).exp();
                    let swirl = swirl - n * swirl.dot(n);
                    v = v * (1.0 - 0.6 * k) + swirl * (0.9 * k * v.length().max(0.5));
                }
            }
        }
        tangent(v, n)
    }

    fn below_hem(&self, p: Vec3, fringe: bool) -> bool {
        if fringe {
            if let Some(f) = self.recipe.fringe {
                return p.y < self.brow_y - f.drop && p.z > self.centre.z;
            }
        }
        self.recipe.hem.is_some_and(|h| p.y < self.chin_y + h.height + h.slope * -(p.z - self.centre.z))
    }

    fn push_out(&self, mut q: Vec3, clearance: f32) -> Vec3 {
        let skin = BODY_SKIN + self.recipe.texture.radius.max(0.0);
        let (whole, body) = (&self.head.whole, &self.head.body);
        let near = |field: &Field, q: Vec3, least: f32| field.distance_within(q, least).filter(|d| *d < least);
        let mut off = near(whole, q, clearance);
        let mut below = None;
        for _ in 0..PUSH_PASSES {
            let before = q;
            if let Some(d) = off {
                q += whole.gradient(q) * (clearance - d);
                below = None;
            }
            if let Some(d) = below.unwrap_or_else(|| near(body, q, skin)) {
                q += body.gradient(q) * (skin - d);
            }
            if q == before {
                break;
            }
            (off, below) = (near(whole, q, clearance), None);
            if off.is_none_or(|d| d >= clearance - 2e-4) {
                let under = near(body, q, skin);
                if under.is_none_or(|d| d >= skin - 2e-4) {
                    break;
                }
                below = Some(under);
            }
        }
        q
    }

    fn strand(&self, p0: Vec3, n0: Vec3, len: f32, el: f32, fringe: bool) -> Vec<Vec3> {
        let r = self.recipe;
        let steps = ((len / STEP).ceil() as usize).clamp(SAMPLES, 400);
        let ds = len / steps as f32;
        let layer = ((el.to_degrees() + 40.0) / 120.0).clamp(0.0, 1.0);
        let full = r.volume * (0.3 + 0.7 * layer);
        let mut lift = r.lift.clamp(0.0, 1.0) * smoothstep(0.01, 0.03, len);
        if r.flow == Flow::Up {
            lift *= smoothstep(0.35, 0.8, n0.y);
        }
        let side = self.side_of(p0);
        let by_part = self.part_x().filter(|_| !fringe && p0.z > self.crown_z - PART_FADE).map_or(1.0, |x| smoothstep(0.0, 0.015, (p0.x - x).abs()));
        let mut t = (n0 * ((0.25 + 1.5 * lift) * (0.15 + 0.85 * by_part)) + self.comb(p0, n0, fringe, side)).try_normalize().unwrap_or(n0);
        let mut p = p0;
        let mut out = vec![p0];
        let mut ahead: Option<f32> = None;
        for k in 0..steps {
            let s = k as f32 * ds;
            let n = self.surface_normal(p);
            let near = (-self.head.whole.distance(p).max(0.0) / 0.03).exp();
            let mut pull = self.comb(p, n, fringe, side) * (0.9 * near) + Vec3::NEG_Y * (r.gravity * (s / 0.06).min(1.0) * (1.0 - 0.6 * lift));
            if !fringe && p.y < self.chin_y + 0.07 {
                let to = *ahead.get_or_insert(if p.z > self.ear_z() { 1.0 } else { -1.0 });
                pull += self.over_shoulder(p, to) * r.gravity;
            }
            t = (t + pull * (ds / 0.012)).try_normalize().unwrap_or(t);
            let clearance = self.clearance(s, len, full);
            let mut q = self.push_out(p + t * ds, clearance);
            if !fringe {
                q = self.push_out(self.off_face(q, side), clearance);
            }
            t = (q - p).try_normalize().unwrap_or(t);
            p = q;
            out.push(p);
            if k > 2 && (self.below_hem(p, fringe) || (len < CLIPPED || matches!(r.flow, Flow::Back | Flow::Up)) && over_ear(&self.head.anchors, p)) {
                break;
            }
        }
        if !fringe && len > DRAPE_FROM {
            self.drape(&mut out, len, full);
        }
        out
    }

    /// How far off the head hair is held `s` metres along a strand `len` long: the volume coming in over the first
    /// few centimetres, and room for the curl once it starts.
    fn clearance(&self, s: f32, len: f32, full: f32) -> f32 {
        let tex = &self.recipe.texture;
        let curl_from = tex.start.clamp(0.0, 0.95) * len;
        0.0012 + full * smoothstep(0.0, LIFT_OVER, s) + tex.radius.max(0.0) * smoothstep(curl_from, curl_from + 2.0 * LIFT_OVER, s)
    }

    /// Takes the corners out of a long strand where it met the ear or the shoulder: rounds of smoothing along the
    /// strand, each followed by pushing it back out, so it spans a bump the way hanging hair does instead of
    /// stepping over it. The root and its first centimetre stay as combed.
    fn drape(&self, path: &mut [Vec3], len: f32, full: f32) {
        let keep = 3;
        for _ in 0..DRAPE_ROUNDS {
            for _ in 0..DRAPE_PASSES {
                for i in keep..path.len().saturating_sub(1) {
                    path[i] = path[i] * 0.5 + (path[i - 1] + path[i + 1]) * 0.25;
                }
            }
            for (i, p) in path.iter_mut().enumerate().skip(keep) {
                *p = self.push_out(*p, self.clearance(i as f32 * STEP, len, full));
            }
        }
    }

    /// Keeps hair that is not a fringe out of the space in front of the face, between the temples from the brow
    /// line to below the chin: such a point is moved sideways to the nearer temple, so a deep side part sweeps
    /// across the forehead and falls beside the face, not over the eyes; it and hair beside the face out to 1.4
    /// temple widths also move back toward 2.5 cm behind the eyes, so seen from the side no hair hangs before the face.
    fn off_face(&self, q: Vec3, side: f32) -> Vec3 {
        let a = &self.head.anchors;
        let temple = 0.6 * self.half_width + 0.5 * (a.eye[0][0] - a.eye[1][0]).abs() * 0.5;
        let front = 0.5 * (a.eye[0][2] + a.eye[1][2]) - 0.025;
        if q.z < front || q.y > self.brow_y + 0.006 || q.y < self.chin_y - 0.03 || q.x.abs() >= CHEEK_REACH * temple {
            return q;
        }
        let depth = ((q.z - front) / 0.02).clamp(0.0, 1.0) * (((self.brow_y + 0.006) - q.y) / 0.015).clamp(0.0, 1.0);
        let beside = ((CHEEK_REACH * temple - q.x.abs()) / ((CHEEK_REACH - 1.0) * temple)).clamp(0.0, 1.0);
        let x = if q.x.abs() < temple { q.x + (side * temple - q.x) * depth } else { q.x };
        let aside = ((x.abs() / temple - 0.8) / 0.2).clamp(0.0, 1.0);
        Vec3::new(x, q.y, q.z - (q.z - front) * depth * beside * aside)
    }

    fn ear_z(&self) -> f32 {
        0.5 * (self.head.anchors.ear[0][2] + self.head.anchors.ear[1][2])
    }

    /// The pull that takes hair coming down on a shoulder over its front (`to` 1) or its back (-1), and in toward
    /// the neck where it hangs wide, instead of letting it run out along the shoulder: strongest where the surface
    /// below faces up, gone once the hair hangs down the chest or back.
    fn over_shoulder(&self, p: Vec3, to: f32) -> Vec3 {
        let near = 1.0 - smoothstep(0.03, 0.15, self.head.body.distance(p));
        if near <= 0.0 {
            return Vec3::ZERO;
        }
        let flat = smoothstep(0.1, 0.6, self.head.body.gradient(p).y);
        let wide = smoothstep(0.9, 1.5, p.x.abs() / self.half_width);
        Vec3::new(-p.x.signum() * 1.1 * wide, 0.0, 1.7 * to) * (near * flat)
    }

    fn anchor(&self, azimuth: f32, elevation: f32) -> Vec3 {
        let (a, e) = (azimuth.to_radians(), elevation.to_radians());
        let dir = Vec3::new(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
        self.surface_along(dir)
    }

    fn surface_along(&self, dir: Vec3) -> Vec3 {
        let mut r = 0.3f32;
        while r > 0.01 && self.head.whole.distance(self.centre + dir * r) > 0.0 {
            r -= 0.001;
        }
        self.centre + dir * r
    }

    /// The strand of an updo, its hold (the length up to the band for a ponytail, all of it for a bun) and where
    /// its band is.
    fn updo(&self, p0: Vec3, n0: Vec3, updo: &Updo) -> (Vec<Vec3>, f32, Option<Vec3>) {
        if let Updo::Braids { azimuth, elevation, tail, width, .. } = *updo {
            let side = if p0.x >= 0.0 { 1.0 } else { -1.0 };
            let tied = Updo::Ponytail { azimuth: azimuth * side, elevation, tail, lift: -0.3 };
            return self.gathered(p0, n0, &tied, (0.3 * width / TAIL_BAND).min(1.0), 0.0);
        }
        self.gathered(p0, n0, updo, 1.0, 1.0)
    }

    fn gathered(&self, p0: Vec3, n0: Vec3, updo: &Updo, band_scale: f32, fan_scale: f32) -> (Vec<Vec3>, f32, Option<Vec3>) {
        let (az, el, tail) = match *updo {
            Updo::Ponytail { azimuth, elevation, tail, .. } | Updo::Bun { azimuth, elevation, tail, .. } | Updo::Braids { azimuth, elevation, tail, .. } => (azimuth, elevation, tail),
        };
        let a = self.anchor(az, el);
        let da = (a - self.centre).normalize();
        let mut out = vec![p0, p0 + n0 * 0.002];
        let mut p = *out.last().unwrap_or(&p0);
        for _ in 0..200 {
            if p.distance(a) < 1.5 * STEP {
                break;
            }
            let n = self.surface_normal(p);
            let toward = a - p;
            let dir = (toward - n * toward.dot(n)).try_normalize().unwrap_or_else(|| toward.normalize_or_zero());
            p = self.push_out(p + dir * STEP, 0.0025);
            out.push(p);
        }
        out.push(a + da * 0.0025);
        let band = *out.last().unwrap_or(&a);
        let to_band = curve::length(&out);
        let out_dir = da;
        let hold = match *updo {
            Updo::Ponytail { lift, .. } => {
                let mut rng = Rng::derive(self.recipe.seed, hash(p0.x.to_bits() as u64, p0.z.to_bits() as u64));
                let u = out_dir.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
                let v = u.cross(out_dir);
                let spot = rng.disc() * (TAIL_BAND * band_scale);
                let fan = rng.disc() * (TAIL_FAN * fan_scale);
                let mut axis = band;
                let mut t = (out_dir + Vec3::Y * lift).normalize();
                let n = ((tail / STEP) as usize).max(8);
                for k in 0..n {
                    let s = k as f32 * STEP;
                    t = (t + Vec3::NEG_Y * (self.recipe.gravity * (s / 0.05).min(1.0)) * (STEP / 0.012)).normalize();
                    axis += t * STEP;
                    let f = (s / tail.max(1e-3)).min(1.0);
                    let spread = spot * (1.0 - 0.5 * f) + fan * f;
                    out.push(self.push_out(axis + u * spread.x + v * spread.y, 0.002));
                }
                to_band / curve::length(&out).max(1e-6)
            }
            Updo::Bun { size, .. } => {
                let u = out_dir.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
                let v = out_dir.cross(u);
                let mut rng = Rng::derive(self.recipe.seed, hash(p0.x.to_bits() as u64, p0.y.to_bits() as u64));
                let phase = rng.unit() * std::f32::consts::TAU;
                let turns_len = std::f32::consts::TAU * size;
                let n = ((tail / STEP) as usize).max(8);
                for k in 0..n {
                    let s = k as f32 * STEP;
                    let ang = phase + std::f32::consts::TAU * s / turns_len;
                    let shrink = 1.0 - 0.45 * (s / tail.max(1e-3));
                    let lift = size * (0.55 + 0.5 * (s / tail.max(1e-3)));
                    out.push(band + out_dir * lift + (u * ang.cos() + v * ang.sin()) * size * shrink);
                }
                1.0
            }
            Updo::Braids { .. } => 1.0,
        };
        (out, hold, Some(band))
    }
}

/// A gathered strand's stations with one exactly at its band, which the hold then reaches. The way to the band and
/// the tail are thinned on their own, so the turn at the band is kept: thinned as one path, a strand that doubles
/// back there (hair from the crown down to a lower band, then out and down) lost the start of its tail and its
/// stations ran in a straight line through the head; and stations spread over the whole strand straddled the band,
/// so the tail turned about a point short of it.
fn tied(path: &[Vec3], band: Vec3) -> (Vec<Vec3>, f32) {
    let kb = (0..path.len()).min_by(|a, b| path[*a].distance_squared(band).total_cmp(&path[*b].distance_squared(band))).unwrap_or(0);
    let n = SAMPLES - 1;
    if kb == 0 || kb + 1 >= path.len() {
        let pts = curve::resample(&advancing(path, 0.5 * STEP), SAMPLES);
        return (pts, 0.0);
    }
    let mut to_band = advancing(&path[..=kb], 0.5 * STEP);
    match to_band.len() {
        0 | 1 => to_band.push(path[kb]),
        m => to_band[m - 1] = path[kb],
    }
    let tail = advancing(&path[kb..], 0.5 * STEP);
    let (a, b) = (curve::length(&to_band), curve::length(&tail));
    if to_band.len() < 2 || tail.len() < 2 || a + b <= 0.0 {
        return (curve::resample(&advancing(path, 0.5 * STEP), SAMPLES), 0.0);
    }
    let k = ((a / (a + b)) * n as f32).round().clamp(1.0, (n - 3) as f32) as usize;
    let mut pts = curve::resample(&to_band, k + 1);
    pts.extend(curve::resample(&tail, n - k + 1).into_iter().skip(1));
    let cum = curve::arc_lengths(&pts);
    let hold = (cum[k] / cum[n].max(1e-9) + 1e-4).min(1.0);
    (pts, hold)
}

/// The points of `path` that each lie at least `step` from the last one kept and do not turn back on it, so a
/// path that hesitates (round the band of an updo) leaves no folded or empty span.
fn advancing(path: &[Vec3], step: f32) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(path.len());
    for p in path {
        match out.len() {
            0 => out.push(*p),
            n => {
                let last = out[n - 1];
                let d = *p - last;
                let forward = if n >= 2 { (last - out[n - 2]).normalize_or_zero().dot(d.normalize_or_zero()) > -0.2 } else { true };
                if d.length() >= step && forward {
                    out.push(*p);
                }
            }
        }
    }
    if out.len() < 2 {
        return path.to_vec();
    }
    out
}

impl Recipe {
    /// Grows this recipe on `head`: roots spread over the scalp, each strand combed by the flow and part, held off
    /// the head by the volume, turned down by gravity and cut by the hem or fringe line, the texture's curl set
    /// per lock, then the recipe's edits replayed.
    pub fn grow(&self, head: &Head) -> Result<Groom, String> {
        let count = (self.guides as usize).clamp(1, MAX_GUIDES);
        let g = Grower::new(head, self);
        let scalp = &head.scalp;
        let pairs = if matches!(self.updo, None | Some(Updo::Braids { .. })) { g.part_pairs() } else { Vec::new() };
        let mut roots = scalp.sample(count.saturating_sub(pairs.len()).max(1), hash(self.seed, 0x6007));
        if !pairs.is_empty() && count > 4 * pairs.len() {
            let line: Vec<Vec3> = pairs.iter().map(|b| scalp.point(b)).collect();
            roots.retain(|b| line.iter().all(|q| q.distance(scalp.point(b)) > PART_CLEAR));
            roots.extend(pairs);
        }
        let a = &head.anchors;
        let hairline_y = 0.5 * (a.brow[0][1] + a.brow[1][1]) + 0.95 * a.lower_face();
        let hairline_el = (hairline_y - g.centre.y).atan2((a.forehead[2] - g.centre.z).abs().max(0.02));
        let mut groom = Groom::new(&self.name);
        groom.centre = g.centre.to_array();
        groom.followers = self.followers;
        groom.pigment = self.pigment;
        groom.tip_lighten = self.tip_lighten;
        groom.grey = self.grey;
        groom.width = self.width;
        groom.seed = self.seed;
        for (i, b) in roots.iter().enumerate() {
            let p0 = scalp.point(b);
            let n0 = scalp.normal(b);
            let (az, el) = scalp.chart(p0);
            let mut rng = Rng::derive(self.seed, i as u64);
            let fringe = g.in_fringe(az, el, hairline_el);
            let (path, hold, band) = match &self.updo {
                Some(u) => g.updo(p0, n0, u),
                None => {
                    let len = self.lengths.at(az, el) * (1.0 + 0.05 * rng.signed());
                    let len = if fringe { len.max(0.03) } else { len };
                    (g.strand(p0, n0, len.max(0.001), el, fringe), self.hold, None)
                }
            };
            let (pts, hold) = match band {
                Some(band) if hold < 1.0 => tied(&path, band),
                _ => (curve::resample(&advancing(&path, 0.5 * STEP), SAMPLES), hold),
            };
            let mut guide = Guide::new(*b, &pts, i as u32, hold.max(self.hold));
            if let Some(Updo::Braids { width, period, .. }) = self.updo {
                let a = az.abs().to_degrees();
                let strand = if a < 65.0 { 0 } else if a < 125.0 { 1 } else { 2 };
                guide.plait = Some(Plait { start: (hold + 0.02).min(0.95), strand, width, period });
            }
            groom.guides.push(guide);
        }
        let locks = if self.locks == 0 { groom.guides.len() } else { self.locks as usize };
        groom.assign_locks(locks, hash(self.seed, 0x10C5));
        let tex = self.texture;
        if tex.radius > 0.0 && tex.frequency > 0.0 {
            for gd in groom.guides.iter_mut() {
                let mut rng = Rng::derive(hash(self.seed, 0xC021), gd.lock as u64);
                let v = tex.variance.clamp(0.0, 1.0);
                let coherent = 1.0 - 0.85 * tex.flatness.clamp(0.0, 1.0);
                gd.curl = Curl { radius: tex.radius * (1.0 + 0.4 * v * rng.signed()), frequency: tex.frequency * (1.0 + 0.3 * v * rng.signed()), phase: coherent * rng.unit(), ramp: if tex.ramp > 0.0 { tex.ramp } else { 0.015 } };
                gd.shape = CurlShape { start: (tex.start + 0.06 * v * rng.signed()).clamp(0.0, 0.95), tip: tex.tip, flatness: tex.flatness, ..Default::default() };
            }
        }
        let ctx = Context::of(head);
        for e in &self.edits {
            apply(&mut groom, e, &ctx)?;
        }
        groom.check()?;
        Ok(groom)
    }
}
