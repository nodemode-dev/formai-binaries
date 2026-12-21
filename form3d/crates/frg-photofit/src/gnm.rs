use frg_facesolve::Cholesky;
use frg_gnm::GnmModel;
use glam::{DMat3, DVec3};
use serde::{Deserialize, Serialize};

use crate::fit::{fit_pose, Camera, HeadPose, MARKERS};
use crate::landmark::Landmarks;

/// A point on the GNM surface: three (vertex, weight) pairs, as GNM's landmarks are defined.
pub type GnmPoint = [(u32, f32); 3];

/// How a GNM landmark fit runs: rounds of a head pose fit then a regularised Gauss-Newton step on the
/// coefficients; how many identity components (the head ones, in GNM's order) and whether the expression is
/// fitted; and the prior weights in squared pixels per squared coefficient (GNM's coefficients are unit variance).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GnmFitOptions {
    pub rounds: usize,
    pub identity_components: usize,
    pub expression: bool,
    pub identity_prior: f64,
    pub expression_prior: f64,
    pub start_identity: Option<Vec<f32>>,
    pub start_expression: Option<Vec<f32>>,
}

impl Default for GnmFitOptions {
    fn default() -> Self {
        GnmFitOptions { rounds: 10, identity_components: 80, expression: true, identity_prior: 4.0, expression_prior: 8.0, start_identity: None, start_expression: None }
    }
}

/// A GNM fit: the head pose (camera point = rotation times GNM point plus translation, metres), the identity and
/// expression coefficients (full length, zeros where not fitted), the points used, and the root mean square
/// reprojection error in pixels before (mean face) and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GnmFit {
    pub pose: HeadPose,
    pub identity: Vec<f32>,
    pub expression: Vec<f32>,
    pub points: usize,
    pub error_before_px: f64,
    pub error_after_px: f64,
}

/// GNM's head_sparse_68 landmarks as surface points (the 68-point annotation: jaw line 0 to 16, brows 17 to 26,
/// nose 27 to 35, eyes 36 to 47, mouth 48 to 67), for 68-point detectors.
pub fn gnm_landmarks68(model: &GnmModel) -> Vec<GnmPoint> {
    model.landmark_weights().to_vec()
}

/// Correspondences from MediaPipe face landmarks (frg-photofit's `Landmarker`) to GNM: each of frg-photofit's
/// markers on GNM's own marker vertex, at the mean pixel of its MediaPipe points.
pub fn gnm_mediapipe(model: &GnmModel, landmarks: &Landmarks) -> Result<Vec<(GnmPoint, [f64; 2])>, String> {
    let marks = model.markers()?;
    Ok(MARKERS
        .iter()
        .filter_map(|(name, ids)| {
            let m = marks.iter().find(|m| m.name == *name)?;
            if ids.iter().any(|i| *i >= landmarks.points.len()) {
                return None;
            }
            let k = ids.len() as f64;
            let u = ids.iter().map(|i| landmarks.points[*i][0] as f64).sum::<f64>() / k;
            let v = ids.iter().map(|i| landmarks.points[*i][1] as f64).sum::<f64>() / k;
            Some(([(m.vertex, 1.0), (m.vertex, 0.0), (m.vertex, 0.0)], [u, v]))
        })
        .collect())
}

struct Rows {
    base: Vec<DVec3>,
    cols: Vec<Vec<DVec3>>,
}

fn rows(model: &GnmModel, points: &[GnmPoint], columns: &[(bool, usize)]) -> Rows {
    let template = model.template();
    let base = points.iter().map(|p| p.iter().map(|(v, w)| glam::Vec3::from(template[*v as usize]).as_dvec3() * *w as f64).sum()).collect();
    let mut cols = vec![vec![DVec3::ZERO; columns.len()]; points.len()];
    let mut wanted: std::collections::BTreeMap<u32, Vec<(usize, f64)>> = std::collections::BTreeMap::new();
    for (i, p) in points.iter().enumerate() {
        for (v, w) in p {
            if *w != 0.0 {
                wanted.entry(*v).or_default().push((i, *w as f64));
            }
        }
    }
    for (c, (identity, k)) in columns.iter().enumerate() {
        let comp = if *identity { model.identity_component(*k) } else { model.expression_component(*k) };
        let Some(comp) = comp else { continue };
        for (v, d) in comp.entries() {
            if let Some(list) = wanted.get(&v) {
                for (i, w) in list {
                    cols[*i][c] += DVec3::new(d[0] as f64, d[1] as f64, d[2] as f64) * *w;
                }
            }
        }
    }
    Rows { base, cols }
}

fn points_at(r: &Rows, x: &[f64]) -> Vec<DVec3> {
    r.base.iter().zip(&r.cols).map(|(b, c)| *b + c.iter().zip(x).map(|(d, w)| *d * *w).sum::<DVec3>()).collect()
}

