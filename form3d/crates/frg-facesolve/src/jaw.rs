use frg_body::{BodyModel, Shape};
use glam::{Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::head::{Head, Landmark};

const ANGLE_RADIUS: f32 = 0.45;
const CHIN_RADIUS: f32 = 0.4;
const PLANE_BAND: f32 = 0.06;
const BEHIND: f32 = 0.15;
const PIVOT_DOWN: f32 = 0.05;
const PIVOT_FORWARD: f32 = 0.08;
const STEP_MM: f32 = 1.0;
const RIGID_WEIGHT: f32 = 0.9;

/// Jaw edits on the neutral face, in millimetres and degrees: the mandible's rest opening (`open_deg`, about the
/// jaw pivot's left-right axis), its rest protrusion and sideways set (`forward_mm`, `side_mm`), and shape changes:
/// the width across the jaw angles, the height of the angles, and the chin's projection, length and width.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JawEdit {
    pub open_deg: f32,
    pub forward_mm: f32,
    pub side_mm: f32,
    pub width_mm: f32,
    pub angle_height_mm: f32,
    pub chin_forward_mm: f32,
    pub chin_height_mm: f32,
    pub chin_width_mm: f32,
}

/// The range of each `JawEdit` field, in field order.
pub const JAW_LIMITS: [(&str, f32, f32); 8] = [
    ("open_deg", -2.0, 20.0),
    ("forward_mm", -6.0, 6.0),
    ("side_mm", -5.0, 5.0),
    ("width_mm", -16.0, 16.0),
    ("angle_height_mm", -10.0, 10.0),
    ("chin_forward_mm", -10.0, 10.0),
    ("chin_height_mm", -10.0, 10.0),
    ("chin_width_mm", -10.0, 10.0),
];

impl JawEdit {
    /// The edit with every field inside `JAW_LIMITS` (a non-finite value becomes 0).
    pub fn clamped(&self) -> JawEdit {
        let c = |v: f32, k: usize| if v.is_finite() { v.clamp(JAW_LIMITS[k].1, JAW_LIMITS[k].2) } else { 0.0 };
        JawEdit {
            open_deg: c(self.open_deg, 0),
            forward_mm: c(self.forward_mm, 1),
            side_mm: c(self.side_mm, 2),
            width_mm: c(self.width_mm, 3),
            angle_height_mm: c(self.angle_height_mm, 4),
            chin_forward_mm: c(self.chin_forward_mm, 5),
            chin_height_mm: c(self.chin_height_mm, 6),
            chin_width_mm: c(self.chin_width_mm, 7),
        }
    }

    pub fn is_zero(&self) -> bool {
        *self == JawEdit::default()
    }
}

/// The lower jaw's rigid motion in the model's rest space and units: `edit` is the rigid part of a `JawEdit` (rest
/// opening, protrusion, sideways set) about `pivot`, `motion` the best rigid fit of what the jaw controls of an
/// expression do to the mandible, and `total` the two together (motion after edit). Lower teeth and tongue ride
/// `total`, then the head joint's skinning carries them with the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JawMotion {
    pub pivot: Vec3,
    pub edit: Mat4,
    pub motion: Mat4,
    pub total: Mat4,
}

/// The mandible of a base: its weight on every mesh vertex (from the jaw joint's skin weights where the base has a
/// jaw joint, otherwise the shape region), the lower face its shape edits act in (below the plane through the
/// anatomical jaw hinge and the mouth line, always within the head mask, so the neck transition is the body's own),
/// the jaw joint, and the landmarks the shape edits are centred on. `weights` holds (vertex, motion, shape).
#[derive(Debug, Clone)]
pub struct JawRig {
    pub joint: Option<usize>,
    pub weights: Vec<(u32, f32, f32)>,
    gonion: [u32; 2],
    chin: u32,
    mouth: u32,
    ears: [u32; 2],
    height: f32,
    mm: f32,
}

