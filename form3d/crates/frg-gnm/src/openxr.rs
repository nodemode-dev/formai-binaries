use std::collections::BTreeMap;

use frg_facesolve::Cholesky;

use crate::pack::GnmModel;

// The conversion in this file is a Rust port of GNM's conversion/openxr/openxr_to_pca, Copyright 2026 Google LLC,
// Apache-2.0, changed (rewritten in Rust, double precision, sparse bases); see NOTICE.md.

/// GNM's regularisation for the OpenXR to full-head conversion.
pub const OPENXR_LAMBDA: f64 = 1e-4;

/// The vertex groups the conversion compares the two expression bases over (GNM's default for a model without a
/// `head` group): the skin, the lower teeth and gums and the tongue, without the upper teeth and gums.
pub const OPENXR_GROUPS: [&str; 4] = ["skin", "lower_teeth_and_gums", "tongue", "-upper_teeth_and_gums"];

/// The conversion from the 68 OpenXR-named expressions of `gnm-openxr-head` to the 383 expression coefficients of
/// `gnm-head`, as GNM's `OpenXRToPCAConverter` builds it: the regularised least-squares map
/// t = (T'T + lambda I)^-1 T'S s between the two bases over the compared vertices (here in double precision).
#[derive(Debug, Clone)]
pub struct OpenXrToHead {
    pub names: Vec<String>,
    pub rows: usize,
    pub matrix: Vec<f64>,
}

fn buckets(model: &GnmModel, mask: &[bool]) -> Vec<Vec<(u32, [f32; 3])>> {
    let mut out: Vec<Vec<(u32, [f32; 3])>> = vec![Vec::new(); model.vertex_count()];
    for (k, c) in model.expression.iter().enumerate() {
        for (v, d) in c.entries() {
            if mask[v as usize] {
                out[v as usize].push((k as u32, d));
            }
        }
    }
    out
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f64 {
    a[0] as f64 * b[0] as f64 + a[1] as f64 * b[1] as f64 + a[2] as f64 * b[2] as f64
}

impl OpenXrToHead {
    /// Builds the map from the full head and the OpenXR head (same topology). About half a second on two cores.
    pub fn new(head: &GnmModel, openxr: &GnmModel, lambda: f64) -> Result<OpenXrToHead, String> {
        if !openxr.is_openxr() || head.is_openxr() {
            return Err("OpenXrToHead takes the full head first and the OpenXR head second".into());
        }
        if head.vertex_count() != openxr.vertex_count() {
            return Err("the two GNM variants do not share a topology".into());
        }
        let mask = head.group_mask(&OPENXR_GROUPS)?;
        let (t, s) = (buckets(head, &mask), buckets(openxr, &mask));
        let (n, m) = (head.expression_dim(), openxr.expression_dim());
        let mut gram = vec![0.0f64; n * n];
        let mut cross = vec![0.0f64; n * m];
        for (tv, sv) in t.iter().zip(&s) {
            for (i, (a, da)) in tv.iter().enumerate() {
                for (b, db) in &tv[i..] {
                    gram[*a as usize * n + *b as usize] += dot(*da, *db);
                }
                for (b, db) in sv {
                    cross[*a as usize * m + *b as usize] += dot(*da, *db);
                }
            }
        }
        for a in 0..n {
            for b in 0..a {
                gram[a * n + b] = gram[b * n + a];
            }
            gram[a * n + a] += lambda;
        }
        let chol = Cholesky::new(&gram, n).ok_or("the full head's expression Gram matrix is not positive definite")?;
        let mut matrix = vec![0.0f64; n * m];
        for b in 0..m {
            let col: Vec<f64> = (0..n).map(|a| cross[a * m + b]).collect();
            for (a, x) in chol.solve(&col).into_iter().enumerate() {
                matrix[a * m + b] = x;
            }
        }
        Ok(OpenXrToHead { names: openxr.expression_names.clone(), rows: n, matrix })
    }

    /// The full head's expression coefficients for OpenXR weights in the OpenXR head's order.
    pub fn convert(&self, openxr: &[f32]) -> Vec<f32> {
        let m = self.names.len();
        (0..self.rows).map(|a| openxr.iter().take(m).enumerate().map(|(b, w)| self.matrix[a * m + b] * *w as f64).sum::<f64>() as f32).collect()
    }

    /// The full head's expression coefficients for OpenXR weights by name; unknown names are an error.
    pub fn convert_named(&self, weights: &BTreeMap<String, f32>) -> Result<Vec<f32>, String> {
        let mut v = vec![0.0f32; self.names.len()];
        for (name, w) in weights {
            let k = self.names.iter().position(|n| n == name).ok_or_else(|| format!("no OpenXR expression {name}"))?;
            v[k] += *w;
        }
        Ok(self.convert(&v))
    }
}
