use frg_body::{BodyModel, Shape};
use frg_facesolve::{Cholesky, Face, MarkerSolve, LAMBDA};
use glam::{DQuat, DVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::landmark::Landmarks;

/// Our face markers (frg-facesolve's names) and the face mesh landmarks whose mean stands for each, chosen on
/// MediaPipe's canonical face mesh by the same rules frg-facesolve uses on the bodies: the midline profile's
/// turning points, and the frontmost or outermost points in boxes at fixed fractions of the face width. The head
/// top and ears have no counterpart on the face mesh and are left out.
pub const MARKERS: [(&str, &[usize]); 20] = [
    ("forehead", &[9]),
    ("nose_bridge", &[168]),
    ("nose_tip", &[4]),
    ("nose_base", &[164]),
    ("lip_upper", &[0]),
    ("mouth", &[13, 14]),
    ("lip_lower", &[16]),
    ("chin", &[199]),
    ("eye_l", &[386, 374]),
    ("eye_r", &[159, 145]),
    ("brow_l", &[334]),
    ("brow_r", &[105]),
    ("cheek_l", &[347]),
    ("cheek_r", &[118]),
    ("nostril_l", &[327]),
    ("nostril_r", &[98]),
    ("mouth_l", &[291]),
    ("mouth_r", &[61]),
    ("jaw_l", &[397]),
    ("jaw_r", &[172]),
];

/// A pinhole camera in pixels: focal lengths and principal point, looking down its minus z axis with image x to
/// the right and image y down.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
}

impl Camera {
    /// A camera for an image from its vertical field of view in degrees, square pixels, centred.
    pub fn from_fov(width: usize, height: usize, vertical_fov_degrees: f64) -> Camera {
        let f = height as f64 * 0.5 / (vertical_fov_degrees.clamp(1.0, 170.0).to_radians() * 0.5).tan();
        Camera { fx: f, fy: f, cx: width as f64 * 0.5, cy: height as f64 * 0.5 }
    }

    /// A camera from a 35 mm equivalent focal length (a phone's portrait lens is about 50 to 80 mm).
    pub fn from_focal_35mm(width: usize, height: usize, focal_mm: f64) -> Camera {
        let diagonal = ((width * width + height * height) as f64).sqrt();
        let f = focal_mm.max(1.0) / 43.27 * diagonal;
        Camera { fx: f, fy: f, cx: width as f64 * 0.5, cy: height as f64 * 0.5 }
    }

    pub fn project(&self, p: DVec3) -> [f64; 2] {
        let z = (-p.z).max(1e-9);
        [self.cx + self.fx * p.x / z, self.cy - self.fy * p.y / z]
    }

    /// The ray through a pixel, scaled so its z is -1.
    pub fn ray(&self, u: f64, v: f64) -> DVec3 {
        DVec3::new((u - self.cx) / self.fx, -(v - self.cy) / self.fy, -1.0)
    }
}

/// Where the head sits in front of the camera: camera point = rotation times head point (metres, the head frame of
/// `BodyModel::rest_standing` scaled to metres) plus translation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeadPose {
    pub rotation: [f64; 4],
    pub translation: [f64; 3],
}

impl HeadPose {
    pub fn quat(&self) -> DQuat {
        DQuat::from_array(self.rotation)
    }

    pub fn apply(&self, p: DVec3) -> DVec3 {
        self.quat() * p + DVec3::from(self.translation)
    }

    pub fn inverse_apply(&self, p: DVec3) -> DVec3 {
        self.quat().inverse() * (p - DVec3::from(self.translation))
    }
}

fn rms(points: &[DVec3], seen: &[[f64; 2]], camera: &Camera, pose: &HeadPose) -> f64 {
    let s: f64 = points.iter().zip(seen).map(|(p, o)| {
        let q = camera.project(pose.apply(*p));
        (q[0] - o[0]).powi(2) + (q[1] - o[1]).powi(2)
    }).sum();
    (s / points.len().max(1) as f64).sqrt()
}

