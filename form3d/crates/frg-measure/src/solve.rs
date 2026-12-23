use std::collections::BTreeMap;

use frg_body::{BodyModel, Kind as BodyKind, Shape};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::linalg::cholesky_solve;
use crate::tape::{self, Group, Tape};

const FRAME_SHARE: f32 = 0.55;
const MHR_SIGMA: f32 = 1.0;
const MHR_LIMIT: f32 = 3.0;
const MACRO_SIGMA: f32 = 0.35;
const CONTROL_SIGMA: f32 = 0.5;
const DAMPING: [f64; 6] = [0.0, 0.5, 3.0, 20.0, 150.0, 1000.0];
const BOUND_PASSES: usize = 4;
const HEAD_SCALE: &str = "head-scale-";

/// One shape value the solver may move: an MHR identity component, an MPFB control or an MPFB macro.
#[derive(Debug, Clone, PartialEq)]
pub enum VarKind {
    Component(usize),
    Control(usize),
    Macro,
}

/// A solve variable: its name in `Shape`, the stage that unlocks it, its range and its prior spread.
#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub kind: VarKind,
    pub stage: usize,
    pub range: [f32; 2],
    pub sigma: f32,
}

/// A tape's value in centimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub name: String,
    pub label: String,
    pub group: Group,
    pub cm: f32,
}

/// How a solve runs. `height_m` pins the height exactly (a `height` pin does the same and wins); `noise_cm` is
/// each soft pin's standard deviation; each stage runs `iterations` Gauss-Newton steps, then `polish` steps run
/// with every variable and every pin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SolveOptions {
    #[serde(default)]
    pub height_m: Option<f32>,
    #[serde(default = "noise")]
    pub noise_cm: f32,
    #[serde(default = "two")]
    pub iterations: usize,
    #[serde(default = "two")]
    pub polish: usize,
}

fn noise() -> f32 {
    0.1
}

fn two() -> usize {
    2
}

impl Default for SolveOptions {
    fn default() -> Self {
        SolveOptions { height_m: None, noise_cm: noise(), iterations: 2, polish: 2 }
    }
}

/// What one stage did: the stage, the pins it held, the variables it moved and the largest residual after it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub group: Group,
    pub pins: usize,
    pub variables: usize,
    pub worst_cm: f32,
}

/// A finished solve: the fitted shape, the pinned height, every tape on it, and per pin the target, the value
/// reached and the residual (target minus reached), all in centimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct Solved {
    pub shape: Shape,
    pub height_m: Option<f32>,
    pub readings: Vec<Reading>,
    pub pins: Vec<(String, f32, f32, f32)>,
    pub stages: Vec<Stage>,
}

/// The default tapes of one body model, resolved on a shape, with the solver over that model's shape variables.
pub struct Measurer<'a> {
    pub model: &'a BodyModel,
    pub tapes: Vec<Tape>,
    pub variables: Vec<Variable>,
}

pub(crate) struct Frame {
    pub positions: Vec<Vec3>,
    pub floor: u32,
    pub crown: u32,
    pub scale: f32,
    pub extent: f32,
}

fn region_of(model: &BodyModel) -> Vec<usize> {
    let roles: [(&str, usize); 18] = [
        ("pelvis", 1), ("spine", 1), ("neck", 1), ("clavicle_l", 1), ("clavicle_r", 1),
        ("upperarm_l", 2), ("upperarm_r", 2), ("lowerarm_l", 2), ("lowerarm_r", 2), ("thigh_l", 2), ("thigh_r", 2), ("shin_l", 2), ("shin_r", 2),
        ("hand_l", 3), ("hand_r", 3), ("foot_l", 3), ("foot_r", 3), ("head", 3),
    ];
    let mut by_joint = vec![1usize; model.joints.len()];
    for (j, slot) in by_joint.iter_mut().enumerate() {
        let mut best: Option<(usize, usize)> = None;
        for (role, region) in roles {
            for r in model.role(role).unwrap_or(&[]) {
                if model.descends_from(j, *r) {
                    let depth = {
                        let mut d = 0;
                        let mut at = Some(*r);
                        while let Some(x) = at {
                            d += 1;
                            at = model.parents[x];
                        }
                        d
                    };
                    if best.is_none_or(|b| depth > b.0) {
                        best = Some((depth, region));
                    }
                }
            }
        }
        if let Some((_, region)) = best {
            *slot = region;
        }
    }
    (0..model.vertex_count()).map(|v| model.influences_of(v).first().map_or(1, |(j, _)| by_joint[*j])).collect()
}

