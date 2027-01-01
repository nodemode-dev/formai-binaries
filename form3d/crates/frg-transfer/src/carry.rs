use glam::{Mat3, Vec3};

use crate::fit::{blended, Fit};
use crate::form::{Form, Row, BONES};

const COUNT: usize = BONES.len();
const HOLD: f32 = 0.02;
const CHILD: f32 = 0.35;
const LONG: [f32; 2] = [0.25, 3.0];
const EVEN: usize = 3;

/// The source at rest before a change, ready to be told apart from it after.
pub struct Before {
    points: Vec<Vec3>,
    joints: Vec<Option<Vec3>>,
    inverse: Vec<Mat3>,
    hold: Vec<f32>,
    ends: Vec<Option<usize>>,
}

/// The target after the change.
pub struct Carried {
    pub points: Vec<Vec3>,
    pub joints: Vec<Vec3>,
    /// What each shared bone did to everything that hangs on it, on the target: where it starts, and its stretch.
    pub bones: Vec<Option<(Vec3, Mat3)>>,
}

fn outer(a: Vec3, b: Vec3) -> Mat3 {
    Mat3::from_cols(a * b.x, a * b.y, a * b.z)
}

impl Fit {
    fn starts(&self, form: &Form, joints: &[Vec3]) -> Vec<Option<Vec3>> {
        (0..COUNT).map(|b| if self.shared[b] { form.human.get(BONES[b]).map(|j| joints[*j]) } else { None }).collect()
    }

    /// Takes the source as it is before any change. Its points stay where they are on every later call to `carry`.
    pub fn before(&self, source: &Form) -> Before {
        let joints = self.starts(source, &source.joints);
        let ends: Vec<Option<usize>> = (0..COUNT).map(|b| crate::form::next(b).filter(|n| self.shared[*n])).collect();
        let mut sums = vec![Mat3::ZERO; COUNT];
        let mut all = vec![0.0f32; COUNT];
        for (p, r) in source.points.iter().zip(&self.source_rows) {
            for (b, w) in r.iter().filter(|x| x.1 > 0.0) {
                let b = *b as usize;
                let d = *p - joints[b].unwrap_or_default();
                sums[b] += outer(d, d) * *w;
                all[b] += w;
            }
        }
        let mut hold = vec![0.0; COUNT];
        let inverse = (0..COUNT)
            .map(|b| {
                if let Some((a, c)) = joints[b].zip(ends[b].and_then(|e| joints[e])) {
                    sums[b] += outer(c - a, c - a) * (all[b] * CHILD);
                }
                let trace = sums[b].x_axis.x + sums[b].y_axis.y + sums[b].z_axis.z;
                hold[b] = (trace * HOLD).max(1e-9);
                (sums[b] + Mat3::from_diagonal(Vec3::splat(hold[b]))).inverse()
            })
            .collect();
        let mut out = Before { points: source.points.clone(), joints, inverse, hold, ends };
        out.hold.iter_mut().zip(&all).for_each(|(h, a)| *h = if *a > 0.0 { *h } else { -1.0 });
        out
    }

    fn stretch(&self, before: &Before, points: &[Vec3], joints: &[Option<Vec3>]) -> Vec<Mat3> {
        let mut sums = vec![Mat3::ZERO; COUNT];
        let mut all = vec![0.0f32; COUNT];
        for ((n, p), r) in before.points.iter().zip(points).zip(&self.source_rows) {
            for (b, w) in r.iter().filter(|x| x.1 > 0.0) {
                let b = *b as usize;
                sums[b] += outer(*p - joints[b].unwrap_or_default(), *n - before.joints[b].unwrap_or_default()) * *w;
                all[b] += w;
            }
        }
        (0..COUNT)
            .map(|b| {
                if before.hold[b] < 0.0 || joints[b].is_none() {
                    return Mat3::IDENTITY;
                }
                if let Some(e) = before.ends[b] {
                    if let (Some(a), Some(c), Some(x), Some(y)) = (before.joints[b], before.joints[e], joints[b], joints[e]) {
                        sums[b] += outer(y - x, c - a) * (all[b] * CHILD);
                    }
                }
                (sums[b] + Mat3::from_diagonal(Vec3::splat(before.hold[b]))) * before.inverse[b]
            })
            .collect()
    }

