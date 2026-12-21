/// Solves the small symmetric positive system `a x = b` (row-major n by n) by Cholesky, with a relative floor on the
/// pivots so a near-singular system degrades instead of failing.
pub fn solve_spd(a: &[f64], b: &[f64], n: usize) -> Vec<f64> {
    let mut l = vec![0.0f64; n * n];
    let scale = (0..n).map(|i| a[i * n + i].abs()).fold(0.0f64, f64::max).max(1e-300);
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= l[i * n + k] * l[j * n + k];
            }
            if i == j {
                l[i * n + i] = s.max(scale * 1e-12).sqrt();
            } else {
                l[i * n + j] = s / l[j * n + j];
            }
        }
    }
    let mut y = vec![0.0f64; n];
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i * n + k] * y[k];
        }
        y[i] = s / l[i * n + i];
    }
    let mut x = vec![0.0f64; n];
    for i in (0..n).rev() {
        let mut s = y[i];
        for k in i + 1..n {
            s -= l[k * n + i] * x[k];
        }
        x[i] = s / l[i * n + i];
    }
    x
}

/// Non-negative least squares, min |A x - b| with x >= 0, by Lawson and Hanson's active set method. `a` holds the m
/// rows of n columns.
pub fn nnls(a: &[Vec<f64>], b: &[f64], n: usize) -> Vec<f64> {
    let mut ata = vec![0.0f64; n * n];
    let mut atb = vec![0.0f64; n];
    for (row, bi) in a.iter().zip(b) {
        for i in 0..n {
            atb[i] += row[i] * bi;
            for j in 0..n {
                ata[i * n + j] += row[i] * row[j];
            }
        }
    }
    let mut x = vec![0.0f64; n];
    let mut passive = vec![false; n];
    let gradient = |x: &[f64]| -> Vec<f64> { (0..n).map(|i| atb[i] - (0..n).map(|j| ata[i * n + j] * x[j]).sum::<f64>()).collect() };
    let tolerance = 1e-12 * atb.iter().map(|v| v.abs()).fold(1e-300, f64::max);
    for _ in 0..3 * n + 8 {
        let w = gradient(&x);
        let pick = (0..n).filter(|i| !passive[*i]).max_by(|a, b| w[*a].total_cmp(&w[*b]));
        match pick {
            Some(j) if w[j] > tolerance => passive[j] = true,
            _ => break,
        }
        for _ in 0..n + 2 {
            let idx: Vec<usize> = (0..n).filter(|i| passive[*i]).collect();
            let k = idx.len();
            let sub: Vec<f64> = idx.iter().flat_map(|i| idx.iter().map(move |j| (*i, *j))).map(|(i, j)| ata[i * n + j]).collect();
            let rhs: Vec<f64> = idx.iter().map(|i| atb[*i]).collect();
            let z = solve_spd(&sub, &rhs, k);
            if z.iter().all(|v| *v > 0.0) {
                for (p, i) in idx.iter().enumerate() {
                    x[*i] = z[p];
                }
                break;
            }
            let mut alpha = 1.0f64;
            for (p, i) in idx.iter().enumerate() {
                if z[p] <= 0.0 {
                    let d = x[*i] - z[p];
                    if d > 0.0 {
                        alpha = alpha.min(x[*i] / d);
                    }
                }
            }
            for (p, i) in idx.iter().enumerate() {
                x[*i] += alpha * (z[p] - x[*i]);
                if x[*i] <= 1e-15 {
                    x[*i] = 0.0;
                    passive[*i] = false;
                }
            }
            if idx.iter().all(|i| !passive[*i]) {
                break;
            }
        }
    }
    x
}
