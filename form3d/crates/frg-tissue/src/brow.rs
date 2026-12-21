use std::collections::BTreeMap;

use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::face::FaceTissue;

const SWEEPS: usize = 60;

/// The reduced brow model: the cage's brow cables linearised at rest. For each cable the displacement of the
/// cage under a unit tension is solved once; then the cable tensions for any activations come from a small
/// tension-only complementarity problem over those cables (projected Gauss-Seidel), and the brow is their sum.
/// Interactive brow sliders run on this; `FaceTissue::solve` is the full nonlinear check.
#[derive(Debug, Clone)]
pub struct BrowModel {
    pub names: Vec<String>,
    responses: Vec<Vec<DVec3>>,
    compliance: Vec<f64>,
    gain: Vec<f64>,
    shortening: Vec<f64>,
}

/// The brow solve's result: each cable's tension in newtons.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BrowSolved {
    pub tensions: BTreeMap<String, f64>,
    pub sweeps: usize,
}

impl BrowModel {
    /// Builds the reduced model over the cables of `group` (`"brow"` for the atlas's brow cables).
    pub fn new(tissue: &FaceTissue, group: &str) -> Result<BrowModel, String> {
        let chosen: Vec<usize> = (0..tissue.cables.len()).filter(|k| tissue.cables[*k].group == group).collect();
        if chosen.is_empty() {
            return Err(format!("the cage has no cables in the group {group}"));
        }
        let n = tissue.layers.rest.len();
        let gradients: Vec<Vec<(u32, DVec3)>> = chosen.iter().map(|k| tissue.cables[*k].gradient(&tissue.layers.rest)).collect();
        let mut responses = Vec::with_capacity(chosen.len());
        for g in &gradients {
            let mut b = vec![DVec3::ZERO; n];
            for (node, d) in g {
                b[*node as usize] -= *d;
            }
            let mut u = vec![DVec3::ZERO; n];
            tissue.solve_stiffness(&b, &mut u, 2000, 1e-7);
            responses.push(u);
        }
        let m = chosen.len();
        let mut compliance = vec![0.0f64; m * m];
        for j in 0..m {
            for i in 0..m {
                compliance[j * m + i] = -gradients[j].iter().map(|(node, d)| d.dot(responses[i][*node as usize])).sum::<f64>();
            }
        }
        let gain = chosen.iter().map(|k| tissue.cables[*k].stiffness / tissue.cables[*k].rest_length).collect();
        let shortening = chosen.iter().map(|k| tissue.cables[*k].contraction * tissue.cables[*k].rest_length).collect();
        Ok(BrowModel { names: chosen.iter().map(|k| tissue.cables[*k].name.clone()).collect(), responses, compliance, gain, shortening })
    }

    /// The tensions for activations by cable name (0..1; a missing name is 0).
    pub fn tensions(&self, activations: &BTreeMap<String, f32>) -> (Vec<f64>, usize) {
        let m = self.names.len();
        let s: Vec<f64> = self.names.iter().zip(&self.shortening).map(|(n, sh)| sh * activations.get(n).copied().unwrap_or(0.0).clamp(0.0, 1.0) as f64).collect();
        let mut t = vec![0.0f64; m];
        let mut sweeps = 0;
        for _ in 0..SWEEPS {
            sweeps += 1;
            let mut change = 0.0f64;
            for j in 0..m {
                let others: f64 = (0..m).filter(|i| *i != j).map(|i| self.compliance[j * m + i] * t[i]).sum();
                let k = self.gain[j];
                let next = (k * (s[j] - others) / (1.0 + k * self.compliance[j * m + j])).max(0.0);
                change = change.max((next - t[j]).abs());
                t[j] = next;
            }
            if change < 1e-9 {
                break;
            }
        }
        (t, sweeps)
    }

    /// The brow for activations by cable name: rest-space offsets of every mesh vertex in model units, and the
    /// tensions.
    pub fn solve(&self, tissue: &FaceTissue, activations: &BTreeMap<String, f32>) -> (Vec<Vec3>, BrowSolved) {
        let (t, sweeps) = self.tensions(activations);
        let n = tissue.layers.rest.len();
        let mut u = vec![DVec3::ZERO; n];
        for (r, ti) in self.responses.iter().zip(&t) {
            if *ti == 0.0 {
                continue;
            }
            for (a, b) in u.iter_mut().zip(r) {
                *a += *b * *ti;
            }
        }
        let tensions = self.names.iter().cloned().zip(t.iter().copied()).collect();
        (tissue.offsets(&u), BrowSolved { tensions, sweeps })
    }
}