fn reprojection(points: &[DVec3], seen: &[[f64; 2]], camera: &Camera, pose: &HeadPose) -> f64 {
    let s: f64 = points
        .iter()
        .zip(seen)
        .map(|(p, o)| {
            let q = camera.project(pose.apply(*p));
            (q[0] - o[0]).powi(2) + (q[1] - o[1]).powi(2)
        })
        .sum();
    (s / points.len().max(1) as f64).sqrt()
}

/// Fits GNM's identity (its first `identity_components` head components) and expression to 2D landmarks in a
/// photograph (`points` on GNM's surface and their pixels, such as `gnm_landmarks68` with a 68-point detector or
/// `gnm_mediapipe`), with the head pose: rounds of frg-photofit's pose fit and one regularised Gauss-Newton step on
/// the coefficients through the camera's projection (prior: coefficient squared times its weight in pixels
/// squared). GNM's neck and head joints stay at rest; the pose carries the head.
pub fn fit_gnm(model: &GnmModel, correspondences: &[(GnmPoint, [f64; 2])], camera: &Camera, options: &GnmFitOptions) -> Result<GnmFit, String> {
    if correspondences.len() < 6 {
        return Err(format!("only {} points to fit GNM to", correspondences.len()));
    }
    let points: Vec<GnmPoint> = correspondences.iter().map(|c| c.0).collect();
    let seen: Vec<[f64; 2]> = correspondences.iter().map(|c| c.1).collect();
    let mut columns: Vec<(bool, usize)> = model.identity_names.iter().enumerate().filter(|(_, n)| n.starts_with("head_")).map(|(k, _)| (true, k)).take(options.identity_components).collect();
    let id_count = columns.len();
    if options.expression {
        columns.extend((0..model.expression_dim()).map(|k| (false, k)));
    }
    let r = rows(model, &points, &columns);
    let n = columns.len();
    let mut x: Vec<f64> = columns
        .iter()
        .map(|(id, k)| {
            let start = if *id { options.start_identity.as_ref() } else { options.start_expression.as_ref() };
            start.and_then(|s| s.get(*k)).copied().unwrap_or(0.0) as f64
        })
        .collect();
    let prior: Vec<f64> = (0..n).map(|c| if c < id_count { options.identity_prior } else { options.expression_prior }).collect();
    let mut p = points_at(&r, &x);
    let (mut pose, before) = fit_pose(&p, &seen, camera, None)?;
    for _ in 0..options.rounds.max(1) {
        let rot = DMat3::from_quat(pose.quat());
        let mut h = vec![0.0f64; n * n];
        let mut g = vec![0.0f64; n];
        for (i, (q, o)) in p.iter().zip(&seen).enumerate() {
            let c = pose.apply(*q);
            let z = (-c.z).max(1e-9);
            let proj = camera.project(c);
            let res = [proj[0] - o[0], proj[1] - o[1]];
            let du = DVec3::new(camera.fx / z, 0.0, camera.fx * c.x / (z * z));
            let dv = DVec3::new(0.0, -camera.fy / z, -camera.fy * c.y / (z * z));
            let ju: Vec<f64> = r.cols[i].iter().map(|d| du.dot(rot * *d)).collect();
            let jv: Vec<f64> = r.cols[i].iter().map(|d| dv.dot(rot * *d)).collect();
            for a in 0..n {
                g[a] -= ju[a] * res[0] + jv[a] * res[1];
                for b in a..n {
                    h[a * n + b] += ju[a] * ju[b] + jv[a] * jv[b];
                }
            }
        }
        for a in 0..n {
            for b in 0..a {
                h[a * n + b] = h[b * n + a];
            }
            h[a * n + a] += prior[a];
            g[a] -= prior[a] * x[a];
        }
        let ch = Cholesky::new(&h, n).ok_or("the GNM fit's normal equations are singular")?;
        let d = ch.solve(&g);
        for (xi, di) in x.iter_mut().zip(d) {
            *xi += di;
        }
        p = points_at(&r, &x);
        pose = fit_pose(&p, &seen, camera, Some(pose))?.0;
    }
    let mut identity = options.start_identity.clone().unwrap_or_default();
    identity.resize(model.identity_dim(), 0.0);
    let mut expression = options.start_expression.clone().unwrap_or_default();
    expression.resize(model.expression_dim(), 0.0);
    for ((id, k), v) in columns.iter().zip(&x) {
        if *id {
            identity[*k] = *v as f32;
        } else {
            expression[*k] = *v as f32;
        }
    }
    Ok(GnmFit { pose, identity, expression, points: points.len(), error_before_px: before, error_after_px: reprojection(&p, &seen, camera, &pose) })
}
