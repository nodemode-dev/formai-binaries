//! What the bind leaves to do on these bodies: the arm's share over the shoulder, and a longer blend where the body
//! is broad.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use frg_basemesh::Part;

/// How far from the shoulder seam, along the surface, the arm's share fades to none on the torso and to all on the
/// arm (metres): over the top of the shoulder, and in the armpit, where the fold belongs to the torso.
const TOP_REACH: [f32; 2] = [0.075, 0.055];
const UNDER_REACH: [f32; 2] = [0.04, 0.11];
const PASSES: usize = 14;
const SEAM_PASSES: usize = 12;
const SEAM_REACH: f32 = 0.09;

pub struct Cage<'a> {
    pub part: &'a Part,
    near: Vec<Vec<(usize, f32)>>,
    sets: Vec<BTreeSet<u16>>,
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

fn middle(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| (a[k] + b[k]) * 0.5)
}

impl<'a> Cage<'a> {
    pub fn new(part: &'a Part) -> Cage<'a> {
        let n = part.positions.len();
        let (mut near, mut sets) = (vec![Vec::new(); n], vec![BTreeSet::new(); n]);
        let mut at = 0;
        for (f, size) in part.sizes.iter().enumerate() {
            let face = &part.corners[at..at + *size as usize];
            for (k, a) in face.iter().enumerate() {
                let (a, b) = (*a as usize, face[(k + 1) % face.len()] as usize);
                sets[a].insert(part.face_sets[f]);
                let d = distance(part.positions[a], part.positions[b]);
                for (x, y) in [(a, b), (b, a)] {
                    if !near[x].iter().any(|e: &(usize, f32)| e.0 == y) {
                        near[x].push((y, d));
                    }
                }
            }
            at += face.len();
        }
        Cage { part, near, sets }
    }

    /// The authors' face set the surface nearest a point is in.
    fn set_at(&self, p: [f32; 3]) -> u16 {
        let mut order: Vec<usize> = (0..self.sets.len()).filter(|v| self.sets[*v].len() == 1).collect();
        order.sort_by(|a, b| distance(self.part.positions[*a], p).total_cmp(&distance(self.part.positions[*b], p)));
        *self.sets[order[0]].first().expect("a vertex in a set")
    }

    /// Surface distance from a set of vertices, along the edges, as far as `reach`.
    fn spread(&self, from: &[usize], reach: f32) -> Vec<f32> {
        let mut out = vec![f32::INFINITY; self.near.len()];
        let mut heap = BinaryHeap::new();
        for v in from {
            out[*v] = 0.0;
            heap.push(Reverse((0u32, *v)));
        }
        while let Some(Reverse((d, v))) = heap.pop() {
            let d = d as f32 * 1e-7;
            if d > out[v] + 1e-6 {
                continue;
            }
            for (to, step) in &self.near[v] {
                let next = d + step;
                if next < out[*to] - 1e-6 && next <= reach {
                    out[*to] = next;
                    heap.push(Reverse(((next * 1e7) as u32, *to)));
                }
            }
        }
        out
    }

    /// How much a vertex lies on the side of an arm that faces the torso, 0 to 1. The arm runs from `joints[0]` to
    /// `joints[1]`.
    fn under(&self, v: usize, joints: &[[f32; 3]; 3]) -> f32 {
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let along = [0, 1, 2].map(|k| joints[1][k] - joints[0][k]);
        let across = |a: [f32; 3]| {
            let t = dot(a, along) / dot(along, along);
            let p = [0, 1, 2].map(|k| a[k] - along[k] * t);
            let l = dot(p, p).sqrt().max(1e-6);
            p.map(|x| x / l)
        };
        let out = across([0, 1, 2].map(|k| self.part.positions[v][k] - joints[0][k]));
        let t = (dot(out, across([-joints[0][0].signum(), 0.0, 0.0])) + 0.2).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Sets the share of an arm (the joints `arm` marks) around the seam where its face set meets the torso's, on its
    /// side of the body only (the stylized bodies number both arms' sets alike), fading over the reaches on each side. `fill` takes what a vertex without other weights gives up. Returns each
    /// vertex's distance from the seam, infinite past the reaches.
    pub fn seat_arm(&self, weights: &mut [Vec<f32>], arm: &[bool], joints: [[f32; 3]; 3], upper: usize, fill: [usize; 2]) -> Vec<f32> {
        let own = self.set_at(middle(joints[0], joints[1]));
        let lower = self.set_at(middle(joints[1], joints[2]));
        let mine = |v: usize| self.part.positions[v][0] * joints[0][0] > 0.0;
        let seam: Vec<usize> = (0..self.sets.len()).filter(|v| mine(*v) && self.sets[*v].contains(&own) && self.sets[*v].len() > 1 && !self.sets[*v].contains(&lower)).collect();
        let away = self.spread(&seam, TOP_REACH.into_iter().chain(UNDER_REACH).fold(0.0, f32::max));
        for (v, w) in weights.iter_mut().enumerate() {
            let inside = mine(v) && self.sets[v].contains(&own);
            let held: f32 = w.iter().zip(arm).filter(|x| *x.1).map(|x| x.0).sum();
            let share = match (away[v].is_finite(), inside) {
                (true, _) => {
                    let u = self.under(v, &joints);
                    let [torso, own] = [0, 1].map(|k| TOP_REACH[k] + (UNDER_REACH[k] - TOP_REACH[k]) * u);
                    let t = ((if inside { away[v] } else { -away[v] } + torso) / (torso + own)).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                }
                (false, true) => 1.0,
                (false, false) if held < 0.999 => 0.0,
                (false, false) => continue,
            };
            let rest = 1.0 - held;
            for (x, on) in w.iter_mut().zip(arm) {
                *x *= match on {
                    true if held > 1e-3 => share / held,
                    false if rest > 1e-3 => (1.0 - share) / rest,
                    _ => 0.0,
                };
            }
            if held <= 1e-3 {
                w[upper] += share;
            }
            if rest <= 1e-3 {
                for j in fill {
                    w[j] += (1.0 - share) * 0.5;
                }
            }
        }
        away
    }

    /// Relaxes the weights over the surface where the broad joints hold (`broad` from 0 to 1 per joint), so the
    /// trunk, shoulders and hips bend over a hand's width while fingers and toes keep the bind's blend.
    /// `seams` holds each vertex's distance from the nearest shoulder seam; close to one it relaxes for longer.
    pub fn relax(&self, weights: &mut [Vec<f32>], broad: &[f32], seams: &[f32]) {
        for pass in 0..PASSES + SEAM_PASSES {
            let before = weights.to_owned();
            for (v, w) in weights.iter_mut().enumerate() {
                let strength = match pass < PASSES {
                    true => 0.5 * before[v].iter().zip(broad).map(|(w, b)| w * b).sum::<f32>(),
                    false => 0.5 * (1.0 - seams[v] / SEAM_REACH).max(0.0),
                };
                if strength <= 0.0 {
                    continue;
                }
                let total: f32 = self.near[v].iter().map(|e| 1.0 / e.1.max(1e-5)).sum();
                for (j, x) in w.iter_mut().enumerate() {
                    let mean = self.near[v].iter().map(|e| before[e.0][j] / e.1.max(1e-5)).sum::<f32>() / total;
                    *x += (mean - *x) * strength;
                }
            }
        }
    }

    /// Makes the two halves of the body bend alike: each vertex takes the mean of its own weights and, with the left
    /// and right joints exchanged (`across`), those of the vertex nearest its mirror image. The bind itself leaves the
    /// two sides different. Both topologies are mirror images of themselves, so the pairs match.
    pub fn even(&self, weights: &mut [Vec<f32>], across: &[usize]) {
        let at = &self.part.positions;
        let before = weights.to_owned();
        for (v, w) in weights.iter_mut().enumerate() {
            let image = [-at[v][0], at[v][1], at[v][2]];
            let twin = (0..at.len()).min_by(|a, b| distance(at[*a], image).total_cmp(&distance(at[*b], image))).unwrap_or(v);
            for (j, x) in w.iter_mut().enumerate() {
                *x = (before[v][j] + before[twin][across[j]]) * 0.5;
            }
        }
    }
}