    /// The target with the change the source went through from `before` to `points` and `joints` (the source's own
    /// vertices and joints, at rest and as tall as before).
    pub fn carry(&self, before: &Before, source: &Form, target: &Form, points: &[Vec3], joints: &[Vec3]) -> Carried {
        let now = self.starts(source, joints);
        let own = self.stretch(before, points, &now);
        let turned: Vec<Option<Mat3>> = (0..COUNT).map(|b| self.bones[b].map(|m| { let q = Mat3::from_quat(m.turn); q * own[b] * q.transpose() })).collect();
        let (moved, starts) = self.joints(before, &now, target, &turned);
        let rest: Vec<Vec3> = before
            .points
            .iter()
            .zip(points)
            .zip(&self.source_rows)
            .map(|((n, p), r)| *p - blended(r, Vec3::ZERO, |b| now[b].unwrap_or_default() + own[b] * (*n - before.joints[b].unwrap_or_default())))
            .collect();
        let mut extra = self.field(&rest);
        self.beside.even(&mut extra, EVEN, |_| 1.0);
        let bones: Vec<Option<(Vec3, Mat3)>> = (0..COUNT).map(|b| starts[b].zip(turned[b])).collect();
        let points = target.points.iter().zip(&self.target_rows).zip(extra).map(|((p, r), x)| self.moved(&bones, target, r, *p) + x).collect();
        Carried { points, joints: moved, bones }
    }

    /// A place that hangs on the target's bones as `row` says, after the bones changed.
    fn moved(&self, bones: &[Option<(Vec3, Mat3)>], target: &Form, row: &Row, p: Vec3) -> Vec3 {
        blended(row, Vec3::ZERO, |b| match (bones[b], target.at(b)) {
            (Some((to, by)), Some(from)) => to + by * (p - from),
            _ => p,
        })
    }

    fn joints(&self, before: &Before, now: &[Option<Vec3>], target: &Form, turned: &[Option<Mat3>]) -> (Vec<Vec3>, Vec<Option<Vec3>>) {
        let mut starts: Vec<Option<Vec3>> = vec![None; COUNT];
        let mut out = target.joints.clone();
        let mut done = vec![false; out.len()];
        let order = self.order(target);
        let collar = ["leftShoulder", "rightShoulder"].map(|n| BONES.iter().position(|b| *b == n).unwrap_or(COUNT));
        for j in order {
            let b = self.target_above[j];
            let own = target.human.get(BONES[b]) == Some(&j) && self.shared[b];
            if !own {
                out[j] = match (starts[b], turned[b], target.at(b)) {
                    (Some(to), Some(by), Some(from)) => to + by * (target.joints[j] - from),
                    _ => target.joints[j],
                };
                done[j] = true;
                continue;
            }
            let up = target.parents[j].map(|p| self.target_above[p]).filter(|p| self.shared[*p] && *p != b);
            out[j] = match up.and_then(|p| Some((starts[p]?, target.at(p)?, before.joints[p]?, before.joints[b]?, now[p]?, now[b]?, p))) {
                Some((to, from, a0, a1, b0, b1, p)) => {
                    let (v, s, d) = (target.joints[j] - from, a1 - a0, (b1 - b0) - (a1 - a0));
                    let k = (v.length() / s.length().max(1e-6)).clamp(LONG[0], LONG[1]);
                    let turn = if v.length() > 1e-5 && s.length() > 1e-5 { glam::Quat::from_rotation_arc(s.normalize(), v.normalize()) } else { glam::Quat::IDENTITY };
                    let trunk = matches!(BONES[p], "hips" | "spine" | "chest" | "upperChest" | "neck");
                    if p == collar[0] || p == collar[1] {
                        let wide = (v.x / s.x.abs().max(1e-6)).abs().clamp(LONG[0], LONG[1]);
                        to + v + Vec3::new(d.x * wide, d.y * k, d.z * k)
                    } else {
                        to + v + if trunk { d * k } else { turn * d * k }
                    }
                }
                None => {
                    let size = self.bones[b].map_or(1.0, |m| m.around);
                    target.joints[j] + before.joints[b].zip(now[b]).map_or(Vec3::ZERO, |(a, c)| (c - a) * size)
                }
            };
            starts[b] = Some(out[j]);
            done[j] = true;
        }
        (out, starts)
    }

