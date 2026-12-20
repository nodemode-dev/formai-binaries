use std::collections::HashMap;

use glam::Vec3;

pub struct Csr {
    pub n: usize,
    pub start: Vec<usize>,
    pub col: Vec<u32>,
    pub val: Vec<f64>,
}

impl Csr {
    pub fn from_triplets(n: usize, mut t: Vec<(u32, u32, f64)>) -> Csr {
        t.sort_unstable_by_key(|e| (e.0, e.1));
        let mut start = vec![0usize; n + 1];
        let mut col: Vec<u32> = Vec::with_capacity(t.len());
        let mut val: Vec<f64> = Vec::with_capacity(t.len());
        let mut last = (u32::MAX, u32::MAX);
        for (i, j, x) in t {
            if (i, j) == last {
                if let Some(v) = val.last_mut() {
                    *v += x;
                }
            } else {
                col.push(j);
                val.push(x);
                start[i as usize + 1] += 1;
                last = (i, j);
            }
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        Csr { n, start, col, val }
    }

    pub fn row(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        (self.start[i]..self.start[i + 1]).map(move |k| (self.col[k] as usize, self.val[k]))
    }

    pub fn mul(&self, x: &[f64], y: &mut [f64]) {
        for (i, out) in y.iter_mut().enumerate().take(self.n) {
            let mut s = 0.0;
            for k in self.start[i]..self.start[i + 1] {
                s += self.val[k] * x[self.col[k] as usize];
            }
            *out = s;
        }
    }
}

pub struct Operators {
    pub lap: Csr,
    pub mass: Vec<f64>,
}

fn cot(a: Vec3, b: Vec3) -> f64 {
    let c = a.cross(b).length() as f64;
    if c < 1e-20 {
        return 0.0;
    }
    ((a.dot(b) as f64) / c).clamp(-1e3, 1e3)
}

pub fn operators(pos: &[Vec3], tris: &[[u32; 3]]) -> Operators {
    let n = pos.len();
    let mut mass = vec![0f64; n];
    let mut t: Vec<(u32, u32, f64)> = Vec::with_capacity(tris.len() * 12);
    for tri in tris {
        let p = [pos[tri[0] as usize], pos[tri[1] as usize], pos[tri[2] as usize]];
        let area = ((p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5) as f64;
        if area < 1e-20 {
            continue;
        }
        let mut c = [0f64; 3];
        for k in 0..3 {
            c[k] = cot(p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
        }
        let obtuse = (0..3).find(|k| (p[(k + 1) % 3] - p[*k]).dot(p[(k + 2) % 3] - p[*k]) < 0.0);
        for k in 0..3 {
            let (i, j) = (tri[(k + 1) % 3], tri[(k + 2) % 3]);
            let w = 0.5 * c[k];
            t.push((i, j, -w));
            t.push((j, i, -w));
            t.push((i, i, w));
            t.push((j, j, w));
        }
        match obtuse {
            Some(o) => {
                for k in 0..3 {
                    mass[tri[k] as usize] += if k == o { area * 0.5 } else { area * 0.25 };
                }
            }
            None => {
                for k in 0..3 {
                    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
                    let eka = (p[a] - p[k]).length_squared() as f64;
                    let ekb = (p[b] - p[k]).length_squared() as f64;
                    mass[tri[k] as usize] += 0.125 * (eka * c[b] + ekb * c[a]);
                }
            }
        }
    }
    for m in mass.iter_mut() {
        if *m < 1e-18 {
            *m = 1e-18;
        }
    }
    Operators { lap: Csr::from_triplets(n, t), mass }
}

const EDGE_FLOOR: f64 = 1e-6;

pub fn clamped_laplacian(pos: &[Vec3], tris: &[[u32; 3]]) -> Csr {
    let mut edge: HashMap<(u32, u32), f64> = HashMap::with_capacity(tris.len() * 2);
    for tri in tris {
        let p = [pos[tri[0] as usize], pos[tri[1] as usize], pos[tri[2] as usize]];
        if (p[1] - p[0]).cross(p[2] - p[0]).length() < 2e-20 {
            continue;
        }
        for k in 0..3 {
            let (i, j) = (tri[(k + 1) % 3], tri[(k + 2) % 3]);
            *edge.entry((i.min(j), i.max(j))).or_insert(0.0) += 0.5 * cot(p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
        }
    }
    let mut t: Vec<(u32, u32, f64)> = Vec::with_capacity(edge.len() * 4);
    for ((i, j), w) in edge {
        let w = w.max(EDGE_FLOOR);
        t.push((i, j, -w));
        t.push((j, i, -w));
        t.push((i, i, w));
        t.push((j, j, w));
    }
    Csr::from_triplets(pos.len(), t)
}

fn order(a: &Csr) -> Vec<usize> {
    let n = a.n;
    let deg: Vec<usize> = (0..n).map(|i| a.start[i + 1] - a.start[i]).collect();
    let mut seen = vec![false; n];
    let mut out: Vec<usize> = Vec::with_capacity(n);
    let mut starts: Vec<usize> = (0..n).collect();
    starts.sort_by_key(|i| deg[*i]);
    for s in starts {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let from = out.len();
        out.push(s);
        let mut head = from;
        while head < out.len() {
            let u = out[head];
            head += 1;
            let mut next: Vec<usize> = a.row(u).map(|e| e.0).filter(|q| !seen[*q]).collect();
            next.sort_by_key(|q| deg[*q]);
            for q in next {
                if !seen[q] {
                    seen[q] = true;
                    out.push(q);
                }
            }
        }
    }
    out.reverse();
    out
}

const ENVELOPE_LIMIT: usize = 60_000_000;

pub fn solve(a: &Csr, rhs: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = a.n;
    if n == 0 {
        return rhs.iter().map(|_| Vec::new()).collect();
    }
    let perm = order(a);
    let mut inv = vec![0usize; n];
    for (k, p) in perm.iter().enumerate() {
        inv[*p] = k;
    }
    let mut first = vec![0usize; n];
    for k in 0..n {
        first[k] = k;
        for (q, _) in a.row(perm[k]) {
            first[k] = first[k].min(inv[q]);
        }
    }
    let mut off = vec![0usize; n + 1];
    for k in 0..n {
        off[k + 1] = off[k] + (k - first[k] + 1);
    }
    if off[n] > ENVELOPE_LIMIT {
        return rhs.iter().map(|b| pcg(a, b)).collect();
    }
    let mut l = vec![0f64; off[n]];
    let mut scale = 0f64;
    for k in 0..n {
        for (q, v) in a.row(perm[k]) {
            let c = inv[q];
            if c <= k {
                l[off[k] + c - first[k]] = v;
            }
            if c == k {
                scale = scale.max(v.abs());
            }
        }
    }
    let ridge = 1e-12 * scale.max(1e-30);
    for i in 0..n {
        for j in first[i]..i {
            let lo = first[i].max(first[j]);
            let mut s = l[off[i] + j - first[i]];
            for k in lo..j {
                s -= l[off[i] + k - first[i]] * l[off[j] + k - first[j]];
            }
            l[off[i] + j - first[i]] = s / l[off[j] + j - first[j]];
        }
        let mut d = l[off[i] + i - first[i]];
        for k in first[i]..i {
            let x = l[off[i] + k - first[i]];
            d -= x * x;
        }
        l[off[i] + i - first[i]] = d.max(ridge).sqrt();
    }
    rhs.iter()
        .map(|b| {
            let mut y: Vec<f64> = perm.iter().map(|p| b[*p]).collect();
            for i in 0..n {
                let mut s = y[i];
                for k in first[i]..i {
                    s -= l[off[i] + k - first[i]] * y[k];
                }
                y[i] = s / l[off[i] + i - first[i]];
            }
            for i in (0..n).rev() {
                y[i] /= l[off[i] + i - first[i]];
                let x = y[i];
                for k in first[i]..i {
                    y[k] -= l[off[i] + k - first[i]] * x;
                }
            }
            let mut out = vec![0f64; n];
            for (k, p) in perm.iter().enumerate() {
                out[*p] = y[k];
            }
            out
        })
        .collect()
}

fn pcg(a: &Csr, b: &[f64]) -> Vec<f64> {
    let n = a.n;
    let diag: Vec<f64> = (0..n).map(|i| a.row(i).find(|e| e.0 == i).map_or(1.0, |e| e.1).max(1e-30)).collect();
    let mut x = vec![0f64; n];
    let mut r = b.to_vec();
    let mut z: Vec<f64> = r.iter().zip(&diag).map(|(r, d)| r / d).collect();
    let mut p = z.clone();
    let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let bn: f64 = b.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-30);
    let mut ap = vec![0f64; n];
    for _ in 0..6000 {
        a.mul(&p, &mut ap);
        let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap.abs() < 1e-300 {
            break;
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        if r.iter().map(|v| v * v).sum::<f64>().sqrt() < 1e-10 * bn {
            break;
        }
        for i in 0..n {
            z[i] = r[i] / diag[i];
        }
        let rz2: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let beta = rz2 / rz;
        rz = rz2;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    x
}