fn variables(model: &BodyModel) -> Vec<Variable> {
    let mut out = Vec::new();
    match model.kind {
        BodyKind::Mhr => {
            let regions = region_of(model);
            let n = model.vertex_count();
            let all = model.rest(&Shape::default()).positions.len();
            for (c, comp) in model.components.iter().enumerate() {
                if comp.group != "identity" {
                    continue;
                }
                let mut field = vec![Vec3::ZERO; all];
                model.add_component(c, &mut field, 1.0);
                let mut energy = [0.0f32; 4];
                for v in 0..n {
                    energy[regions[v]] += field[v].length_squared();
                }
                let total: f32 = energy.iter().sum::<f32>().max(1e-12);
                let (top, share) = (1..4).map(|r| (r, energy[r] / total)).fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
                let stage = if share >= FRAME_SHARE { top } else { 0 };
                out.push(Variable { name: comp.name.clone(), kind: VarKind::Component(c), stage, range: [-MHR_LIMIT, MHR_LIMIT], sigma: MHR_SIGMA });
            }
        }
        BodyKind::Mpfb => {
            for axis in &model.axes {
                out.push(Variable { name: axis.name.clone(), kind: VarKind::Macro, stage: 0, range: model.macro_range(&axis.name), sigma: MACRO_SIGMA });
            }
            for (k, control) in model.controls.iter().enumerate() {
                let stage = match control.group.as_str() {
                    "Arms" | "Legs" => 2,
                    _ => 1,
                };
                out.push(Variable { name: control.name.clone(), kind: VarKind::Control(k), stage, range: control.range, sigma: CONTROL_SIGMA });
            }
            for (c, comp) in model.components.iter().enumerate() {
                if comp.group == "face" && comp.name.starts_with(HEAD_SCALE) {
                    out.push(Variable { name: comp.name.clone(), kind: VarKind::Component(c), stage: 3, range: [0.0, 1.0], sigma: CONTROL_SIGMA });
                }
            }
        }
    }
    out
}