/// The head pose that best reprojects `points` (head frame, metres) onto `seen` (pixels): Levenberg-Marquardt on
/// a rotation vector and a translation, started facing the camera at the depth the spreads give, or at `start`.
/// Returns the pose and its root mean square error in pixels.
pub fn fit_pose(points: &[DVec3], seen: &[[f64; 2]], camera: &Camera, start: Option<HeadPose>) -> Result<(HeadPose, f64), String> {
    if points.len() < 4 || points.len() != seen.len() {
        return Err("a head pose needs at least four matched points".into());
    }
    let n = points.len() as f64;
    let c3 = points.iter().copied().sum::<DVec3>() / n;
    let c2 = [seen.iter().map(|s| s[0]).sum::<f64>() / n, seen.iter().map(|s| s[1]).sum::<f64>() / n];
    let mut pose = start.unwrap_or_else(|| {
        let spread3 = (points.iter().map(|p| (p.x - c3.x).powi(2) + (p.y - c3.y).powi(2)).sum::<f64>() / n).sqrt();
        let spread2 = (seen.iter().map(|s| (s[0] - c2[0]).powi(2) + (s[1] - c2[1]).powi(2)).sum::<f64>() / n).sqrt().max(1e-9);
        let d = camera.fx * spread3 / spread2;
        let at = camera.ray(c2[0], c2[1]) * d;
        HeadPose { rotation: DQuat::IDENTITY.to_array(), translation: (at - c3).to_array() }
    });
    let cost = |p: &HeadPose| rms(points, seen, camera, p);
    let step = |p: &HeadPose, x: &[f64; 6]| HeadPose {
        rotation: (DQuat::from_scaled_axis(DVec3::new(x[0], x[1], x[2])) * p.quat()).normalize().to_array(),
        translation: (DVec3::from(p.translation) + DVec3::new(x[3], x[4], x[5])).to_array(),
    };
    let residual = |p: &HeadPose| -> Vec<f64> {
        points.iter().zip(seen).flat_map(|(q, o)| {
            let r = camera.project(p.apply(*q));
            [r[0] - o[0], r[1] - o[1]]
        }).collect()
    };
    let mut mu = 1e-3;
    let mut best = cost(&pose);
    for _ in 0..60 {
        let r0 = residual(&pose);
        let mut jac = vec![[0.0f64; 6]; r0.len()];
        for k in 0..6 {
            let h = if k < 3 { 1e-6 } else { 1e-6 * DVec3::from(pose.translation).length().max(1e-3) };
            let mut x = [0.0f64; 6];
            x[k] = h;
            let r1 = residual(&step(&pose, &x));
            for (row, (a, b)) in jac.iter_mut().zip(r1.iter().zip(&r0)) {
                row[k] = (a - b) / h;
            }
        }
        let mut h = [0.0f64; 36];
        let mut g = [0.0f64; 6];
        for (row, r) in jac.iter().zip(&r0) {
            for a in 0..6 {
                g[a] -= row[a] * r;
                for b in 0..6 {
                    h[a * 6 + b] += row[a] * row[b];
                }
            }
        }
        let mut improved = false;
        for _ in 0..8 {
            let mut hd = h;
            for a in 0..6 {
                hd[a * 6 + a] += mu * (h[a * 6 + a] + 1e-12);
            }
            let Some(ch) = Cholesky::new(&hd, 6) else {
                mu *= 10.0;
                continue;
            };
            let d = ch.solve(&g);
            let trial = step(&pose, &[d[0], d[1], d[2], d[3], d[4], d[5]]);
            let c = cost(&trial);
            if c < best {
                pose = trial;
                best = c;
                mu = (mu * 0.3).max(1e-9);
                improved = true;
                break;
            }
            mu *= 10.0;
        }
        if !improved {
            break;
        }
    }
    let centre = pose.apply(c3);
    if !(best.is_finite() && centre.is_finite() && centre.z < 0.0) {
        return Err("could not register this view: the head does not land in front of the camera; check the angle and crop".into());
    }
    Ok((pose, best))
}

/// The marker moves (head frame, metres) that bring each marker's projection onto its observed pixel: the ray
/// through the pixel meets the plane through the posed marker that faces the camera, and the meeting point,
/// taken back into the head frame, minus the marker is its move. Depth is the model's: a photograph does not
/// give it.
pub fn marker_moves(points: &[DVec3], seen: &[[f64; 2]], camera: &Camera, pose: &HeadPose) -> Vec<DVec3> {
    points.iter().zip(seen).map(|(p, o)| {
        let q = pose.apply(*p);
        let hit = camera.ray(o[0], o[1]) * (-q.z);
        pose.inverse_apply(hit) - *p
    }).collect()
}

/// The observed pixel of every marker `MARKERS` maps that the face has, as (marker index, pixel).
pub fn observed(face: &Face, landmarks: &Landmarks) -> Vec<(usize, [f64; 2])> {
    MARKERS.iter().filter_map(|(name, ids)| {
        let m = face.marker(name)?;
        if ids.iter().any(|i| *i >= landmarks.points.len()) {
            return None;
        }
        let k = ids.len() as f64;
        let u = ids.iter().map(|i| landmarks.points[*i][0] as f64).sum::<f64>() / k;
        let v = ids.iter().map(|i| landmarks.points[*i][1] as f64).sum::<f64>() / k;
        Some((m, [u, v]))
    }).collect()
}

