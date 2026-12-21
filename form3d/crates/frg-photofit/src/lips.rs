use frg_facesolve::Face;
use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::fit::{Camera, HeadPose};

/// The lips' outer contour fitted from a trace, in the head frame (metres): the two corners (the subject's right
/// first), the upper and lower vermilion borders resampled from corner to corner, the width, the heights of each
/// lip above and below the corner line, and the depth of the cupid's bow (how far the upper border's middle dips
/// below its two peaks).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LipContour {
    pub corners: [[f64; 3]; 2],
    pub upper: Vec<[f64; 3]>,
    pub lower: Vec<[f64; 3]>,
    pub width_m: f64,
    pub upper_height_m: f64,
    pub lower_height_m: f64,
    pub bow_m: f64,
}

fn resample(chain: &[DVec3], count: usize) -> Vec<DVec3> {
    let mut acc = vec![0.0f64];
    for w in chain.windows(2) {
        acc.push(acc.last().copied().unwrap_or(0.0) + w[0].distance(w[1]));
    }
    let total = acc.last().copied().unwrap_or(0.0).max(1e-12);
    (0..count)
        .map(|i| {
            let s = total * i as f64 / (count - 1).max(1) as f64;
            let k = acc.partition_point(|a| *a <= s).clamp(1, chain.len().max(2) - 1);
            let (a, b) = (acc[k - 1], acc[k]);
            let t = if b > a { (s - a) / (b - a) } else { 0.0 };
            chain[k - 1].lerp(chain[k], t.clamp(0.0, 1.0))
        })
        .collect()
}

fn height_at(chain: &[DVec3], x: f64) -> Option<f64> {
    chain.windows(2).find_map(|w| {
        let (a, b) = (w[0], w[1]);
        if (a.x - x) * (b.x - x) <= 0.0 && (b.x - a.x).abs() > 1e-12 {
            Some(a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x))
        } else {
            None
        }
    })
}

fn project(trace: &[[f64; 2]], camera: &Camera, pose: &HeadPose, mouth: DVec3) -> Result<Vec<DVec3>, String> {
    if trace.len() < 8 {
        return Err("a lip trace needs at least 8 points".into());
    }
    let normal = pose.quat() * DVec3::Z;
    let anchor = pose.apply(mouth);
    let mut pts = Vec::with_capacity(trace.len());
    for p in trace {
        let ray = camera.ray(p[0], p[1]);
        let denom = ray.dot(normal);
        if denom.abs() < 1e-9 {
            return Err("the lip trace lies edge-on to the camera".into());
        }
        let hit = ray * (anchor.dot(normal) / denom);
        pts.push(pose.inverse_apply(hit));
    }
    Ok(pts)
}

/// Fits frg-mouth's lip contour model to a photo trace: the trace (pixels, as for `lip_contour`) is taken onto the
/// head's frontal plane through `mouth`, moved into frg-mouth's lip frame (millimetres, body axes, origin at
/// `origin`, the lip frame's origin in the head frame in metres, such as the mouth line point of
/// `frg_mouth::Placement::lip_frame`), and fitted by `frg_mouth::LipContour::fit` from `start` (for example
/// `Placement::lips`). `opening` is an optional trace along the lips' opening, in pixels.
pub fn lip_fit(
    trace: &[[f64; 2]],
    opening: &[[f64; 2]],
    camera: &Camera,
    pose: &HeadPose,
    mouth: DVec3,
    origin: DVec3,
    start: Option<frg_mouth::LipContour>,
) -> Result<frg_mouth::LipFit, String> {
    let frontal = |pts: Vec<DVec3>| -> Vec<[f32; 2]> { pts.iter().map(|p| [((p.x - origin.x) * 1000.0) as f32, ((p.y - origin.y) * 1000.0) as f32]).collect() };
    let outer = frontal(project(trace, camera, pose, mouth)?);
    let opening = if opening.len() >= 2 {
        let normal = pose.quat() * DVec3::Z;
        let anchor = pose.apply(mouth);
        let pts: Vec<DVec3> = opening
            .iter()
            .filter_map(|p| {
                let ray = camera.ray(p[0], p[1]);
                let denom = ray.dot(normal);
                (denom.abs() >= 1e-9).then(|| pose.inverse_apply(ray * (anchor.dot(normal) / denom)))
            })
            .collect();
        frontal(pts)
    } else {
        Vec::new()
    };
    frg_mouth::LipContour::fit(&frg_mouth::LipTrace { outer, opening }, start)
}