fn wendland(d: f32) -> f32 {
    if d >= 1.0 {
        0.0
    } else {
        let a = 1.0 - d;
        a * a * a * a * (4.0 * d + 1.0)
    }
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl JawRig {
    pub fn new(model: &BodyModel, head: &Head, landmarks: &[Landmark]) -> Result<JawRig, String> {
        let find = |name: &str| landmarks.iter().find(|l| l.name == name).map(|l| l.vertex).ok_or_else(|| format!("{}: no {name} marker for the jaw", model.name));
        let head_joint = *model.role("head").and_then(|r| r.first()).ok_or_else(|| format!("{} has no head joint", model.name))?;
        let joint = (0..model.joints.len())
            .filter(|j| *j != head_joint && model.descends_from(*j, head_joint) && model.joints[*j].to_lowercase().contains("jaw"))
            .min_by_key(|j| {
                let mut depth = 0;
                let mut at = model.parents[*j];
                while let Some(p) = at {
                    depth += 1;
                    at = model.parents[p];
                }
                depth
            });
        let mut rig = JawRig {
            joint,
            weights: Vec::new(),
            gonion: [find("jaw_l")?, find("jaw_r")?],
            chin: find("chin")?,
            mouth: find("mouth")?,
            ears: [find("ear_l")?, find("ear_r")?],
            height: head.height,
            mm: 0.001 / model.metres_per_unit.max(1e-9),
        };
        let rest = model.rest(&Shape::default());
        let hinge = rig.hinge(&rest.positions);
        let up = (rest.positions[rig.mouth as usize] - hinge).cross(Vec3::X).normalize_or_zero();
        let band = PLANE_BAND * head.height;
        let mut shape = vec![0.0f32; model.vertex_count()];
        for v in head.vertices.iter().copied() {
            let p = rest.positions[v as usize];
            let below = smoothstep(-(p - hinge).dot(up) / band);
            let front = smoothstep(((p.z - hinge.z) / (BEHIND * head.height)) + 1.0);
            shape[v as usize] = below * front * head.mask[v as usize].min(1.0);
        }
        for (v, s) in shape.iter().enumerate() {
            let motion = match joint {
                Some(j) => model.influences_of(v).iter().filter(|(k, _)| model.descends_from(*k, j)).map(|(_, w)| *w).sum::<f32>().min(1.0),
                None => *s,
            };
            if motion > 0.0 || *s > 0.0 {
                rig.weights.push((v as u32, motion, *s));
            }
        }
        if rig.weights.is_empty() {
            return Err(format!("{}: the jaw has no vertices", model.name));
        }
        Ok(rig)
    }

    /// The anatomical jaw hinge on a rest body: just in front of and below the midpoint of the ear markers.
    pub fn hinge(&self, positions: &[Vec3]) -> Vec3 {
        let ear = (positions[self.ears[0] as usize] + positions[self.ears[1] as usize]) * 0.5;
        Vec3::new(0.0, ear.y - PIVOT_DOWN * self.height, ear.z + PIVOT_FORWARD * self.height)
    }

    /// The jaw pivot the rigid edits and the jaw motion turn about: the jaw joint where the base has one (so they
    /// agree with the joint's skinning), otherwise the anatomical hinge.
    pub fn pivot(&self, positions: &[Vec3], joints: &[Vec3]) -> Vec3 {
        if let Some(j) = self.joint {
            if let Some(p) = joints.get(j) {
                return *p;
            }
        }
        self.hinge(positions)
    }

    fn rigid(&self, edit: &JawEdit, pivot: Vec3) -> Mat4 {
        let t = Vec3::new(edit.side_mm, 0.0, edit.forward_mm) * self.mm;
        Mat4::from_translation(pivot + t) * Mat4::from_quat(Quat::from_rotation_x(edit.open_deg.to_radians())) * Mat4::from_translation(-pivot)
    }

    fn shape(&self, edit: &JawEdit, positions: &[Vec3], p: Vec3) -> Vec3 {
        let mm = self.mm;
        let mut u = Vec3::ZERO;
        let (gl, gr, c) = (positions[self.gonion[0] as usize], positions[self.gonion[1] as usize], positions[self.chin as usize]);
        if edit.width_mm != 0.0 || edit.angle_height_mm != 0.0 {
            let r = ANGLE_RADIUS * self.height;
            let (kl, kr) = (wendland(p.distance(gl) / r), wendland(p.distance(gr) / r));
            u.x += 0.5 * edit.width_mm * mm * (kl - kr);
            u.y += edit.angle_height_mm * mm * (kl + kr);
        }
        if edit.chin_forward_mm != 0.0 || edit.chin_height_mm != 0.0 || edit.chin_width_mm != 0.0 {
            let r = CHIN_RADIUS * self.height;
            let k = wendland(p.distance(c) / r);
            let half = (0.5 * gl.distance(gr)).max(1e-6) * 0.35;
            u.z += edit.chin_forward_mm * mm * k;
            u.y -= edit.chin_height_mm * mm * k;
            u.x += 0.5 * edit.chin_width_mm * mm * k * ((p.x - c.x) / half).clamp(-1.0, 1.0);
        }
        u
    }

    /// The jaw edit applied to `positions` (the neutral rest body with any face layer, model units, every vertex),
    /// with `deltas` (the expression's rest deltas on the same vertices) carried through the edit's local linear map,
    /// so an expression acts on the edited jaw. Returns the offset of every vertex from `positions`: the edit's move
    /// plus the carried deltas (unweighted deltas pass through unchanged outside the jaw).
    pub fn apply(&self, edit: &JawEdit, positions: &[Vec3], joints: &[Vec3], deltas: &[Vec3]) -> Vec<Vec3> {
        let edit = edit.clamped();
        let mut out: Vec<Vec3> = (0..positions.len()).map(|v| deltas.get(v).copied().unwrap_or(Vec3::ZERO)).collect();
        if edit.is_zero() {
            return out;
        }
        let pivot = self.pivot(positions, joints);
        let rigid = self.rigid(&edit, pivot);
        let linear = Mat3::from_mat4(rigid) - Mat3::IDENTITY;
        let h = STEP_MM * self.mm;
        let reshape = edit.width_mm != 0.0 || edit.angle_height_mm != 0.0 || edit.chin_forward_mm != 0.0 || edit.chin_height_mm != 0.0 || edit.chin_width_mm != 0.0;
        for (v, wm, ws) in &self.weights {
            let i = *v as usize;
            let Some(p) = positions.get(i).copied() else { continue };
            let mut moved = (rigid.transform_point3(p) - p) * *wm;
            let mut jacobian = Mat3::IDENTITY + linear * *wm;
            if reshape && *ws > 0.0 {
                moved += self.shape(&edit, positions, p) * *ws;
                let mut grad = Mat3::ZERO;
                for (axis, col) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                    *grad.col_mut(axis) = (self.shape(&edit, positions, p + col * h) - self.shape(&edit, positions, p - col * h)) / (2.0 * h);
                }
                jacobian += grad * *ws;
            }
            out[i] = moved + jacobian * out[i];
        }
        out
    }

    /// The lower jaw's rigid motion for teeth and tongue: the edit's rigid part, and the best rigid fit (Horn's
    /// quaternion method, weighted by the jaw weight above 0.9) of `jaw_deltas` (the rest deltas of the expression's
    /// jaw controls only, already carried through the edit) at the edited positions.
    pub fn motion(&self, edit: &JawEdit, positions: &[Vec3], joints: &[Vec3], jaw_deltas: &[Vec3]) -> JawMotion {
        let edit = edit.clamped();
        let pivot = self.pivot(positions, joints);
        let rigid = self.rigid(&edit, pivot);
        let edited = self.apply(&edit, positions, joints, &[]);
        let mut from = Vec::new();
        let mut to = Vec::new();
        let mut weights = Vec::new();
        for (v, w, _) in &self.weights {
            if *w < RIGID_WEIGHT {
                continue;
            }
            let i = *v as usize;
            let p = positions[i] + edited[i];
            from.push(p);
            to.push(p + jaw_deltas.get(i).copied().unwrap_or(Vec3::ZERO));
            weights.push(*w);
        }
        let motion = fit(&from, &to, &weights);
        JawMotion { pivot, edit: rigid, motion, total: motion * rigid }
    }
}

