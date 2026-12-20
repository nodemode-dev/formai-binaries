use frg_core::Document;
use glam::{Mat4, Vec3};

pub fn mesh_world(doc: &Document, mi: usize) -> Vec<Vec3> {
    let Some(mesh) = doc.meshes.get(mi) else { return Vec::new() };
    let m = if mesh.skinned() {
        Mat4::IDENTITY
    } else {
        let world = doc.world_matrices();
        doc.nodes.iter().position(|n| n.meshes.contains(&mi)).map_or(Mat4::IDENTITY, |ni| world[ni])
    };
    mesh.positions.iter().map(|p| m.transform_point3(Vec3::from(*p))).collect()
}

pub fn joint_pos(doc: &Document, j: usize) -> Option<Vec3> {
    let sk = doc.skeleton.as_ref()?;
    let j = sk.joints.get(j)?;
    Some(Mat4::from_cols_array(&j.inverse_bind).inverse().w_axis.truncate())
}

pub fn sphere_fit(pts: &[Vec3]) -> Option<(Vec3, f32, f32)> {
    if pts.len() < 8 {
        return None;
    }
    let mean = pts.iter().fold(Vec3::ZERO, |a, p| a + *p) / pts.len() as f32;
    let mut a = [[0f64; 4]; 4];
    let mut b = [0f64; 4];
    for p in pts {
        let q = (*p - mean).as_dvec3();
        let row = [2.0 * q.x, 2.0 * q.y, 2.0 * q.z, 1.0];
        let rhs = q.length_squared();
        for i in 0..4 {
            for j in 0..4 {
                a[i][j] += row[i] * row[j];
            }
            b[i] += row[i] * rhs;
        }
    }
    for i in 0..4 {
        let mut best = i;
        for r in i + 1..4 {
            if a[r][i].abs() > a[best][i].abs() {
                best = r;
            }
        }
        if a[best][i].abs() < 1e-18 {
            return None;
        }
        a.swap(i, best);
        b.swap(i, best);
        for r in i + 1..4 {
            let f = a[r][i] / a[i][i];
            let pivot = a[i];
            for (x, p) in a[r][i..].iter_mut().zip(&pivot[i..]) {
                *x -= f * p;
            }
            b[r] -= f * b[i];
        }
    }
    let mut x = [0f64; 4];
    for i in (0..4).rev() {
        let mut s = b[i];
        for c in i + 1..4 {
            s -= a[i][c] * x[c];
        }
        x[i] = s / a[i][i];
    }
    let c = glam::DVec3::new(x[0], x[1], x[2]);
    let r2 = x[3] + c.length_squared();
    if r2 <= 0.0 {
        return None;
    }
    let r = r2.sqrt();
    let mut err = 0.0f64;
    for p in pts {
        let q = (*p - mean).as_dvec3();
        let e = ((q - c).length() - r) / r;
        err += e * e;
    }
    let rms = (err / pts.len() as f64).sqrt() as f32;
    Some((mean + c.as_vec3(), r as f32, rms))
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
