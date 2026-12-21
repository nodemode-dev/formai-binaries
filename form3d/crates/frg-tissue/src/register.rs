use frg_body::{BodyModel, Shape};
use frg_facesolve::{Face, Lu};
use glam::{DMat3, DVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::atlas::SkullAtlas;
use crate::prism::normals;

const TPS_SMOOTHING: f64 = 0.004;
const MM: f64 = 0.001;

/// One landmark pair of a registration: the atlas landmark, the skin vertex its marker sits on, where the bone
/// should be under that skin (metres, model frame), and how far the registered landmark lands from it (mm) after
/// the similarity alone and after the warp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pair {
    pub landmark: String,
    pub vertex: u32,
    pub target: [f64; 3],
    pub similarity_mm: f64,
    pub warped_mm: f64,
}

/// The skull atlas registered to one body's head: a similarity (scale, rotation, translation) from atlas
/// millimetres to model metres fitted to the landmark pairs, then a thin-plate warp of the remaining misfit.
/// `skull` is the registered skull in metres, in the frame of `BodyModel::rest_standing` scaled to metres.
#[derive(Debug, Clone)]
pub struct Registration {
    pub scale: f64,
    pub rotation: DMat3,
    pub translation: DVec3,
    centres: Vec<DVec3>,
    weights: Vec<DVec3>,
    affine: [DVec3; 4],
    pub skull: Vec<DVec3>,
    pub pairs: Vec<Pair>,
    pub metres_per_unit: f64,
}

