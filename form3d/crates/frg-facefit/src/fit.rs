use glam::{DMat4, DVec4, Mat3, Vec3};

use crate::geom::{adjacency, boundary_flags, edges, on_boundary, tri_normals, vertex_normals, TriGrid};

#[derive(Debug, Clone, Copy)]
pub struct Step {
    pub alpha: f64,
    pub beta: f64,
    pub iters: usize,
    pub max_d: f32,
    pub cos: f32,
}

pub fn default_steps() -> Vec<Step> {
    let alphas = [200.0, 100.0, 50.0, 25.0, 12.0, 6.0, 3.0, 1.5, 0.75, 0.4];
    let betas = [20.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.0, 0.0];
    alphas
        .iter()
        .zip(betas.iter())
        .enumerate()
        .map(|(i, (a, b))| Step { alpha: *a, beta: *b, iters: 3, max_d: 0.35 - 0.025 * i as f32, cos: 0.5 })
        .collect()
}

pub struct Input<'a> {
    pub src: &'a [Vec3],
    pub src_tris: &'a [[u32; 3]],
    pub data: &'a [bool],
    pub dst: &'a [Vec3],
    pub dst_tris: &'a [[u32; 3]],
    pub landmarks: &'a [(usize, Vec3)],
}

pub struct Fit {
    pub fitted: Vec<Vec3>,
    pub linear: Vec<Mat3>,
    pub matched: Vec<bool>,
    pub rms: f32,
    pub max: f32,
    pub coverage: f32,
    pub solves: usize,
}

type Cols = [Vec<[f64; 4]>; 3];

struct System {
    h: Vec<[f64; 4]>,
    edges: Vec<[u32; 2]>,
    deg: Vec<f64>,
    wd: Vec<f64>,
    a2: f64,
    inv: Vec<DMat4>,
}

impl System {
    fn apply(&self, x: &[[f64; 4]], y: &mut [[f64; 4]]) {
        for (i, yi) in y.iter_mut().enumerate() {
            let h = &self.h[i];
            let s = (h[0] * x[i][0] + h[1] * x[i][1] + h[2] * x[i][2] + h[3] * x[i][3]) * self.wd[i];
            *yi = [h[0] * s, h[1] * s, h[2] * s, h[3] * s];
        }
        for e in &self.edges {
            let (i, j) = (e[0] as usize, e[1] as usize);
            for k in 0..4 {
                let d = (x[i][k] - x[j][k]) * self.a2;
                y[i][k] += d;
                y[j][k] -= d;
            }
        }
    }

    fn precondition(&self, r: &[[f64; 4]], z: &mut [[f64; 4]]) {
        for (i, zi) in z.iter_mut().enumerate() {
            let v = self.inv[i] * DVec4::new(r[i][0], r[i][1], r[i][2], r[i][3]);
            *zi = [v.x, v.y, v.z, v.w];
        }
    }

    fn solve(&self, b: &[[f64; 4]], x: &mut [[f64; 4]], limit: usize) -> usize {
        let n = b.len();
        let mut r = vec![[0.0; 4]; n];
        let mut ap = vec![[0.0; 4]; n];
        self.apply(x, &mut ap);
        for i in 0..n {
            for k in 0..4 {
                r[i][k] = b[i][k] - ap[i][k];
            }
        }
        let norm0 = dot(b, b).sqrt().max(1e-30);
        let mut z = vec![[0.0; 4]; n];
        self.precondition(&r, &mut z);
        let mut p = z.clone();
        let mut rz = dot(&r, &z);
        let mut used = 0;
        for it in 0..limit {
            if dot(&r, &r).sqrt() < 1e-7 * norm0 {
                break;
            }
            used = it + 1;
            self.apply(&p, &mut ap);
            let pap = dot(&p, &ap);
            if pap.abs() < 1e-300 {
                break;
            }
            let alpha = rz / pap;
            for i in 0..n {
                for k in 0..4 {
                    x[i][k] += alpha * p[i][k];
                    r[i][k] -= alpha * ap[i][k];
                }
            }
            self.precondition(&r, &mut z);
            let rz_new = dot(&r, &z);
            let beta = rz_new / rz.max(1e-300);
            rz = rz_new;
            for i in 0..n {
                for k in 0..4 {
                    p[i][k] = z[i][k] + beta * p[i][k];
                }
            }
        }
        used
    }
}

fn dot(a: &[[f64; 4]], b: &[[f64; 4]]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x[0] * y[0] + x[1] * y[1] + x[2] * y[2] + x[3] * y[3]).sum()
}

fn position(cols: &Cols, h: &[f64; 4], i: usize) -> Vec3 {
    let mut out = [0.0f32; 3];
    for (c, slot) in out.iter_mut().enumerate() {
        let x = &cols[c][i];
        *slot = (x[0] * h[0] + x[1] * h[1] + x[2] * h[2] + x[3] * h[3]) as f32;
    }
    Vec3::from(out)
}