    fn order(&self, target: &Form) -> Vec<usize> {
        let n = target.joints.len();
        let deep = |j: usize| std::iter::successors(Some(j), |k| target.parents[*k]).take(n + 1).count();
        let mut out: Vec<(usize, usize)> = (0..n).map(|j| (deep(j), j)).collect();
        out.sort_unstable();
        out.into_iter().map(|x| x.1).collect()
    }

    /// Moves of the source's vertices as the target's make them: turned to its bones and as large as it is there.
    pub fn field(&self, moves: &[Vec3]) -> Vec<Vec3> {
        let mut out: Vec<Vec3> = self
            .ties
            .iter()
            .zip(&self.turns)
            .zip(&self.sizes)
            .map(|((t, q), s)| {
                let d: Vec3 = (0..3).map(|k| moves.get(t.of[k] as usize).copied().unwrap_or_default() * t.share[k]).sum();
                if d == Vec3::ZERO { d } else { *q * d * *s }
            })
            .collect();
        self.inside.spread(&self.beside, &mut out);
        out
    }
}

const CALM: usize = 120;
const PRESSED: f32 = 0.35;
const PULLED: f32 = 4.5;

impl Fit {
    /// `field` for a move of the face: evened where the skin would fold over itself or tear, and nowhere else.
    pub fn expression(&self, target: &Form, moves: &[Vec3]) -> Vec<Vec3> {
        let mut out = self.field(moves);
        self.beside.even(&mut out, 2, |_| 0.35);
        self.calm(target, &mut out);
        self.inside.behind(&target.points, &target.triangles, &self.shown, &mut out);
        out
    }

    /// Evens a move until no edge of the skin turns round or grows out of all measure.
    pub fn calm(&self, target: &Form, field: &mut [Vec3]) {
        let mut edges: Vec<(u32, u32)> = Vec::new();
        for v in 0..field.len() {
            edges.extend(self.beside.of(v).iter().filter(|u| (**u as usize) > v && (field[v] != Vec3::ZERO || field[**u as usize] != Vec3::ZERO)).map(|u| (v as u32, *u)));
        }
        let wrong = |field: &[Vec3], (a, b): (u32, u32)| {
            let e = target.points[b as usize] - target.points[a as usize];
            let long = e.length_squared().max(1e-12);
            let now = e + field[b as usize] - field[a as usize];
            now.dot(e) < PRESSED * long || now.length_squared() > PULLED * PULLED * long
        };
        for _ in 0..CALM {
            let mut held: Vec<u32> = edges.iter().filter(|e| wrong(field, **e)).flat_map(|e| [e.0, e.1]).collect();
            if held.is_empty() {
                return;
            }
            held.sort_unstable();
            held.dedup();
            let next: Vec<Vec3> = held
                .iter()
                .map(|v| {
                    let near = self.beside.of(*v as usize);
                    field[*v as usize] * 0.3 + near.iter().map(|u| field[*u as usize]).sum::<Vec3>() * (0.7 / near.len() as f32)
                })
                .collect();
            held.iter().zip(next).for_each(|(v, d)| field[*v as usize] = d);
        }
    }
}
