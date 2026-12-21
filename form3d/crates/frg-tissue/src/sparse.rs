use glam::{DMat3, DVec3};

/// A symmetric sparse matrix of 3 by 3 blocks over mesh nodes, its pattern the node pairs that share a tetrahedron.
#[derive(Debug, Clone)]
pub struct BlockMatrix {
    start: Vec<usize>,
    cols: Vec<u32>,
    blocks: Vec<DMat3>,
}

impl BlockMatrix {
    pub fn pattern(nodes: usize, tets: &[[u32; 4]]) -> BlockMatrix {
        let mut adj: Vec<Vec<u32>> = (0..nodes as u32).map(|i| vec![i]).collect();
        for t in tets {
            for a in t {
                for b in t {
                    adj[*a as usize].push(*b);
                }
            }
        }
        let mut start = Vec::with_capacity(nodes + 1);
        let mut cols = Vec::new();
        start.push(0);
        for row in &mut adj {
            row.sort_unstable();
            row.dedup();
            cols.extend_from_slice(row);
            start.push(cols.len());
        }
        let blocks = vec![DMat3::ZERO; cols.len()];
        BlockMatrix { start, cols, blocks }
    }

    fn slot(&self, r: usize, c: usize) -> Option<usize> {
        let row = &self.cols[self.start[r]..self.start[r + 1]];
        row.binary_search(&(c as u32)).ok().map(|k| self.start[r] + k)
    }

    pub fn add(&mut self, r: usize, c: usize, block: DMat3) {
        if let Some(k) = self.slot(r, c) {
            self.blocks[k] += block;
        }
    }

    pub fn diagonal(&self, r: usize) -> DMat3 {
        self.slot(r, r).map_or(DMat3::ZERO, |k| self.blocks[k])
    }

    pub fn mul(&self, x: &[DVec3], out: &mut [DVec3]) {
        for (r, o) in out.iter_mut().enumerate() {
            let mut s = DVec3::ZERO;
            for k in self.start[r]..self.start[r + 1] {
                s += self.blocks[k] * x[self.cols[k] as usize];
            }
            *o = s;
        }
    }
}

/// The inverse of each diagonal block, for a block Jacobi preconditioner; a singular block falls back to the
/// inverse of its trace.
pub fn invert_blocks(diag: &[DMat3]) -> Vec<DMat3> {
    diag.iter()
        .map(|d| {
            let det = d.determinant();
            if det.abs() > 1e-300 && det.is_finite() {
                d.inverse()
            } else {
                let tr = (d.x_axis.x + d.y_axis.y + d.z_axis.z).abs().max(1e-30);
                DMat3::from_diagonal(DVec3::splat(1.0 / tr))
            }
        })
        .collect()
}

fn dot(a: &[DVec3], b: &[DVec3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x.dot(*y)).sum()
}

/// Preconditioned conjugate gradients for `A x = b` over the nodes marked free (the others stay zero in x), with a
/// block Jacobi preconditioner. Starts from the x given. Returns the iterations run and the final relative residual.
pub fn pcg(apply: &dyn Fn(&[DVec3], &mut [DVec3]), inv_diag: &[DMat3], b: &[DVec3], free: &[bool], x: &mut [DVec3], iterations: usize, tolerance: f64) -> (usize, f64) {
    let n = b.len();
    let mask = |v: &mut [DVec3]| {
        for (e, f) in v.iter_mut().zip(free) {
            if !*f {
                *e = DVec3::ZERO;
            }
        }
    };
    mask(x);
    let mut ax = vec![DVec3::ZERO; n];
    apply(x, &mut ax);
    let mut r: Vec<DVec3> = b.iter().zip(&ax).map(|(b, a)| *b - *a).collect();
    mask(&mut r);
    let bnorm = dot(b, b).sqrt().max(1e-300);
    let mut z: Vec<DVec3> = r.iter().zip(inv_diag).map(|(r, m)| *m * *r).collect();
    mask(&mut z);
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut ap = vec![DVec3::ZERO; n];
    for it in 0..iterations {
        let rel = dot(&r, &r).sqrt() / bnorm;
        if rel <= tolerance {
            return (it, rel);
        }
        apply(&p, &mut ap);
        mask(&mut ap);
        let pap = dot(&p, &ap);
        if pap <= 0.0 || !pap.is_finite() {
            return (it, rel);
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += p[i] * alpha;
            r[i] -= ap[i] * alpha;
        }
        for i in 0..n {
            z[i] = inv_diag[i] * r[i];
        }
        mask(&mut z);
        let rz_new = dot(&r, &z);
        let beta = rz_new / rz.max(1e-300);
        rz = rz_new;
        for i in 0..n {
            p[i] = z[i] + p[i] * beta;
        }
    }
    (iterations, dot(&r, &r).sqrt() / bnorm)
}
