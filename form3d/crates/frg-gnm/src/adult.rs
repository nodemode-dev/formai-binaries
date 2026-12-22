use glam::{DVec3, Vec3};
use serde::Serialize;

use crate::face::IDENTITY_LIMIT;
use crate::pack::{Component, GnmModel};

/// One facial proportion that growth changes: its value on GNM's mean face, how far one standard deviation of GNM's
/// identity space moves it, and which way it lies on a child's face (-1 smaller, 1 larger). Heights are along the
/// head's up axis, widths and lengths between GNM's head_sparse_68 landmarks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AdultMeasure {
    pub name: &'static str,
    pub mean: f64,
    pub spread: f64,
    pub child: f64,
}

/// The proportions the adult range is measured by: the eye line's height over the head's, the face's height (nasion
/// to chin) over the head's, the face's height over its width, the eye opening's width over the face's, and the
/// nose's length and projection over the face's width.
pub const ADULT_MEASURES: [AdultMeasure; 6] = [
    AdultMeasure { name: "eye line height / head height", mean: 0.501, spread: 0.015, child: -1.0 },
    AdultMeasure { name: "face height / head height", mean: 0.530, spread: 0.015, child: -1.0 },
    AdultMeasure { name: "face height / face width", mean: 0.792, spread: 0.045, child: -1.0 },
    AdultMeasure { name: "eye width / face width", mean: 0.180, spread: 0.011, child: 1.0 },
    AdultMeasure { name: "nose length / face width", mean: 0.364, spread: 0.026, child: -1.0 },
    AdultMeasure { name: "nose projection / face width", mean: 0.098, spread: 0.018, child: -1.0 },
];
/// The furthest any one proportion may lie toward a child's, in spreads from the mean.
pub const ADULT_MEASURE_LIMIT: f64 = 2.0;
/// The furthest the six may lie toward a child's on average, in spreads from the mean.
pub const ADULT_SCORE_LIMIT: f64 = 0.75;
/// The furthest the skin of the face and skull may lie toward a child's as a whole, in the same units.
pub const ADULT_SKIN_LIMIT: f64 = 1.5;

const LANDMARKS: [usize; 10] = [1, 8, 15, 27, 30, 33, 36, 39, 42, 45];
/// The skin around a landmark that a layer is also read from, in metres.
const RINGS: [[f64; 2]; 2] = [[0.003, 0.010], [0.010, 0.020]];
/// The grid the skin is thinned on for the reading of the whole, in metres.
const GRID: f64 = 0.006;
const HELD: f64 = 1.0 - 1e-6;

/// How far a head lies toward a child's: each of `ADULT_MEASURES` in spreads from the mean (positive is toward a
/// child's), their mean, and `skin`, how far the outer skin as a whole does, read all over the face and skull in the
/// same units. With a sculpted layer each proportion is taken at its landmarks and from the skin around them, and the
/// worst counts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AdultScore {
    pub measures: [f64; 6],
    pub score: f64,
    pub skin: f64,
}

impl AdultScore {
    pub fn is_adult(&self) -> bool {
        self.score <= ADULT_SCORE_LIMIT && self.skin <= ADULT_SKIN_LIMIT && self.measures.iter().all(|m| *m <= ADULT_MEASURE_LIMIT)
    }

    fn worst(&self) -> &'static str {
        if self.skin > ADULT_SKIN_LIMIT && self.score <= ADULT_SCORE_LIMIT {
            return "the shape of the face and skull as a whole";
        }
        ADULT_MEASURES.iter().zip(&self.measures).max_by(|a, b| a.1.total_cmp(b.1)).map_or("", |m| m.0.name)
    }

    fn worse(self, other: AdultScore) -> AdultScore {
        AdultScore { measures: std::array::from_fn(|k| self.measures[k].max(other.measures[k])), score: self.score.max(other.score), skin: self.skin.max(other.skin) }
    }
}

/// A sculpted layer held to the adult range: the offsets, and the share of the asked layer they are (1 when all of it
/// was inside; less when `GnmModel::adult_layer` held it back, for the app to show).
#[derive(Debug, Clone, PartialEq)]
pub struct AdultLayer {
    pub offsets: Vec<Vec3>,
    pub share: f32,
}

/// Where a head is read on its vertices: the ten landmarks and the crown, the skin around each landmark, the outer
/// skin, whose highest vertex moves the crown when a layer raises the skull beside it, and at points spread over the
/// face and skull the direction in which growing younger moves the skin there.
#[derive(Debug, Clone, Default)]
struct Measured {
    points: Vec<[(u32, f32); 3]>,
    rings: Vec<Vec<Vec<u32>>>,
    skin: Vec<u32>,
    young: Vec<(u32, DVec3)>,
    rest: f64,
}