fn jacobi4(mut a: [[f64; 4]; 4]) -> ([f64; 4], [[f64; 4]; 4]) {
    let mut v = [[0.0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..64 {
        let off: f64 = (0..4).flat_map(|i| (i + 1..4).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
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

/// The similarity that best maps `src` onto `dst` in the least-squares sense (Horn's quaternion method for the
/// rotation, then the optimal scale and translation).
pub fn similarity(src: &[DVec3], dst: &[DVec3]) -> (f64, DMat3, DVec3) {
    let n = src.len().max(1) as f64;
    let ms = src.iter().copied().sum::<DVec3>() / n;
    let md = dst.iter().copied().sum::<DVec3>() / n;
    let mut s = [[0.0f64; 3]; 3];
    for (a, b) in src.iter().zip(dst) {
        let (a, b) = (*a - ms, *b - md);
        let (a, b) = (a.to_array(), b.to_array());
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += a[i] * b[j];
            }
        }
    }
    let (sxx, sxy, sxz, syx, syy, syz, szx, szy, szz) = (s[0][0], s[0][1], s[0][2], s[1][0], s[1][1], s[1][2], s[2][0], s[2][1], s[2][2]);
    let nmat = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let (values, vectors) = jacobi4(nmat);
    let best = (0..4).max_by(|a, b| values[*a].total_cmp(&values[*b])).unwrap_or(0);
    let q = glam::DQuat::from_xyzw(vectors[1][best], vectors[2][best], vectors[3][best], vectors[0][best]).normalize();
    let rotation = DMat3::from_quat(q);
    let num: f64 = src.iter().zip(dst).map(|(a, b)| (*b - md).dot(rotation * (*a - ms))).sum();
    let den: f64 = src.iter().map(|a| (*a - ms).length_squared()).sum::<f64>().max(1e-30);
    let scale = num / den;
    (scale, rotation, md - rotation * ms * scale)
}

/// The scales `similarity_checked` accepts by default when both point sets are in the same units.
pub const SCALE_RANGE: [f64; 2] = [0.2, 5.0];

/// `similarity` with sanity limits, for an app that must tell the user a view could not be registered: at least
/// three matched finite points, a source that is not one point or one line, a scale inside `scale_range` (for
/// points in different units, give the range in those units' ratio) and, when given, a translation no longer than
/// `max_offset` (in the destination's units; for normalised photo coordinates a few frame sizes).
pub fn similarity_checked(src: &[DVec3], dst: &[DVec3], scale_range: [f64; 2], max_offset: Option<f64>) -> Result<(f64, DMat3, DVec3), String> {
    if src.len() != dst.len() || src.len() < 3 {
        return Err("registration needs at least three matched points".into());
    }
    if src.iter().chain(dst).any(|p| !p.is_finite()) {
        return Err("registration points must be finite".into());
    }
    let n = src.len() as f64;
    let spread = |pts: &[DVec3]| -> (f64, f64) {
        let c = pts.iter().copied().sum::<DVec3>() / n;
        let size = pts.iter().map(|p| (*p - c).length_squared()).sum::<f64>().sqrt();
        let far = pts.iter().copied().max_by(|a, b| (*a - c).length_squared().total_cmp(&(*b - c).length_squared())).unwrap_or(c);
        let axis = (far - c).normalize_or_zero();
        let off = pts.iter().map(|p| { let d = *p - c; (d - axis * d.dot(axis)).length() }).fold(0.0f64, f64::max);
        (size, off)
    };
    let (size_s, off_s) = spread(src);
    let (size_d, _) = spread(dst);
    if size_s <= 1e-12 || size_d <= 1e-12 || off_s <= 1e-6 * size_s {
        return Err("the points do not spread enough to register (they are one point or one line)".into());
    }
    let (scale, rotation, translation) = similarity(src, dst);
    if !(scale.is_finite() && translation.is_finite()) || scale < scale_range[0] || scale > scale_range[1] {
        return Err(format!("the registration's scale {scale:.4} is outside {:.3} to {:.3}; check the points match", scale_range[0], scale_range[1]));
    }
    if let Some(limit) = max_offset {
        if translation.length() > limit {
            return Err(format!("the registration moves the points by {:.3}, more than {limit:.3}; check the view and crop", translation.length()));
        }
    }
    Ok((scale, rotation, translation))
}

impl Registration {
    fn similar(&self, atlas_mm: DVec3) -> DVec3 {
        self.rotation * (atlas_mm * MM) * self.scale + self.translation
    }

    /// An atlas point (millimetres) in the model frame (metres).
    pub fn map(&self, atlas_mm: Vec3) -> DVec3 {
        let p = self.similar(atlas_mm.as_dvec3());
        let mut out = p + self.affine[0] + self.affine[1] * p.x + self.affine[2] * p.y + self.affine[3] * p.z;
        for (c, w) in self.centres.iter().zip(&self.weights) {
            out += *w * p.distance(*c);
        }
        out
    }

    /// The registered skull in the model's own units (for `BodyModel::rest_standing` space).
    pub fn skull_in_model_units(&self) -> Vec<Vec3> {
        self.skull.iter().map(|p| (*p / self.metres_per_unit).as_vec3()).collect()
    }
}

/// Registers the atlas to the head of `model` with `shape`: each atlas landmark is paired with the point the
/// tissue depth puts under its marker's skin vertex (inward along the skin normal); the back and sides of the head,
/// which carry no face marker, take the skin vertex where a ray out of the roughly placed landmark leaves the head.
pub fn register(model: &BodyModel, shape: &Shape, atlas: &SkullAtlas) -> Result<Registration, String> {
    let face = Face::new(model)?;
    let mpu = model.metres_per_unit as f64;
    let rest: Vec<DVec3> = model.rest_standing(shape)?.iter().map(|p| p.as_dvec3() * mpu).collect();
    let normal = normals(&rest, model.triangles());
    let inside = |v: u32, depth_mm: f32| rest[v as usize] - normal[v as usize] * (depth_mm as f64 * MM);
    let mut src = Vec::new();
    let mut dst = Vec::new();
    let mut pairs = Vec::new();
    let mut later = Vec::new();
    for l in &atlas.landmarks {
        if let Some(m) = face.marker(&l.marker) {
            let v = face.landmarks[m].vertex;
            src.push(Vec3::from(l.point).as_dvec3());
            dst.push(inside(v, l.depth_mm));
            pairs.push((l.name.clone(), v));
        } else {
            later.push(l);
        }
    }
    if src.len() < 4 {
        return Err(format!("{}: only {} atlas landmarks have a face marker", model.name, src.len()));
    }
    let to_m: Vec<DVec3> = src.iter().map(|p| *p * MM).collect();
    let (s0, r0, t0) = similarity_checked(&to_m, &dst, SCALE_RANGE, None).map_err(|e| format!("{}: the skull atlas does not fit this head: {e}", model.name))?;
    for l in later {
        let outward = match l.marker.as_str() {
            "head_back" => DVec3::NEG_Z,
            "head_side_l" => DVec3::X,
            "head_side_r" => DVec3::NEG_X,
            _ => continue,
        };
        let q = r0 * (Vec3::from(l.point).as_dvec3() * MM) * s0 + t0;
        let d = r0 * outward;
        let best = face.head.skin.iter().copied().filter(|v| (rest[*v as usize] - q).dot(d) > 0.0).min_by(|a, b| {
            let off = |v: u32| {
                let w = rest[v as usize] - q;
                (w - d * w.dot(d)).length()
            };
            off(*a).total_cmp(&off(*b))
        });
        if let Some(v) = best {
            src.push(Vec3::from(l.point).as_dvec3());
            dst.push(inside(v, l.depth_mm));
            pairs.push((l.name.clone(), v));
        }
    }
    let to_m: Vec<DVec3> = src.iter().map(|p| *p * MM).collect();
    let (scale, rotation, translation) = similarity_checked(&to_m, &dst, SCALE_RANGE, None).map_err(|e| format!("{}: the skull atlas does not fit this head: {e}", model.name))?;
    let mut reg = Registration { scale, rotation, translation, centres: Vec::new(), weights: Vec::new(), affine: [DVec3::ZERO; 4], skull: Vec::new(), pairs: Vec::new(), metres_per_unit: mpu };
    let centres: Vec<DVec3> = src.iter().map(|p| reg.similar(*p)).collect();
    let n = centres.len();
    let m = n + 4;
    let mut a = vec![0.0f64; m * m];
    for i in 0..n {
        for j in 0..n {
            a[i * m + j] = centres[i].distance(centres[j]);
        }
        a[i * m + i] += TPS_SMOOTHING;
        let row = [1.0, centres[i].x, centres[i].y, centres[i].z];
        for k in 0..4 {
            a[i * m + n + k] = row[k];
            a[(n + k) * m + i] = row[k];
        }
    }
    let lu = Lu::new(&a, m).ok_or("the skull warp is singular (landmarks in a plane?)")?;
    let mut weights = vec![DVec3::ZERO; n];
    let mut affine = [DVec3::ZERO; 4];
    for axis in 0..3 {
        let mut b = vec![0.0f64; m];
        for i in 0..n {
            b[i] = (dst[i] - centres[i])[axis];
        }
        let x = lu.solve(&b);
        for i in 0..n {
            weights[i][axis] = x[i];
        }
        for k in 0..4 {
            affine[k][axis] = x[n + k];
        }
    }
    reg.centres = centres;
    reg.weights = weights;
    reg.affine = affine;
    reg.pairs = pairs
        .into_iter()
        .zip(src.iter().zip(&dst))
        .map(|((landmark, vertex), (s, d))| Pair {
            landmark,
            vertex,
            target: d.to_array(),
            similarity_mm: reg.similar(*s).distance(*d) / MM,
            warped_mm: reg.map(s.as_vec3()).distance(*d) / MM,
        })
        .collect();
    reg.skull = atlas.positions.iter().map(|p| reg.map(*p)).collect();
    Ok(reg)
}
