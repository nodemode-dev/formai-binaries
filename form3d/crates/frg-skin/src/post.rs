use crate::comp::Csr;
use crate::voxel::Sparse;

pub const LAMBDA: f32 = 0.5;

pub fn smooth(w: &[Sparse], adj: &Csr, iterations: usize) -> Vec<Sparse> {
    if iterations == 0 || w.is_empty() {
        return w.to_vec();
    }
    let n = w.len();
    let mut active: Vec<u16> = w.iter().flat_map(|s| s.iter().map(|e| e.0)).collect();
    active.sort_unstable();
    active.dedup();
    let a = active.len();
    if a <= 1 {
        return w.to_vec();
    }
    let slot = |j: u16| active.binary_search(&j).unwrap();
    let mut cur = vec![0f32; n * a];
    for (i, s) in w.iter().enumerate() {
        for (j, x) in s {
            cur[i * a + slot(*j)] += x;
        }
    }
    let mut next = cur.clone();
    for _ in 0..iterations {
        for i in 0..n {
            let nb = adj.of(i);
            if nb.is_empty() {
                continue;
            }
            let inv = 1.0 / nb.len() as f32;
            for c in 0..a {
                let mut s = 0.0;
                for q in nb {
                    s += cur[*q as usize * a + c];
                }
                next[i * a + c] = (1.0 - LAMBDA) * cur[i * a + c] + LAMBDA * s * inv;
            }
        }
        std::mem::swap(&mut cur, &mut next);
    }
    (0..n)
        .map(|i| (0..a).filter(|c| cur[i * a + *c] > 1e-6).map(|c| (active[c], cur[i * a + c])).collect())
        .collect()
}

pub fn finish_one(s: &mut Sparse, prune: f32, cap: usize, fallback: u16) {
    s.retain(|e| e.1.is_finite() && e.1 > 0.0);
    let total: f32 = s.iter().map(|e| e.1).sum();
    if s.is_empty() || total <= 0.0 {
        *s = vec![(fallback, 1.0)];
        return;
    }
    s.iter_mut().for_each(|e| e.1 /= total);
    s.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));
    let keep: Sparse = s.iter().copied().filter(|e| e.1 >= prune).collect();
    *s = if keep.is_empty() { vec![s[0]] } else { keep };
    s.truncate(cap.max(1));
    let total: f64 = s.iter().map(|e| e.1 as f64).sum();
    for e in s.iter_mut() {
        e.1 = (e.1 as f64 / total) as f32;
    }
    let sum: f64 = s.iter().map(|e| e.1 as f64).sum();
    s[0].1 += (1.0 - sum) as f32;
    let sum: f64 = s.iter().map(|e| e.1 as f64).sum();
    if (sum - 1.0).abs() > 1e-7 {
        s[0].1 += (1.0 - sum) as f32;
    }
}