impl Measured {
    fn points(&self, at: &dyn Fn(u32) -> DVec3) -> Vec<DVec3> {
        self.points.iter().map(|p| p.iter().map(|(v, w)| at(*v) * f64::from(*w)).sum()).collect()
    }

    fn top(&self, at: &dyn Fn(u32) -> DVec3) -> f64 {
        self.skin.iter().map(|v| at(*v).y).fold(f64::NEG_INFINITY, f64::max)
    }

    fn young(&self, at: &dyn Fn(u32) -> DVec3) -> f64 {
        self.young.iter().map(|(v, d)| at(*v).dot(*d)).sum::<f64>() - self.rest
    }

    /// A neutral head with a layer on it. The crown keeps its place under the highest skin.
    fn layered(&self, neutral: &[DVec3], layer: &dyn Fn(u32) -> DVec3) -> AdultScore {
        let (rest, shaped) = (|v: u32| neutral[v as usize], |v: u32| neutral[v as usize] + layer(v));
        let bare = self.points(&rest);
        let under = bare.last().map_or(0.0, |c| c.y) - self.top(&rest);
        let top = self.top(&shaped) + under;
        let skin = self.young(&shaped);
        let read = |mut p: Vec<DVec3>| {
            if let Some(crown) = p.last_mut() {
                crown.y = crown.y.max(top);
            }
            proportions(&p, skin)
        };
        let marks = self.points(&shaped);
        let mut worst = read(marks.clone());
        for ring in &self.rings {
            let mut p = bare.clone();
            if let (Some(p), Some(crown)) = (p.last_mut(), marks.last()) {
                *p = *crown;
            }
            for (q, around) in p.iter_mut().zip(ring) {
                *q += around.iter().map(|v| layer(*v)).sum::<DVec3>() / around.len().max(1) as f64;
            }
            worst = worst.worse(read(p));
        }
        worst
    }
}

/// The points the proportions are measured between, on the mean face and per identity component, and what each
/// component adds to the reading of the whole skin.
#[derive(Debug, Clone, Default)]
pub(crate) struct AdultPoints {
    base: Vec<DVec3>,
    columns: Vec<Vec<DVec3>>,
    skins: Vec<f64>,
    measured: Measured,
}

/// Takes the parts that move, turn or scale the head as a whole out of a field over points.
fn without_similarity(field: &mut [DVec3], at: &[DVec3]) {
    let dot = |a: &[DVec3], b: &[DVec3]| a.iter().zip(b).map(|(a, b)| a.dot(*b)).sum::<f64>();
    let middle = at.iter().copied().sum::<DVec3>() / at.len().max(1) as f64;
    let mut modes: Vec<Vec<DVec3>> = Vec::with_capacity(7);
    for axis in DVec3::AXES {
        modes.push(vec![axis; at.len()]);
        modes.push(at.iter().map(|p| axis.cross(*p - middle)).collect());
    }
    modes.push(at.iter().map(|p| *p - middle).collect());
    for k in 0..modes.len() {
        let (done, rest) = modes.split_at_mut(k);
        let mode = &mut rest[0];
        for d in done.iter() {
            let s = dot(mode, d);
            mode.iter_mut().zip(d).for_each(|(m, d)| *m -= *d * s);
        }
        let length = dot(mode, mode).sqrt().max(1e-12);
        mode.iter_mut().for_each(|m| *m /= length);
        let s = dot(field, mode);
        field.iter_mut().zip(mode.iter()).for_each(|(f, m)| *f -= *m * s);
    }
}