/// How a photo fit runs: rounds of pose then shape, the marker solve's regulariser, and the face basis
/// coefficients to start from (none is the base's own face).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitOptions {
    pub rounds: usize,
    pub lambda: f32,
    pub start: Option<Vec<f32>>,
}

impl Default for FitOptions {
    fn default() -> FitOptions {
        FitOptions { rounds: 3, lambda: LAMBDA, start: None }
    }
}

/// A photo fit: the head pose, the face basis coefficients for frg-facesolve (`Face::offsets` turns them into the
/// rest-space offsets `evaluate_with` takes), the markers used with their last moves (model units), and the
/// reprojection error in pixels before and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoFit {
    pub pose: HeadPose,
    pub coefficients: Vec<f32>,
    pub markers: Vec<usize>,
    pub moves: Vec<[f32; 3]>,
    pub error_before_px: f64,
    pub error_after_px: f64,
}

/// The marker positions of a face state, in metres.
pub fn marker_points(face: &Face, rest: &[Vec3], metres_per_unit: f64, coefficients: &[f32], markers: &[usize]) -> Vec<DVec3> {
    markers.iter().map(|m| {
        let v = face.landmarks[*m].vertex;
        let d: Vec3 = face.basis.row(v).iter().zip(coefficients).map(|(r, c)| *r * *c).sum();
        ((rest[v as usize] + d).as_dvec3()) * metres_per_unit
    }).collect()
}

/// Fits the face of `model` with `shape` to landmarks found in a photograph: rounds of a head pose fit and a marker
/// solve (frg-facesolve's `MarkerSolve` over the face basis, every observed marker dragged to its move), each round
/// starting from the last. The photograph should show a neutral expression; the result is identity only. The
/// detector's landmarks and our markers are corrected by the base's built-in `Calibration` when it has one (MHR and
/// MPFB2), so a render of the base fits back to the base; `fit_face_calibrated` takes another.
pub fn fit_face(model: &BodyModel, shape: &Shape, face: &Face, landmarks: &Landmarks, camera: &Camera, options: &FitOptions) -> Result<PhotoFit, String> {
    fit_face_calibrated(model, shape, face, landmarks, camera, options, Calibration::builtin(&model.name).as_ref())
}

/// `fit_face` with the given calibration, or none (the uncorrected fit, as before 0.16.0).
pub fn fit_face_calibrated(model: &BodyModel, shape: &Shape, face: &Face, landmarks: &Landmarks, camera: &Camera, options: &FitOptions, calibration: Option<&Calibration>) -> Result<PhotoFit, String> {
    let rest = model.rest_standing(shape)?;
    let mpu = model.metres_per_unit as f64;
    let seen_pairs = observed(face, landmarks);
    if seen_pairs.len() < 6 {
        return Err(format!("only {} face markers could be matched to the landmarks", seen_pairs.len()));
    }
    let markers: Vec<usize> = seen_pairs.iter().map(|p| p.0).collect();
    let seen: Vec<[f64; 2]> = seen_pairs.iter().map(|p| p.1).collect();
    let (offset, noise): (Vec<DVec3>, Vec<f64>) = markers
        .iter()
        .map(|m| {
            let name = face.landmarks[*m].name.as_str();
            calibration.and_then(|c| c.of(name)).map_or((DVec3::ZERO, 0.0), |(o, n)| (DVec3::from(o.map(f64::from)), f64::from(n)))
        })
        .unzip();
    let corrected = |coefficients: &[f32]| -> Vec<DVec3> { marker_points(face, &rest, mpu, coefficients, &markers).into_iter().zip(&offset).map(|(p, o)| p + *o).collect() };
    let solve = MarkerSolve::new(&face.basis, &face.landmarks, &markers, &[], options.lambda)?;
    let k = face.basis.columns.len();
    let mut coefficients = options.start.clone().filter(|s| s.len() == k).unwrap_or_else(|| vec![0.0; k]);
    let mut points = corrected(&coefficients);
    let (mut pose, before) = fit_pose(&points, &seen, camera, None)?;
    let mut moves = Vec::new();
    for _ in 0..options.rounds.max(1) {
        moves = marker_moves(&points, &seen, camera, &pose).into_iter().zip(&noise).map(|(d, n)| d * (1.0 - n / d.length().max(1e-12)).max(0.0)).collect();
        let targets: Vec<Vec3> = moves.iter().map(|d| (*d / mpu).as_vec3()).collect();
        coefficients = solve.solve(&face.basis, &coefficients, &targets);
        points = corrected(&coefficients);
        pose = fit_pose(&points, &seen, camera, Some(pose))?.0;
    }
    let after = rms(&points, &seen, camera, &pose);
    Ok(PhotoFit { pose, coefficients, markers, moves: moves.iter().map(|d| (*d / mpu).as_vec3().to_array()).collect(), error_before_px: before, error_after_px: after })
}

