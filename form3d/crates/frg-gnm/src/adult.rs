use glam::DVec3;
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

const LANDMARKS: [usize; 10] = [1, 8, 15, 27, 30, 33, 36, 39, 42, 45];
const HELD: f64 = 1.0 - 1e-6;

/// How far an identity's proportions lie toward a child's: each of `ADULT_MEASURES` in spreads from the mean (positive
/// is toward a child's), and their mean.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AdultScore {
    pub measures: [f64; 6],
    pub score: f64,
}

impl AdultScore {
    pub fn is_adult(&self) -> bool {
        self.score <= ADULT_SCORE_LIMIT && self.measures.iter().all(|m| *m <= ADULT_MEASURE_LIMIT)
    }
}

/// The points the proportions are measured between, on the mean face and per identity component.
#[derive(Debug, Clone, Default)]
pub(crate) struct AdultPoints {
    base: Vec<DVec3>,
    columns: Vec<Vec<DVec3>>,
}

impl AdultPoints {
    pub(crate) fn new(template: &[DVec3], identity: &[Component], landmarks: &[[(u32, f32); 3]], crown: u32) -> Result<AdultPoints, String> {
        let mut points: Vec<[(u32, f32); 3]> = Vec::with_capacity(LANDMARKS.len() + 1);
        for k in LANDMARKS {
            points.push(*landmarks.get(k).ok_or("GNM's head_sparse_68 landmarks are missing")?);
        }
        points.push([(crown, 1.0), (crown, 0.0), (crown, 0.0)]);
        let base = points.iter().map(|p| p.iter().map(|(v, w)| template[*v as usize] * f64::from(*w)).sum()).collect();
        let columns = identity
            .iter()
            .map(|c| points.iter().map(|p| p.iter().map(|(v, w)| c.at(*v).map_or(DVec3::ZERO, |d| glam::Vec3::from(d).as_dvec3()) * f64::from(*w)).sum()).collect())
            .collect();
        Ok(AdultPoints { base, columns })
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
        let p = self.at(identity, scale);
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
        AdultScore { measures, score: measures.iter().sum::<f64>() / 6.0 }
    }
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
        let worst = ADULT_MEASURES.iter().zip(&s.measures).max_by(|a, b| a.1.total_cmp(b.1)).map_or("", |m| m.0.name);
        Err(format!("this GNM identity leaves the adult proportions form3d keeps heads within (most by {worst}); bring it inside with GnmModel::adult_identity"))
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