impl AdultPoints {
    pub(crate) fn new(template: &[DVec3], identity: &[Component], landmarks: &[[(u32, f32); 3]], crown: u32, skin: Vec<u32>) -> Result<AdultPoints, String> {
        let mut points: Vec<[(u32, f32); 3]> = Vec::with_capacity(LANDMARKS.len() + 1);
        for k in LANDMARKS {
            points.push(*landmarks.get(k).ok_or("GNM's head_sparse_68 landmarks are missing")?);
        }
        points.push([(crown, 1.0), (crown, 0.0), (crown, 0.0)]);
        let base: Vec<DVec3> = points.iter().map(|p| p.iter().map(|(v, w)| template[*v as usize] * f64::from(*w)).sum()).collect();
        let moves = |c: &Component, v: u32| c.at(v).map_or(DVec3::ZERO, |d| Vec3::from(d).as_dvec3());
        let columns = identity.iter().map(|c| points.iter().map(|p| p.iter().map(|(v, w)| moves(c, *v) * f64::from(*w)).sum()).collect()).collect();
        let around = |centre: DVec3, [near, far]: [f64; 2]| skin.iter().copied().filter(|v| (near..far).contains(&template[*v as usize].distance(centre))).collect();
        let rings = RINGS.map(|r| base[..LANDMARKS.len()].iter().map(|p| around(*p, r)).collect()).to_vec();
        let mut cells = std::collections::BTreeSet::new();
        let spread: Vec<u32> = skin.iter().copied().filter(|v| template[*v as usize].y > base[1].y && cells.insert((template[*v as usize] / GRID).floor().as_i64vec3().to_array())).collect();
        let mut out = AdultPoints { base, columns, skins: Vec::new(), measured: Measured { points, rings, skin, young: Vec::new(), rest: 0.0 } };
        let mut one = vec![0.0f32; identity.len()];
        let mean = out.score(&[], 1.0).score;
        let mut slope = Vec::with_capacity(identity.len());
        for k in 0..identity.len() {
            one[k] = 0.1;
            slope.push((out.score(&one, 1.0).score - mean) / 0.1);
            one[k] = 0.0;
        }
        let at: Vec<DVec3> = spread.iter().map(|v| template[*v as usize]).collect();
        let mut field: Vec<DVec3> = spread.iter().map(|v| identity.iter().zip(&slope).map(|(c, s)| moves(c, *v) * *s).sum()).collect();
        let whole = field.clone();
        without_similarity(&mut field, &at);
        let (steep, own) = (slope.iter().map(|s| s * s).sum::<f64>(), field.iter().zip(&whole).map(|(f, w)| f.dot(*w)).sum::<f64>());
        out.measured.young = spread.into_iter().zip(field).map(|(v, f)| (v, f * (steep / own.max(1e-12)))).collect();
        out.measured.rest = out.measured.young(&|v| template[v as usize]);
        out.skins = identity.iter().map(|c| out.measured.young.iter().map(|(v, d)| moves(c, *v).dot(*d)).sum()).collect();
        Ok(out)
    }

    fn at(&self, identity: &[f32], scale: f64) -> Vec<DVec3> {
        let mut out = self.base.clone();
        for (column, x) in self.columns.iter().zip(identity) {
            if *x != 0.0 {
                for (o, d) in out.iter_mut().zip(column) {
                    *o += *d * (f64::from(*x) * scale);
                }
            }
        }
        out
    }

    fn score(&self, identity: &[f32], scale: f64) -> AdultScore {
        proportions(&self.at(identity, scale), self.skins.iter().zip(identity).map(|(s, x)| s * f64::from(*x)).sum::<f64>() * scale)
    }
}

fn proportions(p: &[DVec3], skin: f64) -> AdultScore {
    let [side_r, chin, side_l, nasion, nose_tip, nose_base, r_out, r_in, l_in, l_out, crown] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(|k| p[k]);
    let head = (crown.y - chin.y).max(1e-6);
    let width = side_r.distance(side_l).max(1e-6);
    let face = nasion.distance(chin);
    let values = [
        ((r_out.y + r_in.y + l_in.y + l_out.y) / 4.0 - chin.y) / head,
        face / head,
        face / width,
        (r_out.distance(r_in) + l_in.distance(l_out)) / 2.0 / width,
        nasion.distance(nose_base) / width,
        (nose_tip.z - nose_base.z) / width,
    ];
    let mut measures = [0.0; 6];
    for ((m, v), a) in measures.iter_mut().zip(values).zip(&ADULT_MEASURES) {
        *m = (v - a.mean) / a.spread * a.child;
    }
    AdultScore { measures, score: measures.iter().sum::<f64>() / 6.0, skin }
}

impl GnmModel {
    /// How far an identity's proportions lie toward a child's (missing coefficients are zero).
    pub fn adult_score(&self, identity: &[f32]) -> AdultScore {
        self.adult.score(identity, 1.0)
    }

    /// Whether an identity keeps adult proportions. form3d makes no body, head or slider under 18: every evaluation
    /// refuses an identity outside the range; `adult_identity` brings one inside it.
    pub fn check_adult(&self, identity: &[f32]) -> Result<(), String> {
        let s = self.adult_score(identity);
        if s.is_adult() {
            return Ok(());
        }
        Err(format!("this GNM identity leaves the adult proportions form3d keeps heads within (most by {}); bring it inside with GnmModel::adult_identity", s.worst()))
    }