/// Fits the lip contour from a closed trace round the lips' outer edge in the image (pixels, any start, either
/// direction, at least 8 points): every point is taken onto the plane through `mouth` (the mouth marker, head
/// frame, metres) that faces forward from the head, the corners are the leftmost and rightmost points, the trace
/// splits there into the upper and lower borders, and each is resampled to `samples` points.
pub fn lip_contour(trace: &[[f64; 2]], camera: &Camera, pose: &HeadPose, mouth: DVec3, samples: usize) -> Result<LipContour, String> {
    let pts = project(trace, camera, pose, mouth)?;
    let n = pts.len();
    let right = (0..n).min_by(|a, b| pts[*a].x.total_cmp(&pts[*b].x)).unwrap_or(0);
    let left = (0..n).max_by(|a, b| pts[*a].x.total_cmp(&pts[*b].x)).unwrap_or(0);
    let walk = |from: usize, to: usize| -> Vec<DVec3> {
        let mut out = vec![pts[from]];
        let mut k = from;
        while k != to {
            k = (k + 1) % n;
            out.push(pts[k]);
        }
        out
    };
    let a = walk(right, left);
    let mut b = walk(left, right);
    b.reverse();
    let mean_y = |c: &[DVec3]| c.iter().map(|p| p.y).sum::<f64>() / c.len().max(1) as f64;
    let (upper, lower) = if mean_y(&a) >= mean_y(&b) { (a, b) } else { (b, a) };
    let samples = samples.max(5);
    let upper = resample(&upper, samples);
    let lower = resample(&lower, samples);
    let (cr, cl) = (pts[right], pts[left]);
    let chord = |x: f64| cr.y + (cl.y - cr.y) * (x - cr.x) / (cl.x - cr.x).max(1e-12);
    let upper_height = upper.iter().map(|p| p.y - chord(p.x)).fold(0.0, f64::max);
    let lower_height = lower.iter().map(|p| chord(p.x) - p.y).fold(0.0, f64::max);
    let mid = 0.5 * (cr.x + cl.x);
    let third = (cl.x - cr.x) / 6.0;
    let at = |x: f64| height_at(&upper, x).map_or(0.0, |y| y - chord(x));
    let peaks = at(mid - third).max(at(mid + third));
    let bow = (peaks - at(mid)).max(0.0);
    let arr = |v: &DVec3| v.to_array();
    Ok(LipContour {
        corners: [arr(&cr), arr(&cl)],
        upper: upper.iter().map(arr).collect(),
        lower: lower.iter().map(arr).collect(),
        width_m: cr.distance(cl),
        upper_height_m: upper_height,
        lower_height_m: lower_height,
        bow_m: bow,
    })
}

/// Marker moves (head frame, model units) the contour asks for: the mouth corners to the contour's corners, the
/// upper and lower lip markers up or down to the borders at their own x. Only x and y move; depth stays the
/// model's. `points` are the current marker positions in metres, indexed as the face's landmarks.
pub fn lip_moves(face: &Face, contour: &LipContour, points: &[DVec3], metres_per_unit: f64) -> Vec<(usize, [f32; 3])> {
    let mut out = Vec::new();
    let upper: Vec<DVec3> = contour.upper.iter().map(|p| DVec3::from(*p)).collect();
    let lower: Vec<DVec3> = contour.lower.iter().map(|p| DVec3::from(*p)).collect();
    let mut push = |name: &str, target: Option<(f64, f64)>| {
        if let (Some(m), Some((x, y))) = (face.marker(name), target) {
            if let Some(p) = points.get(m) {
                let d = DVec3::new(x - p.x, y - p.y, 0.0) / metres_per_unit;
                out.push((m, d.as_vec3().to_array()));
            }
        }
    };
    let corner = |k: usize| Some((contour.corners[k][0], contour.corners[k][1]));
    push("mouth_r", corner(0));
    push("mouth_l", corner(1));
    let border = |name: &str, chain: &[DVec3]| face.marker(name).and_then(|m| points.get(m)).and_then(|p| height_at(chain, p.x).map(|y| (p.x, y)));
    let up = border("lip_upper", &upper);
    let low = border("lip_lower", &lower);
    push("lip_upper", up);
    push("lip_lower", low);
    out
}