fn jacobi4(mut a: [[f64; 4]; 4]) -> ([f64; 4], [[f64; 4]; 4]) {
    let mut v = [[0.0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..64 {
        let mut off = 0.0;
        for (i, row) in a.iter().enumerate() {
            for (j, x) in row.iter().enumerate() {
                if i != j {
                    off += x * x;
                }
            }
        }
        if off < 1e-24 {
            break;
        }
        for p in 0..4 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-30 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (akp, akq) = (row[p], row[q]);
                    row[p] = c * akp - s * akq;
                    row[q] = s * akp + c * akq;
                }
                let (rp, rq) = (a[p], a[q]);
                a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
                a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
                for row in v.iter_mut() {
                    let (vp, vq) = (row[p], row[q]);
                    row[p] = c * vp - s * vq;
                    row[q] = s * vp + c * vq;
                }
            }
        }
    }
    ([a[0][0], a[1][1], a[2][2], a[3][3]], v)
}

/// The weighted rigid transform taking `from` to `to` best in the least-squares sense (Horn 1987).
pub(crate) fn fit(from: &[Vec3], to: &[Vec3], weights: &[f32]) -> Mat4 {
    let total: f64 = weights.iter().map(|w| *w as f64).sum();
    if from.len() < 3 || total <= 0.0 {
        return Mat4::IDENTITY;
    }
    let mean = |pts: &[Vec3]| -> glam::DVec3 { pts.iter().zip(weights).map(|(p, w)| p.as_dvec3() * *w as f64).sum::<glam::DVec3>() / total };
    let (ca, cb) = (mean(from), mean(to));
    let mut s = [[0.0f64; 3]; 3];
    for ((a, b), w) in from.iter().zip(to).zip(weights) {
        let (x, y) = (a.as_dvec3() - ca, b.as_dvec3() - cb);
        let (x, y) = ([x.x, x.y, x.z], [y.x, y.y, y.z]);
        for (i, row) in s.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell += *w as f64 * x[i] * y[j];
            }
        }
    }
    let [[sxx, sxy, sxz], [syx, syy, syz], [szx, szy, szz]] = s;
    let n = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let (values, vectors) = jacobi4(n);
    let best = (0..4).max_by(|a, b| values[*a].total_cmp(&values[*b])).unwrap_or(0);
    let q = Quat::from_xyzw(vectors[1][best] as f32, vectors[2][best] as f32, vectors[3][best] as f32, vectors[0][best] as f32).normalize();
    let t = cb.as_vec3() - q * ca.as_vec3();
    Mat4::from_rotation_translation(q, t)
}