    /// How far a head's proportions lie toward a child's with a sculpted layer on its identity (rest-space offsets per
    /// vertex in metres, missing ones zero).
    pub fn adult_score_with(&self, identity: &[f32], offsets: &[Vec3]) -> AdultScore {
        self.layered(&self.bind_pose(identity, &[]), offsets, 1.0)
    }

    fn layered(&self, neutral: &[DVec3], offsets: &[Vec3], share: f64) -> AdultScore {
        self.adult.measured.layered(neutral, &|v| offsets.get(v as usize).map_or(DVec3::ZERO, |o| o.as_dvec3() * share))
    }

    /// From the chin to the highest skin on a neutral head with a layer on it, in GNM's own metres.
    pub(crate) fn head_height(&self, neutral: &[DVec3], offsets: &[Vec3]) -> f64 {
        let at = |v: u32| neutral[v as usize] + offsets.get(v as usize).map_or(DVec3::ZERO, |o| o.as_dvec3());
        self.adult.measured.top(&at) - self.adult.measured.points(&at)[1].y
    }

    /// Whether an identity and the layer sculpted on it keep adult proportions together. Every evaluation asks this.
    pub fn check_adult_with(&self, identity: &[f32], offsets: &[Vec3]) -> Result<(), String> {
        self.check_adult(identity)?;
        if offsets.iter().all(|o| *o == Vec3::ZERO) {
            return Ok(());
        }
        self.check_layer(&self.bind_pose(identity, &[]), offsets)
    }

    pub(crate) fn check_layer(&self, neutral: &[DVec3], offsets: &[Vec3]) -> Result<(), String> {
        if offsets.iter().any(|o| !o.is_finite()) {
            return Err("a sculpted offset is not finite".into());
        }
        let s = self.layered(neutral, offsets, 1.0);
        if s.is_adult() {
            return Ok(());
        }
        Err(format!("this sculpted layer takes the GNM head outside the adult proportions form3d keeps heads within (most by {}); bring it inside with GnmModel::adult_layer", s.worst()))
    }

    /// The part of a sculpted layer an identity can carry with adult proportions: all of it when it fits, else the
    /// whole layer scaled back only as far as `check_adult_with` needs (`share` says how far). Offsets that are not
    /// finite become 0. The identity must be in range itself (`adult_identity`). An app passes the layer through this
    /// after every stroke, after every change of identity under it, and when it loads one.
    pub fn adult_layer(&self, identity: &[f32], offsets: &[Vec3]) -> Result<AdultLayer, String> {
        self.check_adult(identity)?;
        let asked: Vec<Vec3> = offsets.iter().map(|o| if o.is_finite() { *o } else { Vec3::ZERO }).collect();
        let neutral = self.bind_pose(identity, &[]);
        if asked.iter().all(|o| *o == Vec3::ZERO) || self.layered(&neutral, &asked, 1.0).is_adult() {
            return Ok(AdultLayer { offsets: asked, share: 1.0 });
        }
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        for _ in 0..30 {
            let mid = 0.5 * (lo + hi);
            if self.layered(&neutral, &asked, mid).is_adult() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        for _ in 0..8 {
            lo *= 0.999;
            let held: Vec<Vec3> = asked.iter().map(|o| *o * lo as f32).collect();
            if self.layered(&neutral, &held, 1.0).is_adult() {
                return Ok(AdultLayer { offsets: held, share: lo as f32 });
            }
        }
        Ok(AdultLayer { offsets: vec![Vec3::ZERO; asked.len()], share: 0.0 })
    }

    /// The identity nearest this one, on the line to the mean face, with adult proportions: every coefficient held
    /// to -3..3 (a value that is not finite becomes 0), then the whole identity drawn toward the mean only as far as
    /// `check_adult` needs. One already inside comes back as it is. Sliders, sculpting and fits go through this.
    pub fn adult_identity(&self, identity: &[f32]) -> Vec<f32> {
        let held: Vec<f32> = identity.iter().map(|x| if x.is_finite() { x.clamp(-IDENTITY_LIMIT, IDENTITY_LIMIT) } else { 0.0 }).collect();
        self.toward_adult(held)
    }

    pub(crate) fn toward_adult(&self, identity: Vec<f32>) -> Vec<f32> {
        if self.adult_score(&identity).is_adult() {
            return identity;
        }
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if self.adult.score(&identity, mid).is_adult() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        identity.iter().map(|x| (f64::from(*x) * lo * HELD) as f32).collect()
    }
}
