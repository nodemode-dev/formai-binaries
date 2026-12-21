use frg_core::{Document, SkinSet};
use frg_drive::Skel;
use glam::{DVec3, Mat4, Quat, Vec3};

use crate::infl::{read, Infl};

/// How the influence reduction runs: `limit` influences per vertex (1 to 4) and a ridge relative to the error
/// matrix's trace, which only matters when sample poses cannot tell two influences apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReduceOptions {
    pub limit: usize,
    pub ridge: f64,
}

impl Default for ReduceOptions {
    fn default() -> Self {
        ReduceOptions { limit: 4, ridge: 1e-9 }
    }
}

/// A reduced skin: one four-wide set, how many vertices had more influences than the limit, and the error the
/// reduction leaves against the full weights over the sample poses (root mean square displacement per vertex, in
/// the mesh's units): its mean over the reduced vertices and its largest, with the vertex that has it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reduced {
    pub skin: SkinSet,
    pub reduced: usize,
    pub mean_error: f32,
    pub max_error: f32,
    pub worst_vertex: Option<usize>,
}

fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 = mix(self.0);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Deterministic sample poses for the reduction: `count` sets of local matrices, each joint turned from rest about
/// a random axis by a random angle up to `degrees`, from a seeded generator (no clock).
pub fn sample_poses(doc: &Document, count: usize, degrees: f32, seed: u64) -> Result<Vec<Vec<Mat4>>, String> {
    let skel = Skel::new(doc).ok_or("the document has no skeleton")?;
    let mut rng = Rng(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let locals = skel
            .rest
            .iter()
            .map(|rest| {
                let z = rng.unit() * 2.0 - 1.0;
                let a = rng.unit() * std::f32::consts::TAU;
                let r = (1.0 - z * z).max(0.0).sqrt();
                let axis = Vec3::new(r * a.cos(), r * a.sin(), z);
                let angle = (rng.unit() * 2.0 - 1.0) * degrees.to_radians();
                *rest * Mat4::from_quat(Quat::from_axis_angle(axis, angle))
            })
            .collect();
        out.push(locals);
    }
    Ok(out)
}

fn solve_face(g: &[f64], n: usize, face: &[usize], ridge: f64) -> Option<(Vec<f64>, f64)> {
    let m = face.len();
    if m == 1 {
        let c = g[face[0] * n + face[0]];
        return c.is_finite().then(|| (vec![1.0], c.max(0.0)));
    }
    let mut a = vec![0.0f64; m * m];
    for (i, fi) in face.iter().enumerate() {
        for (j, fj) in face.iter().enumerate() {
            a[i * m + j] = g[fi * n + fj];
        }
        a[i * m + i] += ridge;
    }
    for j in 0..m {
        let mut d = a[j * m + j];
        for k in 0..j {
            d -= a[j * m + k] * a[j * m + k];
        }
        if d <= 0.0 {
            return None;
        }
        let d = d.sqrt();
        a[j * m + j] = d;
        for i in j + 1..m {
            let mut s = a[i * m + j];
            for k in 0..j {
                s -= a[i * m + k] * a[j * m + k];
            }
            a[i * m + j] = s / d;
        }
    }
    let mut x = vec![1.0f64; m];
    for i in 0..m {
        let mut s = x[i];
        for k in 0..i {
            s -= a[i * m + k] * x[k];
        }
        x[i] = s / a[i * m + i];
    }
    for i in (0..m).rev() {
        let mut s = x[i];
        for k in i + 1..m {
            s -= a[k * m + i] * x[k];
        }
        x[i] = s / a[i * m + i];
    }
    let total: f64 = x.iter().sum();
    if total.abs() < 1e-300 {
        return None;
    }
    let w: Vec<f64> = x.iter().map(|v| v / total).collect();
    if w.iter().any(|v| *v < -1e-12) {
        return None;
    }
    let mut cost = 0.0;
    for (i, fi) in face.iter().enumerate() {
        for (j, fj) in face.iter().enumerate() {
            cost += w[i] * w[j] * g[fi * n + fj];
        }
    }
    Some((w, cost))
}

/// The best weights on at most `limit` of a vertex's influences: the minimiser of the animated error against the
/// full weights over the sample poses, subject to non-negative weights that sum to one. The columns are each
/// influence's skinned position minus the full skin's position, so the error is w' G w with G their Gram matrix and
/// the full weights in its null space; every face of the simplex with at most `limit` corners is solved in closed
/// form (G restricted to the face, its inverse applied to ones, normalised), the feasible ones are compared, and
/// the cheapest is the exact optimum.
pub fn reduce_vertex(columns: &[Vec<DVec3>], limit: usize, ridge: f64) -> Option<(Vec<(usize, f64)>, f64)> {
    let n = columns.len();
    if n == 0 {
        return None;
    }
    let mut g = vec![0.0f64; n * n];
    for i in 0..n {
        for j in i..n {
            let d: f64 = columns[i].iter().zip(&columns[j]).map(|(a, b)| a.dot(*b)).sum();
            g[i * n + j] = d;
            g[j * n + i] = d;
        }
    }
    let trace: f64 = (0..n).map(|i| g[i * n + i]).sum::<f64>().max(1e-30);
    let ridge = ridge * trace / n as f64;
    let mut best: Option<(Vec<(usize, f64)>, f64)> = None;
    for mask in 1u32..(1u32 << n) {
        if mask.count_ones() as usize > limit {
            continue;
        }
        let face: Vec<usize> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
        if let Some((w, cost)) = solve_face(&g, n, &face, ridge) {
            if best.as_ref().is_none_or(|b| cost < b.1 - 1e-18) {
                best = Some((face.into_iter().zip(w).collect(), cost));
            }
        }
    }
    best
}

