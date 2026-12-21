use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::rng::Rng;

/// Where a root sits: a scalp triangle and barycentric weights, so the root follows the scalp when it moves.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub triangle: u32,
    pub bary: [f32; 3],
}

/// The surface hair grows from, in the head frame (metres): triangles with a growth density per vertex (0 to 1,
/// 0 where no hair grows), and the chart centre roots are measured from.
#[derive(Debug, Clone)]
pub struct Scalp {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub density: Vec<f32>,
    pub centre: Vec3,
}

pub fn vertex_normals(positions: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for t in triangles {
        let (a, b, c) = (positions[t[0] as usize], positions[t[1] as usize], positions[t[2] as usize]);
        let n = (b - a).cross(c - a);
        for v in t {
            acc[*v as usize] += n;
        }
    }
    acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y)).collect()
}

/// The closest point to `p` on triangle (a, b, c) as barycentric weights (Ericson, Real-Time Collision Detection 5.1.5).
pub fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    [1.0 - v - w, v, w]
}

impl Scalp {
    /// A scalp from a mesh in the head frame; triangles where every vertex has zero density are dropped.
    pub fn new(positions: Vec<Vec3>, triangles: Vec<[u32; 3]>, density: Vec<f32>, centre: Vec3) -> Result<Scalp, String> {
        if density.len() != positions.len() {
            return Err(format!("{} densities for {} scalp vertices", density.len(), positions.len()));
        }
        if let Some(t) = triangles.iter().find(|t| t.iter().any(|v| *v as usize >= positions.len())) {
            return Err(format!("scalp triangle {t:?} is out of range"));
        }
        let triangles: Vec<[u32; 3]> = triangles.into_iter().filter(|t| t.iter().any(|v| density[*v as usize] > 0.0)).collect();
        if triangles.is_empty() {
            return Err("the scalp has no triangle where hair grows".into());
        }
        let normals = vertex_normals(&positions, &triangles);
        Ok(Scalp { positions, normals, triangles, density, centre })
    }

    fn corners(&self, b: &Binding) -> [usize; 3] {
        let t = self.triangles[(b.triangle as usize).min(self.triangles.len() - 1)];
        [t[0] as usize, t[1] as usize, t[2] as usize]
    }

    pub fn point(&self, b: &Binding) -> Vec3 {
        self.point_on(&self.positions, b)
    }

    /// The root of `b` on another placement of the same mesh (a posed or reshaped head).
    pub fn point_on(&self, positions: &[Vec3], b: &Binding) -> Vec3 {
        let c = self.corners(b);
        positions[c[0]] * b.bary[0] + positions[c[1]] * b.bary[1] + positions[c[2]] * b.bary[2]
    }

    pub fn normal(&self, b: &Binding) -> Vec3 {
        let c = self.corners(b);
        (self.normals[c[0]] * b.bary[0] + self.normals[c[1]] * b.bary[1] + self.normals[c[2]] * b.bary[2]).try_normalize().unwrap_or(Vec3::Y)
    }

    pub fn density_at(&self, b: &Binding) -> f32 {
        let c = self.corners(b);
        self.density[c[0]] * b.bary[0] + self.density[c[1]] * b.bary[1] + self.density[c[2]] * b.bary[2]
    }

    fn area(&self, t: &[u32; 3]) -> f32 {
        let (a, b, c) = (self.positions[t[0] as usize], self.positions[t[1] as usize], self.positions[t[2] as usize]);
        0.5 * (b - a).cross(c - a).length()
    }

    /// The area where hair grows, weighted by density (square metres).
    pub fn hair_area(&self) -> f32 {
        self.triangles.iter().map(|t| self.area(t) * t.iter().map(|v| self.density[*v as usize]).sum::<f32>() / 3.0).sum()
    }

    /// `count` roots spread evenly over the scalp, sparser where the density is low: density-weighted candidates,
    /// then farthest-point selection with distances scaled by the root density.
    pub fn sample(&self, count: usize, seed: u64) -> Vec<Binding> {
        let candidates = self.candidates(count * 6 + 16, seed);
        if candidates.len() <= count {
            return candidates.into_iter().map(|c| c.0).collect();
        }
        let pts: Vec<Vec3> = candidates.iter().map(|c| self.point(&c.0)).collect();
        let scale: Vec<f32> = candidates.iter().map(|c| c.1.max(0.05).sqrt()).collect();
        let mut best = vec![f32::INFINITY; pts.len()];
        let mut chosen = Vec::with_capacity(count);
        let mut pick = 0usize;
        for _ in 0..count {
            chosen.push(candidates[pick].0);
            let q = pts[pick];
            best[pick] = -1.0;
            let mut next = (0usize, -1.0f32);
            for (i, p) in pts.iter().enumerate() {
                if best[i] < 0.0 {
                    continue;
                }
                let d = p.distance(q) * scale[i];
                if d < best[i] {
                    best[i] = d;
                }
                if best[i] > next.1 {
                    next = (i, best[i]);
                }
            }
            pick = next.0;
            if next.1 < 0.0 {
                break;
            }
        }
        chosen
    }