impl<'a> Measurer<'a> {
    /// Resolves the default tapes on `shape` (usually the shape a fit starts from) and lists the variables.
    pub fn new(model: &'a BodyModel, shape: &Shape) -> Result<Measurer<'a>, String> {
        Ok(Measurer { model, tapes: tape::resolve(model, shape)?, variables: variables(model) })
    }

    /// The same with tapes the app resolved itself.
    pub fn with_tapes(model: &'a BodyModel, tapes: Vec<Tape>) -> Measurer<'a> {
        Measurer { model, tapes, variables: variables(model) }
    }

    pub(crate) fn frame(&self, shape: &Shape, height_m: Option<f32>) -> Result<Frame, String> {
        let positions = self.model.rest_standing(shape)?;
        let floor = (0..positions.len()).min_by(|a, b| positions[*a].y.total_cmp(&positions[*b].y)).unwrap_or(0) as u32;
        let crown = self.model.crown().iter().copied().max_by(|a, b| positions[*a as usize].y.total_cmp(&positions[*b as usize].y)).unwrap_or(0);
        let extent = (positions[crown as usize].y - positions[floor as usize].y).max(1e-6);
        let scale = match height_m {
            Some(h) if h > 0.0 && h.is_finite() => h / extent,
            Some(h) => return Err(format!("height {h} m is not a height")),
            None => self.model.metres_per_unit,
        };
        Ok(Frame { positions, floor, crown, scale, extent })
    }

    pub(crate) fn read(&self, f: &Frame, t: &Tape, pinned: bool) -> (f32, Vec<(u32, Vec3)>) {
        let (l, grad) = tape::length(t, &f.positions, f.floor, f.crown);
        let mut g: Vec<(u32, Vec3)> = grad.into_iter().map(|(v, x)| (v, x * f.scale * 100.0)).collect();
        if pinned {
            let ds = -f.scale / f.extent;
            g.push((f.crown, Vec3::Y * (l * ds * 100.0)));
            g.push((f.floor, -Vec3::Y * (l * ds * 100.0)));
        }
        (l * f.scale * 100.0, g)
    }

    /// Every tape on `shape`, in centimetres, with the height pinned to `height_m` when given.
    pub fn measure(&self, shape: &Shape, height_m: Option<f32>) -> Result<Vec<Reading>, String> {
        let f = self.frame(shape, height_m)?;
        Ok(self.tapes.iter().map(|t| Reading { name: t.name.clone(), label: t.label.clone(), group: t.group, cm: self.read(&f, t, false).0 }).collect())
    }

    /// Each tape's points in metres on the standing body at `shape`, floor at y = 0, for drawing.
    pub fn polylines(&self, shape: &Shape, height_m: Option<f32>) -> Result<Vec<(String, Vec<Vec3>)>, String> {
        let f = self.frame(shape, height_m)?;
        let floor = f.positions[f.floor as usize].y;
        Ok(self
            .tapes
            .iter()
            .map(|t| {
                let pts = tape::polyline(t, &f.positions, f.floor, f.crown).into_iter().map(|p| Vec3::new(p.x, p.y - floor, p.z) * f.scale).collect();
                (t.name.clone(), pts)
            })
            .collect())
    }

    pub(crate) fn value(&self, shape: &Shape, v: &Variable) -> f32 {
        match &v.kind {
            VarKind::Component(_) => shape.components.get(&v.name).copied().unwrap_or(0.0),
            VarKind::Control(_) => shape.controls.get(&v.name).copied().unwrap_or(0.0),
            VarKind::Macro => self.model.macro_value(shape, &v.name),
        }
    }

    pub(crate) fn with(&self, base: &Shape, x: &[f32]) -> Shape {
        let mut s = base.clone();
        for (v, value) in self.variables.iter().zip(x) {
            let map = match v.kind {
                VarKind::Component(_) => &mut s.components,
                VarKind::Control(_) => &mut s.controls,
                VarKind::Macro => &mut s.macros,
            };
            map.insert(v.name.clone(), *value);
        }
        s
    }

    pub(crate) fn column(&self, shape: &Shape, v: &Variable, all: usize, x: f32) -> Vec<Vec3> {
        let mut field = vec![Vec3::ZERO; all];
        let find = |name: &str| self.model.components.iter().position(|c| c.name == name);
        match &v.kind {
            VarKind::Component(c) => self.model.add_component(*c, &mut field, 1.0),
            VarKind::Control(k) => {
                let control = &self.model.controls[*k];
                let (p, n) = (find(&control.positive), find(&control.negative));
                let (wp, wn) = if x > 0.0 {
                    (1.0, 0.0)
                } else if x < 0.0 {
                    (0.0, -1.0)
                } else {
                    (0.5, -0.5)
                };
                if let Some(p) = p {
                    self.model.add_component(p, &mut field, wp);
                }
                if let Some(n) = n {
                    self.model.add_component(n, &mut field, wn);
                }
            }
            VarKind::Macro => {
                for (c, g) in self.model.coefficient_gradient(shape, &v.name).into_iter().enumerate() {
                    if g != 0.0 {
                        self.model.add_component(c, &mut field, g);
                    }
                }
            }
        }
        field
    }

    /// Fits the shape to pinned tape targets (centimetres by tape name), starting from and regularised towards
    /// `prior`. A `height` pin (or `SolveOptions::height_m`) is the exact height pin; every other pin is a soft
    /// target with standard deviation `noise_cm`. Stages unlock tape groups and the variables of their regions in
    /// order (frame, torso, limbs, extremities), `iterations` steps each, then `polish` steps with everything. Each
    /// step is a Gauss-Newton update by the matrix inversion lemma, c = prior + D^-1 J^T (J D^-1 J^T + N)^-1
    /// (r + J (c - prior)), with exact Jacobians of the tape lengths and the variables' ranges; a step that does not
    /// lower the objective is retried with growing damping towards the current shape (a Levenberg term folded into
    /// the prior, so the same update applies). With no soft pins the shape relaxes to the prior.
    pub fn solve(&self, prior: &Shape, pins: &BTreeMap<String, f32>, opts: &SolveOptions) -> Result<Solved, String> {
        self.model.check(prior)?;
        for name in pins.keys() {
            if !self.tapes.iter().any(|t| &t.name == name) {
                return Err(format!("{} has no tape {name}", self.model.name));
            }
        }
        let height_m = pins.get("height").map(|cm| cm / 100.0).or(opts.height_m);
        let soft: Vec<(usize, f32)> = self.tapes.iter().enumerate().filter(|(_, t)| t.name != "height").filter_map(|(i, t)| pins.get(&t.name).map(|v| (i, *v))).collect();
        let x0: Vec<f32> = self.variables.iter().map(|v| self.value(prior, v)).collect();
        let mut x = x0.clone();
        let all = self.model.rest(prior).positions.len();
        let n2 = (opts.noise_cm.max(1e-4) as f64).powi(2);
        let mut stages = Vec::new();
        let objective = |x: &[f32], upto: usize| -> Result<(f64, f32), String> {
            let shape = self.with(prior, x);
            let f = self.frame(&shape, height_m)?;
            let mut e = 0.0f64;
            let mut worst = 0.0f32;
            for (k, v) in self.variables.iter().enumerate() {
                e += ((x[k] - x0[k]) as f64 / v.sigma as f64).powi(2);
            }
            for (i, target) in &soft {
                if self.tapes[*i].group.stage() > upto {
                    continue;
                }
                let r = target - self.read(&f, &self.tapes[*i], height_m.is_some()).0;
                e += (r as f64).powi(2) / n2;
                worst = worst.max(r.abs());
            }
            Ok((e, worst))
        };
        let plan: Vec<usize> = (0..Group::ALL.len()).flat_map(|s| std::iter::repeat_n(s, opts.iterations)).chain(std::iter::repeat_n(Group::ALL.len() - 1, opts.polish)).collect();
        let mut last_stage = usize::MAX;
        let mut held = 0;
        let mut moved = 0;
        for stage in plan.iter().copied() {
            let active: Vec<usize> = soft.iter().enumerate().filter(|(_, (i, _))| self.tapes[*i].group.stage() <= stage).map(|(k, _)| k).collect();
            let free: Vec<usize> = (0..self.variables.len()).filter(|k| self.variables[*k].stage <= stage).collect();
            if stage != last_stage {
                if last_stage != usize::MAX {
                    stages.push(Stage { group: Group::ALL[last_stage], pins: held, variables: moved, worst_cm: objective(&x, last_stage)?.1 });
                }
                last_stage = stage;
            }
            held = active.len();
            moved = free.len();
            if active.is_empty() || free.is_empty() {
                continue;
            }
            let shape = self.with(prior, &x);
            let f = self.frame(&shape, height_m)?;
            type Row = (f32, Vec<(u32, Vec3)>, f32);
            let mut rows: Vec<Row> = Vec::with_capacity(active.len());
            for k in &active {
                let (i, target) = soft[*k];
                let (m, g) = self.read(&f, &self.tapes[i], height_m.is_some());
                rows.push((m, g, target));
            }
            let cols: Vec<Vec<Vec3>> = free.iter().map(|k| self.column(&shape, &self.variables[*k], all, x[*k])).collect();
            let (m, n) = (rows.len(), free.len());
            let mut j = vec![0.0f64; m * n];
            for (r, (_, g, _)) in rows.iter().enumerate() {
                for (c, col) in cols.iter().enumerate() {
                    j[r * n + c] = g.iter().map(|(v, d)| d.dot(col[*v as usize]) as f64).sum();
                }
            }
            let (now, _) = objective(&x, stage)?;
            for mu in DAMPING {
                let mut at_bound: Vec<Option<f32>> = vec![None; n];
                let mut trial = x.clone();
                for _ in 0..BOUND_PASSES {
                    let dinv: Vec<f64> = free.iter().enumerate().map(|(c, k)| if at_bound[c].is_some() { 0.0 } else { (self.variables[*k].sigma as f64).powi(2) / (1.0 + mu) }).collect();
                    let centre: Vec<f64> = free.iter().enumerate().map(|(c, k)| at_bound[c].map_or((x0[*k] as f64 + mu * x[*k] as f64) / (1.0 + mu), |b| b as f64)).collect();
                    let mut kmat = vec![0.0f64; m * m];
                    for a in 0..m {
                        for b in 0..m {
                            kmat[a * m + b] = (0..n).map(|c| j[a * n + c] * dinv[c] * j[b * n + c]).sum::<f64>() + if a == b { n2 } else { 0.0 };
                        }
                    }
                    let rhs: Vec<f64> = (0..m).map(|a| (rows[a].2 - rows[a].0) as f64 + (0..n).map(|c| j[a * n + c] * (x[free[c]] as f64 - centre[c])).sum::<f64>()).collect();
                    let Some(y) = cholesky_solve(&kmat, m, &rhs) else { return Err("the tape solve is singular".into()) };
                    trial = x.clone();
                    let mut newly = false;
                    for (c, k) in free.iter().enumerate() {
                        let v = &self.variables[*k];
                        let step = dinv[c] * (0..m).map(|a| j[a * n + c] * y[a]).sum::<f64>();
                        let want = (centre[c] + step) as f32;
                        trial[*k] = want.clamp(v.range[0], v.range[1]);
                        if at_bound[c].is_none() && (want < v.range[0] || want > v.range[1]) {
                            at_bound[c] = Some(trial[*k]);
                            newly = true;
                        }
                    }
                    if !newly {
                        break;
                    }
                }
                if objective(&trial, stage)?.0 <= now {
                    x = trial;
                    break;
                }
            }
        }
        if last_stage != usize::MAX {
            stages.push(Stage { group: Group::ALL[last_stage], pins: held, variables: moved, worst_cm: objective(&x, last_stage)?.1 });
        }
        let shape = self.with(prior, &x);
        let readings = self.measure(&shape, height_m)?;
        let pins_out = pins
            .iter()
            .map(|(name, target)| {
                let got = readings.iter().find(|r| &r.name == name).map_or(f32::NAN, |r| r.cm);
                (name.clone(), *target, got, target - got)
            })
            .collect();
        Ok(Solved { shape, height_m, readings, pins: pins_out, stages })
    }
}