const BUILTIN: &str = include_str!("../data/calibration.json");

/// Where MediaPipe's face mesh puts each of our markers on a base, as measured on that base's own renders: per
/// marker (frg-facesolve's name) the offset from our marker to the point the detector finds (metres, the head frame
/// `fit_face` uses), and the detector's scatter about it (metres; moves smaller than this are not sculpted).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub base: String,
    pub markers: Vec<String>,
    pub offsets: Vec<[f32; 3]>,
    pub noise: Vec<f32>,
}

impl Calibration {
    /// The calibration shipped for a base, by its body name (form3d-bodies' `mhr-lod1` and `mpfb2`; another level of
    /// detail of the same base, `mhr-lod0`, takes its family's), if any.
    pub fn builtin(base: &str) -> Option<Calibration> {
        let all: Vec<Calibration> = serde_json::from_str(BUILTIN).ok()?;
        let family = |n: &str| n.split('-').next().unwrap_or(n).to_string();
        let exact = all.iter().position(|c| c.base == base);
        let at = exact.or_else(|| all.iter().position(|c| family(&c.base) == family(base)))?;
        all.into_iter().nth(at)
    }

    /// A marker's offset and scatter.
    pub fn of(&self, marker: &str) -> Option<([f32; 3], f32)> {
        let i = self.markers.iter().position(|m| m == marker)?;
        Some((*self.offsets.get(i)?, self.noise.get(i).copied().unwrap_or(0.0)))
    }

    /// Measures a base's calibration from landmarks found on renders of the base itself (its face at `shape`, no
    /// sculpt), one per view with the camera that made it: each view's head pose is fitted to the uncorrected
    /// markers, the move that would bring each marker onto its landmark is taken into the head frame (it lies in the
    /// plane facing that view's camera), and the offset is the point whose projections onto those planes are nearest
    /// the moves (least squares; a view direction no view covers keeps 0). The scatter is the root mean square of what
    /// is left. Views of different angles pin the depth; three or more are best.
    pub fn measure(model: &BodyModel, shape: &Shape, face: &Face, views: &[(Landmarks, Camera)]) -> Result<Calibration, String> {
        let rest = model.rest_standing(shape)?;
        let mpu = model.metres_per_unit as f64;
        let mut rows: Vec<Vec<(DVec3, DVec3)>> = vec![Vec::new(); face.landmarks.len()];
        for (landmarks, camera) in views {
            let seen_pairs = observed(face, landmarks);
            if seen_pairs.len() < 6 {
                continue;
            }
            let markers: Vec<usize> = seen_pairs.iter().map(|p| p.0).collect();
            let seen: Vec<[f64; 2]> = seen_pairs.iter().map(|p| p.1).collect();
            let points = marker_points(face, &rest, mpu, &vec![0.0; face.basis.columns.len()], &markers);
            let (pose, _) = fit_pose(&points, &seen, camera, None)?;
            let view = pose.quat().inverse() * DVec3::Z;
            for (m, d) in markers.iter().zip(marker_moves(&points, &seen, camera, &pose)) {
                rows[*m].push((view, d));
            }
        }
        let mut out = Calibration { base: model.name.clone(), markers: Vec::new(), offsets: Vec::new(), noise: Vec::new() };
        for (m, r) in rows.iter().enumerate() {
            if r.is_empty() {
                continue;
            }
            let mut a = [0.0f64; 9];
            let mut b = DVec3::ZERO;
            for (v, d) in r {
                let p = glam::DMat3::IDENTITY - glam::DMat3::from_cols(*v * v.x, *v * v.y, *v * v.z);
                for (i, x) in p.to_cols_array().iter().enumerate() {
                    a[i] += x;
                }
                b += p * *d;
            }
            for i in [0, 4, 8] {
                a[i] += 1e-6 * r.len() as f64;
            }
            let o = glam::DMat3::from_cols_array(&a).inverse() * b;
            let left: f64 = r.iter().map(|(v, d)| ((glam::DMat3::IDENTITY - glam::DMat3::from_cols(*v * v.x, *v * v.y, *v * v.z)) * o - *d).length_squared()).sum();
            out.markers.push(face.landmarks[m].name.clone());
            out.offsets.push(o.as_vec3().to_array());
            out.noise.push((left / r.len() as f64).sqrt() as f32);
        }
        if out.markers.is_empty() {
            return Err("no view had enough markers to calibrate".into());
        }
        Ok(out)
    }
}