    /// `n` random points by area times density, each with its density; points are kept with probability density
    /// over the triangle's largest vertex density, so the hairline thins out.
    pub fn candidates(&self, n: usize, seed: u64) -> Vec<(Binding, f32)> {
        let weights: Vec<f32> = self.triangles.iter().map(|t| self.area(t) * t.iter().map(|v| self.density[*v as usize]).fold(0.0f32, f32::max)).collect();
        let mut cdf = Vec::with_capacity(weights.len());
        let mut s = 0.0f32;
        for w in &weights {
            s += w;
            cdf.push(s);
        }
        if s <= 0.0 {
            return Vec::new();
        }
        let mut rng = Rng::new(seed);
        let mut out = Vec::with_capacity(n);
        let mut tries = 0;
        while out.len() < n && tries < n * 40 {
            tries += 1;
            let r = rng.unit() * s;
            let k = cdf.partition_point(|c| *c < r).min(self.triangles.len() - 1);
            let (u, v) = (rng.unit().sqrt(), rng.unit());
            let b = Binding { triangle: k as u32, bary: [1.0 - u, u * (1.0 - v), u * v] };
            let d = self.density_at(&b);
            let top = self.triangles[k].iter().map(|v| self.density[*v as usize]).fold(0.0f32, f32::max);
            if top > 0.0 && rng.unit() * top <= d {
                out.push((b, d));
            }
        }
        out
    }

    /// The binding of the scalp point closest to `p`.
    pub fn nearest(&self, p: Vec3) -> Binding {
        let mut best = (f32::INFINITY, Binding { triangle: 0, bary: [1.0, 0.0, 0.0] });
        for (i, t) in self.triangles.iter().enumerate() {
            let (a, b, c) = (self.positions[t[0] as usize], self.positions[t[1] as usize], self.positions[t[2] as usize]);
            let w = closest_on_triangle(p, a, b, c);
            let q = a * w[0] + b * w[1] + c * w[2];
            let d = q.distance_squared(p);
            if d < best.0 {
                best = (d, Binding { triangle: i as u32, bary: w });
            }
        }
        best.1
    }

    /// The root's chart coordinates about the centre, in radians: azimuth (0 at the front, positive to the
    /// body's left) and elevation (0 level with the centre, positive up).
    pub fn chart(&self, p: Vec3) -> (f32, f32) {
        let d = p - self.centre;
        (d.x.atan2(d.z), d.y.atan2((d.x * d.x + d.z * d.z).sqrt()))
    }

    /// Root texture coordinates in the scalp's own chart: u by azimuth, v by elevation.
    pub fn uv(&self, p: Vec3) -> [f32; 2] {
        let (a, e) = self.chart(p);
        [0.5 + a / std::f32::consts::TAU, 0.5 + e / std::f32::consts::PI]
    }

    /// The rotation and translation that best carry this scalp onto `posed` (the same vertices placed elsewhere),
    /// weighted by density: Horn's closed form with unit quaternions (1987).
    pub fn rigid_fit(&self, posed: &[Vec3]) -> (Quat, Vec3) {
        let w: Vec<f32> = self.density.iter().map(|d| if *d > 0.0 { 1.0 } else { 0.0 }).collect();
        rigid_fit(&self.positions, posed, &w)
    }
}

/// The weighted best rotation and translation from `from` to `to` (Horn 1987): x' = R x + t.
pub fn rigid_fit(from: &[Vec3], to: &[Vec3], weights: &[f32]) -> (Quat, Vec3) {
    let n = from.len().min(to.len());
    let total: f32 = (0..n).map(|i| weights.get(i).copied().unwrap_or(1.0)).sum();
    if total <= 0.0 {
        return (Quat::IDENTITY, Vec3::ZERO);
    }
    let w = |i: usize| weights.get(i).copied().unwrap_or(1.0);
    let ca = (0..n).map(|i| from[i] * w(i)).sum::<Vec3>() / total;
    let cb = (0..n).map(|i| to[i] * w(i)).sum::<Vec3>() / total;
    let mut s = [[0.0f64; 3]; 3];
    for i in 0..n {
        let (a, b) = ((from[i] - ca) * w(i), to[i] - cb);
        let (a, b) = (a.to_array(), b.to_array());
        for r in 0..3 {
            for c in 0..3 {
                s[r][c] += a[r] as f64 * b[c] as f64;
            }
        }
    }
    let (sxx, sxy, sxz, syx, syy, syz, szx, szy, szz) = (s[0][0], s[0][1], s[0][2], s[1][0], s[1][1], s[1][2], s[2][0], s[2][1], s[2][2]);
    let m = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let shift: f64 = m.iter().map(|r| r.iter().map(|x| x.abs()).sum::<f64>()).fold(0.0, f64::max) + 1e-12;
    let mut q = [1.0f64, 0.0, 0.0, 0.0];
    for _ in 0..200 {
        let mut next = [0.0f64; 4];
        for r in 0..4 {
            next[r] = shift * q[r] + (0..4).map(|c| m[r][c] * q[c]).sum::<f64>();
        }
        let len = next.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
        let done = (0..4).map(|k| (next[k] / len - q[k]).abs()).fold(0.0, f64::max) < 1e-12;
        q = next.map(|x| x / len);
        if done {
            break;
        }
    }
    let rot = Quat::from_xyzw(q[1] as f32, q[2] as f32, q[3] as f32, q[0] as f32).normalize();
    (rot, cb - rot * ca)
}
