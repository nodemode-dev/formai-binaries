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

/// The prior weights for MediaPipe's landmarks, as shares of the face region's squared width: their errors are
/// millimetres on the face, so in pixels they grow with it.
const MEDIAPIPE_PRIORS: [f64; 2] = [1e-3, 2e-3];

impl GnmFitOptions {
    /// The options for `gnm_mediapipe`'s points: priors that suit the detector's scatter (chosen on renders of GNM
    /// heads), at the size this face has in the picture. The defaults are for landmarks good to about a pixel.
    pub fn mediapipe(landmarks: &Landmarks) -> GnmFitOptions {
        let area = f64::from(landmarks.region.width).powi(2).max(1.0);
        GnmFitOptions { identity_prior: MEDIAPIPE_PRIORS[0] * area, expression_prior: MEDIAPIPE_PRIORS[1] * area, ..Default::default() }
    }
}

/// A GNM fit: the head pose (camera point = rotation times GNM point plus translation, metres), the identity and
/// expression coefficients (full length, zeros where not fitted), the points used, the root mean square
/// reprojection error in pixels before (mean face) and after, and whether the identity was held at the edge of
/// frg-gnm's adult range (`GnmModel::adult_identity`), which the fit never leaves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GnmFit {
    pub pose: HeadPose,
    pub identity: Vec<f32>,
    pub expression: Vec<f32>,
    pub points: usize,
    pub error_before_px: f64,
    pub error_after_px: f64,
    pub held_adult: bool,
}

/// GNM's head_sparse_68 landmarks as surface points (the 68-point annotation: jaw line 0 to 16, brows 17 to 26,
/// nose 27 to 35, eyes 36 to 47, mouth 48 to 67), for 68-point detectors.
pub fn gnm_landmarks68(model: &GnmModel) -> Vec<GnmPoint> {
    model.landmark_weights().to_vec()
}

const MAP: &str = include_str!("../data/gnm-mediapipe.json");

/// Where one MediaPipe landmark lies on GNM's surface, and how far it strays about that point (metres, root mean
/// square over the renders it was measured on).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GnmLandmark {
    pub landmark: usize,
    pub at: GnmPoint,
    pub scatter_m: f32,
}

/// Where MediaPipe's face landmarks lie on GNM's surface, measured on renders of GNM heads, with what it was measured
/// on: the GNM version (its topology) and the landmark model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GnmLandmarkMap {
    pub gnm_version: String,
    /// The landmark model's digest (`Landmarker::digest`); empty takes any.
    pub detector: String,
    /// The packs it was measured on, in words, for the message when one of them has changed.
    pub measured_on: String,
    pub points: Vec<GnmLandmark>,
}

/// One render of a GNM head for `GnmLandmarkMap::measure`: the vertex positions drawn, where they stood in front of
/// the camera, the camera, and the landmarks found on the picture.
#[derive(Debug, Clone)]
pub struct GnmView {
    pub positions: Vec<[f32; 3]>,
    pub pose: HeadPose,
    pub camera: Camera,
    pub landmarks: Landmarks,
}

impl GnmLandmarkMap {
    /// The map frg-photofit ships, for GNM Head v4.0 and the form3d-vision pack's landmark model.
    pub fn builtin() -> Result<GnmLandmarkMap, String> {
        serde_json::from_str(MAP).map_err(|e| format!("the built-in GNM landmark map cannot be read: {e}"))
    }

    /// Whether this map was measured on `model`'s GNM version and with the landmark model that found `landmarks`; the
    /// error says which of the two changed.
    pub fn matches(&self, model: &GnmModel, landmarks: &Landmarks) -> Result<(), String> {
        let on = &self.measured_on;
        if self.gnm_version != model.gnm_version || self.points.iter().flat_map(|p| &p.at).any(|(v, _)| *v as usize >= model.vertex_count()) {
            return Err(format!("the GNM landmark map was measured on {on}, not on GNM {}", model.gnm_version));
        }
        if !self.detector.is_empty() && self.detector != landmarks.model {
            return Err(format!("the GNM landmark map was measured on {on}, not with the landmark model that found this face"));
        }
        Ok(())
    }

    /// Each mapped landmark's point on GNM and its pixel.
    pub fn pairs(&self, landmarks: &Landmarks) -> Vec<(GnmPoint, [f64; 2])> {
        self.points.iter().filter_map(|p| landmarks.points.get(p.landmark).map(|q| (p.at, [f64::from(q[0]), f64::from(q[1])]))).collect()
    }