fn current(cols: &Cols, h: &[[f64; 4]]) -> Vec<Vec3> {
    (0..h.len()).map(|i| position(cols, &h[i], i)).collect()
}

pub fn linear_of(cols_at: impl Fn(usize, usize) -> [f64; 4], i: usize) -> Mat3 {
    let mut m = [[0.0f32; 3]; 3];
    for (c, row) in m.iter_mut().enumerate() {
        let x = cols_at(c, i);
        for (r, slot) in row.iter_mut().enumerate() {
            *slot = x[r] as f32;
        }
    }
    Mat3::from_cols(Vec3::new(m[0][0], m[1][0], m[2][0]), Vec3::new(m[0][1], m[1][1], m[2][1]), Vec3::new(m[0][2], m[1][2], m[2][2]))
}

pub fn nricp(inp: &Input, steps: &[Step]) -> Fit {
    let n = inp.src.len();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for p in inp.dst {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let centre = (lo + hi) * 0.5;
    let scale = 1.0 / (hi - lo).length().max(1e-9);
    let dst: Vec<Vec3> = inp.dst.iter().map(|p| (*p - centre) * scale).collect();
    let src: Vec<Vec3> = inp.src.iter().map(|p| (*p - centre) * scale).collect();
    let lm: Vec<(usize, Vec3)> = inp.landmarks.iter().map(|(i, p)| (*i, (*p - centre) * scale)).collect();

    let grid = TriGrid::new(&dst, inp.dst_tris);
    let tnormals = tri_normals(&dst, inp.dst_tris);
    let bflags = boundary_flags(inp.dst_tris);
    let h: Vec<[f64; 4]> = src.iter().map(|p| [p.x as f64, p.y as f64, p.z as f64, 1.0]).collect();
    let es = edges(inp.src_tris);
    let mut deg = vec![0.0f64; n];
    for e in &es {
        deg[e[0] as usize] += 1.0;
        deg[e[1] as usize] += 1.0;
    }
    let mut cols: Cols = [vec![[0.0; 4]; n], vec![[0.0; 4]; n], vec![[0.0; 4]; n]];
    for (k, col) in cols.iter_mut().enumerate() {
        for row in col.iter_mut() {
            row[k] = 1.0;
        }
    }
    let mut sys = System { h: h.clone(), edges: es, deg, wd: vec![0.0; n], a2: 0.0, inv: vec![DMat4::IDENTITY; n] };
    let mut lm_at: Vec<Option<Vec3>> = vec![None; n];
    let mut solves = 0;
    let mut matched = vec![false; n];

    for step in steps {
        sys.a2 = step.alpha * step.alpha;
        let b2 = step.beta * step.beta;
        for _ in 0..step.iters.max(1) {
            let cur = current(&cols, &h);
            let normals = vertex_normals(&cur, inp.src_tris);
            let mut w = vec![0.0f64; n];
            let mut target = vec![Vec3::ZERO; n];
            for i in 0..n {
                if !inp.data[i] {
                    continue;
                }
                let ni = normals[i];
                let hit = grid.closest(&dst, inp.dst_tris, cur[i], step.max_d, &|ti, _| tnormals[ti as usize].dot(ni) > step.cos);
                matched[i] = false;
                if let Some(hit) = hit {
                    if !on_boundary(&bflags[hit.tri as usize], &hit.bary) {
                        w[i] = 1.0;
                        target[i] = hit.point;
                        matched[i] = true;
                    }
                }
            }
            lm_at.iter_mut().for_each(|s| *s = None);
            for (i, p) in &lm {
                lm_at[*i] = Some(*p);
            }
            for i in 0..n {
                let lw = if lm_at[i].is_some() { b2 } else { 0.0 };
                sys.wd[i] = w[i] + lw;
                let hv = DVec4::new(h[i][0], h[i][1], h[i][2], h[i][3]);
                let mut m = DMat4::from_cols(hv * (hv.x * sys.wd[i]), hv * (hv.y * sys.wd[i]), hv * (hv.z * sys.wd[i]), hv * (hv.w * sys.wd[i]));
                let s = sys.a2 * sys.deg[i];
                m.x_axis.x += s;
                m.y_axis.y += s;
                m.z_axis.z += s;
                m.w_axis.w += s;
                sys.inv[i] = m.inverse();
            }
            let mut moved = 0.0f64;
            for c in 0..3 {
                let rhs: Vec<[f64; 4]> = (0..n)
                    .map(|i| {
                        let mut t = 0.0;
                        if w[i] > 0.0 {
                            t += w[i] * [target[i].x, target[i].y, target[i].z][c] as f64;
                        }
                        if let Some(p) = lm_at[i] {
                            t += b2 * [p.x, p.y, p.z][c] as f64;
                        }
                        [h[i][0] * t, h[i][1] * t, h[i][2] * t, h[i][3] * t]
                    })
                    .collect();
                let before = cols[c].clone();
                sys.solve(&rhs, &mut cols[c], 400);
                solves += 1;
                for i in 0..n {
                    let d: f64 = (0..4).map(|k| (cols[c][i][k] - before[i][k]).abs()).sum();
                    moved = moved.max(d);
                }
            }
            if moved < 1e-4 {
                break;
            }
        }
    }

    let cur = current(&cols, &h);
    let mut sum = 0.0f64;
    let mut worst = 0.0f32;
    let mut count = 0usize;
    let mut wanted = 0usize;
    for (i, at) in cur.iter().enumerate().take(n) {
        if !inp.data[i] {
            continue;
        }
        wanted += 1;
        if let Some(hit) = grid.closest(&dst, inp.dst_tris, *at, f32::INFINITY, &|_, _| true) {
            if on_boundary(&bflags[hit.tri as usize], &hit.bary) {
                continue;
            }
            let d = hit.d2.sqrt();
            sum += (d as f64) * (d as f64);
            worst = worst.max(d);
            count += 1;
        }
    }
    let adj = adjacency(n, inp.src_tris);
    let mut linear: Vec<Mat3> = (0..n).map(|i| linear_of(|c, v| cols[c][v], i)).collect();
    let raw = linear.clone();
    for i in 0..n {
        if adj[i].is_empty() {
            continue;
        }
        let mut acc = raw[i];
        for j in &adj[i] {
            acc += raw[*j as usize];
        }
        linear[i] = acc * (1.0 / (1.0 + adj[i].len() as f32));
    }
    Fit {
        fitted: cur.into_iter().map(|p| p / scale + centre).collect(),
        linear,
        matched,
        rms: if count > 0 { ((sum / count as f64).sqrt() as f32) / scale } else { f32::NAN },
        max: worst / scale,
        coverage: if wanted > 0 { count as f32 / wanted as f32 } else { 0.0 },
        solves,
    }
}

pub fn similarity(from: &[Vec3], to: &[Vec3]) -> (f32, Mat3, Vec3) {
    let n = from.len().max(1) as f32;
    let cf = from.iter().copied().sum::<Vec3>() / n;
    let ct = to.iter().copied().sum::<Vec3>() / n;
    let mut cov = [[0.0f64; 3]; 3];
    let mut vf = 0.0f64;
    for (a, b) in from.iter().zip(to.iter()) {
        let (p, q) = (*a - cf, *b - ct);
        vf += p.length_squared() as f64;
        let (p, q) = ([p.x as f64, p.y as f64, p.z as f64], [q.x as f64, q.y as f64, q.z as f64]);
        for r in 0..3 {
            for c in 0..3 {
                cov[r][c] += q[r] * p[c];
            }
        }
    }
    let (rot, sv) = polar_rotation(&cov);
    let s = if vf > 1e-12 { (sv / vf) as f32 } else { 1.0 };
    (s, rot, ct - rot * cf * s)
}

fn polar_rotation(m: &[[f64; 3]; 3]) -> (Mat3, f64) {
    let mut q = glam::DQuat::IDENTITY;
    let k = [
        [m[0][0] + m[1][1] + m[2][2], m[2][1] - m[1][2], m[0][2] - m[2][0], m[1][0] - m[0][1]],
        [m[2][1] - m[1][2], m[0][0] - m[1][1] - m[2][2], m[0][1] + m[1][0], m[0][2] + m[2][0]],
        [m[0][2] - m[2][0], m[0][1] + m[1][0], -m[0][0] + m[1][1] - m[2][2], m[1][2] + m[2][1]],
        [m[1][0] - m[0][1], m[0][2] + m[2][0], m[1][2] + m[2][1], -m[0][0] - m[1][1] + m[2][2]],
    ];
    let mut v = [1.0f64, 0.0, 0.0, 0.0];
    let shift = k.iter().map(|r| r.iter().map(|x| x.abs()).sum::<f64>()).fold(0.0, f64::max);
    for _ in 0..200 {
        let mut next = [0.0f64; 4];
        for r in 0..4 {
            for c in 0..4 {
                next[r] += (k[r][c] + if r == c { shift } else { 0.0 }) * v[c];
            }
        }
        let len = next.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
        for r in 0..4 {
            v[r] = next[r] / len;
        }
    }
    q.w = v[0];
    q.x = v[1];
    q.y = v[2];
    q.z = v[3];
    let q = q.normalize();
    let rot = glam::DMat3::from_quat(q);
    let mut trace = 0.0;
    for (r, row) in m.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            trace += rot.col(c)[r] * value;
        }
    }
    (Mat3::from_quat(glam::Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32)), trace)
}