/// Reduces a skinned mesh of a document to at most `limit` (4) influences per vertex, the copy for renderers that
/// only read `JOINTS_0`: per vertex the exact small QP of `reduce_vertex` over the sample poses' skinning
/// palettes. Vertices already within the limit keep their weights. The mesh is not changed; the caller stores the
/// returned set.
pub fn reduce(doc: &Document, mesh: usize, poses: &[Vec<Mat4>], options: &ReduceOptions) -> Result<Reduced, String> {
    let skel = Skel::new(doc).ok_or("the document has no skeleton")?;
    let m = doc.meshes.get(mesh).ok_or_else(|| format!("mesh {mesh} does not exist"))?;
    if !m.skinned() {
        return Err(format!("mesh {} is not skinned", m.name));
    }
    if poses.is_empty() {
        return Err("the reduction needs sample poses".into());
    }
    let limit = options.limit.clamp(1, 4);
    let palettes: Vec<Vec<Mat4>> = poses.iter().map(|p| skel.skin(p)).collect();
    let n = m.positions.len();
    let mut skin = SkinSet { joints: vec![[0; 4]; n], weights: vec![[0.0; 4]; n] };
    let (mut reduced, mut sum, mut max, mut worst) = (0usize, 0.0f64, 0.0f32, None);
    for v in 0..n {
        let full: Infl = read(m, v).into_iter().filter(|e| (e.0 as usize) < skel.len()).collect();
        let total: f32 = full.iter().map(|e| e.1).sum();
        if full.is_empty() || total <= 0.0 {
            continue;
        }
        let kept: Vec<(u16, f32)> = if full.len() <= limit {
            full.iter().map(|e| (e.0, e.1 / total)).collect()
        } else {
            let r = Vec3::from(m.positions[v]);
            let mut columns: Vec<Vec<DVec3>> = vec![Vec::with_capacity(palettes.len()); full.len()];
            for pal in &palettes {
                let ys: Vec<DVec3> = full.iter().map(|e| pal[e.0 as usize].transform_point3(r).as_dvec3()).collect();
                let x: DVec3 = ys.iter().zip(&full).map(|(y, e)| *y * (e.1 / total) as f64).sum();
                for (k, y) in ys.into_iter().enumerate() {
                    columns[k].push(y - x);
                }
            }
            let (w, cost) = reduce_vertex(&columns, limit, options.ridge).ok_or_else(|| format!("vertex {v} has no feasible reduction"))?;
            let err = (cost.max(0.0) / palettes.len() as f64).sqrt() as f32;
            reduced += 1;
            sum += err as f64;
            if err > max || worst.is_none() {
                max = max.max(err);
                worst = Some(v);
            }
            let mut out: Vec<(u16, f32)> = w.into_iter().map(|(k, x)| (full[k].0, x.max(0.0) as f32)).filter(|e| e.1 > 0.0).collect();
            out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let t: f32 = out.iter().map(|e| e.1).sum();
            out.iter_mut().for_each(|e| e.1 /= t);
            out
        };
        for (slot, (j, w)) in kept.into_iter().take(4).enumerate() {
            skin.joints[v][slot] = j;
            skin.weights[v][slot] = w;
        }
    }
    Ok(Reduced { skin, reduced, mean_error: if reduced > 0 { (sum / reduced as f64) as f32 } else { 0.0 }, max_error: max, worst_vertex: worst })
}

/// The same error measure for any weights, for comparison: root mean square displacement over the poses of a
/// four-wide set against the mesh's full weights, per vertex.
pub fn error_of(doc: &Document, mesh: usize, poses: &[Vec<Mat4>], skin: &SkinSet) -> Result<Vec<f32>, String> {
    let skel = Skel::new(doc).ok_or("the document has no skeleton")?;
    let m = doc.meshes.get(mesh).ok_or_else(|| format!("mesh {mesh} does not exist"))?;
    let palettes: Vec<Vec<Mat4>> = poses.iter().map(|p| skel.skin(p)).collect();
    let mut out = Vec::with_capacity(m.positions.len());
    for v in 0..m.positions.len() {
        let r = Vec3::from(m.positions[v]);
        let full = read(m, v);
        let total: f32 = full.iter().map(|e| e.1).sum::<f32>().max(1e-12);
        let mut acc = 0.0f64;
        for pal in &palettes {
            let at = |j: u16| pal.get(j as usize).map_or(r, |x| x.transform_point3(r));
            let a: Vec3 = full.iter().map(|e| at(e.0) * (e.1 / total)).sum();
            let s: f32 = skin.weights.get(v).map_or(0.0, |w| w.iter().sum());
            let b: Vec3 = (0..4).filter_map(|k| skin.joints.get(v).zip(skin.weights.get(v)).map(|(j, w)| at(j[k]) * (w[k] / s.max(1e-12)))).sum();
            acc += (a - b).length_squared() as f64;
        }
        out.push((acc / palettes.len().max(1) as f64).sqrt() as f32);
    }
    Ok(out)
}