    /// Measures the map on renders of GNM heads: the ray through each landmark's pixel meets the drawn skin, the point
    /// it meets is taken to the same place on GNM's template, and the landmark's point is the mean of those over the
    /// views, put back on the template's skin. Landmarks that meet the skin in fewer than `share` of the views, or
    /// that stray more than `scatter_m` about their point, are left out. Views should cover many identities,
    /// expressions, cameras and lights.
    pub fn measure(model: &GnmModel, views: &[GnmView], share: f64, scatter_m: f64) -> Result<GnmLandmarkMap, String> {
        let detector = views.first().map(|v| v.landmarks.model.clone()).ok_or("no views to measure the GNM landmark map on")?;
        let skin = model.group_triangles(&["skin_exterior"])?;
        let template: Vec<DVec3> = model.template().iter().map(|p| glam::Vec3::from(*p).as_dvec3()).collect();
        let mut hits: Vec<Vec<DVec3>> = Vec::new();
        for view in views {
            if view.landmarks.model != detector || view.positions.len() != model.vertex_count() {
                return Err("the views differ in landmark model or in topology".into());
            }
            let placed: Vec<DVec3> = view.positions.iter().map(|p| view.pose.apply(glam::Vec3::from(*p).as_dvec3())).collect();
            hits.resize(hits.len().max(view.landmarks.points.len()), Vec::new());
            for (list, q) in hits.iter_mut().zip(&view.landmarks.points) {
                let ray = view.camera.ray(f64::from(q[0]), f64::from(q[1]));
                let nearest = skin.iter().filter_map(|t| ray_hit(ray, t.map(|v| placed[v as usize])).map(|h| (h, t))).min_by(|a, b| a.0 .0.total_cmp(&b.0 .0));
                if let Some(((_, w), t)) = nearest {
                    list.push(template[t[0] as usize] * w[0] + template[t[1] as usize] * w[1] + template[t[2] as usize] * w[2]);
                }
            }
        }
        let mut points = Vec::new();
        for (landmark, list) in hits.iter().enumerate() {
            if list.is_empty() || (list.len() as f64) < share * views.len() as f64 {
                continue;
            }
            let mean = list.iter().copied().sum::<DVec3>() / list.len() as f64;
            let scatter = (list.iter().map(|p| p.distance_squared(mean)).sum::<f64>() / list.len() as f64).sqrt();
            if scatter > scatter_m {
                continue;
            }
            let closest = skin.iter().map(|t| (t, closest_weights(mean, t.map(|v| template[v as usize])))).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
            if let Some((t, (_, w))) = closest {
                points.push(GnmLandmark { landmark, at: [(t[0], w[0] as f32), (t[1], w[1] as f32), (t[2], w[2] as f32)], scatter_m: scatter as f32 });
            }
        }
        if points.len() < 6 {
            return Err(format!("only {} landmarks have a steady place on GNM", points.len()));
        }
        Ok(GnmLandmarkMap { gnm_version: model.gnm_version.clone(), detector, measured_on: String::new(), points })
    }
}

fn ray_hit(ray: DVec3, [a, b, c]: [DVec3; 3]) -> Option<(f64, [f64; 3])> {
    let (e1, e2) = (b - a, c - a);
    let p = ray.cross(e2);
    let det = e1.dot(p);
    if det <= 1e-15 {
        return None;
    }
    let u = -a.dot(p) / det;
    let q = (-a).cross(e1);
    let v = ray.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some((t, [1.0 - u - v, u, v]))
}

fn closest_weights(p: DVec3, [a, b, c]: [DVec3; 3]) -> (f64, [f64; 3]) {
    let on_edge = |s: DVec3, e: DVec3| ((p - s).dot(e - s) / (e - s).length_squared().max(1e-30)).clamp(0.0, 1.0);
    let (ab, bc, ca) = (on_edge(a, b), on_edge(b, c), on_edge(c, a));
    let mut tries = vec![[1.0 - ab, ab, 0.0], [0.0, 1.0 - bc, bc], [ca, 0.0, 1.0 - ca]];
    let n = (b - a).cross(c - a);
    let area = n.length_squared();
    if area > 1e-30 {
        let u = (c - b).cross(p - b).dot(n) / area;
        let v = (a - c).cross(p - c).dot(n) / area;
        let w = [u, v, 1.0 - u - v];
        if w.iter().all(|x| *x >= 0.0) {
            tries.push(w);
        }
    }
    let far = |w: &[f64; 3]| (a * w[0] + b * w[1] + c * w[2]).distance_squared(p);
    tries.into_iter().map(|w| (far(&w), w)).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap_or((f64::MAX, [1.0, 0.0, 0.0]))
}

