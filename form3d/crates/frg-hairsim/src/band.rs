/// A symmetric positive definite matrix stored as its lower band, factored in place by Cholesky (L L^T).
pub struct Band {
    n: usize,
    b: usize,
    a: Vec<f64>,
}

impl Band {
    pub fn new(n: usize, b: usize) -> Band {
        Band { n, b, a: vec![0.0; n * (b + 1)] }
    }

    pub fn clear(&mut self, n: usize) {
        self.n = n;
        self.a.clear();
        self.a.resize(n * (self.b + 1), 0.0);
    }

    fn at(&self, i: usize, j: usize) -> usize {
        i * (self.b + 1) + (i - j)
    }

    /// Adds `v` at (i, j) and (j, i); entries outside the band are ignored.
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        let (i, j) = if i >= j { (i, j) } else { (j, i) };
        if i - j <= self.b && i < self.n {
            let k = self.at(i, j);
            self.a[k] += v;
        }
    }

    /// Factors in place; false when a pivot is not positive.
    pub fn factor(&mut self) -> bool {
        let (n, b) = (self.n, self.b);
        for j in 0..n {
            let lo = j.saturating_sub(b);
            let mut d = self.a[self.at(j, j)];
            for k in lo..j {
                let l = self.a[self.at(j, k)];
                d -= l * l;
            }
            if d <= 0.0 || !d.is_finite() {
                return false;
            }
            let d = d.sqrt();
            let kjj = self.at(j, j);
            self.a[kjj] = d;
            for i in j + 1..(j + b + 1).min(n) {
                let lo_i = i.saturating_sub(b).max(lo);
                let mut s = self.a[self.at(i, j)];
                for k in lo_i..j {
                    s -= self.a[self.at(i, k)] * self.a[self.at(j, k)];
                }
                let kij = self.at(i, j);
                self.a[kij] = s / d;
            }
        }
        true
    }

    /// Solves with the factor in place of `x`.
    pub fn solve(&self, x: &mut [f64]) {
        let (n, b) = (self.n, self.b);
        for i in 0..n {
            let mut s = x[i];
            for k in i.saturating_sub(b)..i {
                s -= self.a[self.at(i, k)] * x[k];
            }
            x[i] = s / self.a[self.at(i, i)];
        }
        for i in (0..n).rev() {
            let mut s = x[i];
            for k in i + 1..(i + b + 1).min(n) {
                s -= self.a[self.at(k, i)] * x[k];
            }
            x[i] = s / self.a[self.at(i, i)];
        }
    }
}