/// The points on GNM that MediaPipe landmarks give a fit, the options that suit them, and, when the measured map could
/// not be used and the uncorrected markers stand in for it, why.
#[derive(Debug, Clone, PartialEq)]
pub struct GnmMatches {
    pub pairs: Vec<(GnmPoint, [f64; 2])>,
    pub options: GnmFitOptions,
    pub fallback: Option<String>,
}

/// Correspondences from MediaPipe face landmarks (frg-photofit's `Landmarker`) to GNM, for `fit_gnm`: the places the
/// landmarks were measured to lie on GNM's surface (`GnmLandmarkMap::builtin`). With another GNM version or landmark
/// model than it was measured on, the uncorrected markers (`gnm_mediapipe_markers`) stand in and `fallback` says why,
/// for the app to show. Fit with the options given: `fit_gnm(&gnm, &m.pairs, &camera, &m.options)`.
pub fn gnm_mediapipe(model: &GnmModel, landmarks: &Landmarks) -> Result<GnmMatches, String> {
    let options = GnmFitOptions::mediapipe(landmarks);
    match GnmLandmarkMap::builtin().and_then(|m| m.matches(model, landmarks).map(|()| m)) {
        Ok(map) => Ok(GnmMatches { pairs: map.pairs(landmarks), options, fallback: None }),
        Err(reason) => Ok(GnmMatches { pairs: gnm_mediapipe_markers(model, landmarks)?, options, fallback: Some(reason) }),
    }
}

/// The uncorrected correspondences: each of frg-photofit's markers on GNM's own marker vertex, at the mean pixel of
/// its MediaPipe points. The two definitions of a marker differ by millimetres, so a fit through these changes the
/// face's shape; `gnm_mediapipe` is measured.
pub fn gnm_mediapipe_markers(model: &GnmModel, landmarks: &Landmarks) -> Result<Vec<(GnmPoint, [f64; 2])>, String> {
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
/// squared). GNM's neck and head joints stay at rest; the pose carries the head. After every step the identity is
/// brought inside frg-gnm's adult range, so no photograph gives a head with a child's proportions.
pub fn fit_gnm(model: &GnmModel, correspondences: &[(GnmPoint, [f64; 2])], camera: &Camera, options: &GnmFitOptions) -> Result<GnmFit, String> {
    if correspondences.len() < 6 {
        return Err(format!("only {} points to fit GNM to", correspondences.len()));
    }
    if correspondences.iter().flat_map(|c| &c.0).any(|(v, _)| *v as usize >= model.vertex_count()) {
        return Err(format!("a point names a vertex GNM does not have (it has {})", model.vertex_count()));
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
    let whole = |x: &[f64]| -> Vec<f32> {
        let mut identity = options.start_identity.clone().unwrap_or_default();
        identity.resize(model.identity_dim(), 0.0);
        for ((id, k), v) in columns.iter().zip(x) {
            if *id {
                identity[*k] = *v as f32;
            }
        }
        identity
    };
    let mut held_adult = false;
    let mut identity = model.adult_identity(&whole(&x));
    let keep = |x: &mut [f64], identity: &[f32]| {
        for ((id, k), v) in columns.iter().zip(x) {
            if *id {
                *v = f64::from(identity[*k]);
            }
        }
    };
    keep(&mut x, &identity);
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
        let free = whole(&x);
        identity = model.adult_identity(&free);
        held_adult = identity != free;
        keep(&mut x, &identity);
        p =points_at(&r, &x);
        pose = fit_pose(&p, &seen, camera, Some(pose))?.0;
    }
    let mut expression = options.start_expression.clone().unwrap_or_default();
    expression.resize(model.expression_dim(), 0.0);
    for ((id, k), v) in columns.iter().zip(&x) {
        if !*id {
            expression[*k] = *v as f32;
        }
    }
    Ok(GnmFit { pose, identity, expression, points: points.len(), error_before_px: before, error_after_px: reprojection(&p, &seen, camera, &pose), held_adult })
}
