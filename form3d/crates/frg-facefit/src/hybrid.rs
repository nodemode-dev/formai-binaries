use frg_core::Document;
use glam::{Mat3, Mat4, Vec3};
use serde_json::{json, Value};

use crate::regions::landmark;
use crate::shapes::ShapeSet;
use crate::transfer::Fitted;

pub const KEY: &str = "face_hybrid";
pub const CHANNEL: &str = "jawOpen";
pub const RESIDUAL: &str = "corr_jawOpen";

#[derive(Debug, Clone)]
pub struct JawOptions {
    pub max_degrees: f32,
    pub min_r2: f32,
    pub arc_limit: f32,
    pub refine_pivot: bool,
}

impl Default for JawOptions {
    fn default() -> Self {
        JawOptions { max_degrees: 40.0, min_r2: 0.6, arc_limit: 0.04, refine_pivot: true }
    }
}

pub struct Setup {
    pub jaw: usize,
    pub joint: String,
    pub pivot: Vec3,
    pub axis: Vec3,
    pub weight: Vec<f32>,
    pub subtree: Vec<bool>,
}

#[derive(Debug, Clone)]
pub struct JawResult {
    pub accepted: bool,
    pub reason: Option<String>,
    pub angle: f32,
    pub fit_angle: f32,
    pub seed: f32,
    pub r2: f32,
    pub r2_seed: f32,
    pub pivot: Vec3,
    pub pivot_moved: bool,
    pub arc_error: f32,
    pub arc_percent: f32,
    pub max_error: f32,
    pub residual: Vec<Vec3>,
    pub seconds: f32,
}

pub fn setup(doc: &Document, fit: &Fitted) -> Result<Setup, String> {
    let sk = doc.skeleton.as_ref().ok_or("the model has no skeleton, build the face rig first")?;
    let jaw = frg_face::find_joint(doc, "jaw").ok_or("the face rig has no jaw joint, run face.build first")?;
    let subtree = frg_face::subtree(doc, jaw);
    let bind = Mat4::from_cols_array(&sk.joints[jaw].inverse_bind).inverse();
    let pivot = bind.w_axis.truncate();
    let axis = bind.x_axis.truncate().try_normalize().unwrap_or(Vec3::X);
    let mut weight = vec![0.0f32; fit.pos.len()];
    let mut any = false;
    for (i, (slot, v)) in fit.from.iter().enumerate() {
        let mesh = &doc.meshes[fit.meshes[*slot as usize]];
        let mut infl: Vec<(f32, bool)> = Vec::new();
        for set in &mesh.skin {
            for k in 0..4 {
                let wk = set.weights[*v as usize][k];
                if wk > 0.0 {
                    let j = set.joints[*v as usize][k] as usize;
                    infl.push((wk, subtree.get(j).copied().unwrap_or(false)));
                }
            }
        }
        infl.sort_by(|a, b| b.0.total_cmp(&a.0));
        infl.truncate(4);
        let total: f32 = infl.iter().map(|x| x.0).sum();
        let w = if total > 0.0 { infl.iter().filter(|x| x.1).map(|x| x.0).sum::<f32>() / total } else { 0.0 };
        weight[i] = w.min(1.0);
        any |= w > 0.0;
    }
    if !any {
        return Err("no face vertex is weighted to the jaw, run face.build first".into());
    }
    Ok(Setup { jaw, joint: sk.joints[jaw].name.clone(), pivot, axis, weight, subtree })
}

pub fn rotation(axis: Vec3, angle: f32) -> Mat3 {
    Mat3::from_axis_angle(axis, angle)
}

fn skinned(w: f32, r: &Mat3, p: Vec3, v: Vec3) -> Vec3 {
    v + w * ((*r * (v - p) + p) - v)
}

fn energy(s: &Setup, fit: &Fitted, d: &[Vec3], mask: &[f32], pivot: Vec3, theta: f32) -> f32 {
    let r = rotation(s.axis, theta);
    let mut e = 0.0f32;
    for i in 0..fit.pos.len() {
        if mask[i] > 0.0 {
            let t = fit.pos[i] + d[i];
            e += (skinned(s.weight[i], &r, pivot, fit.pos[i]) - t).length_squared();
        }
    }
    e
}

fn golden(f: &dyn Fn(f32) -> f32, lo: f32, hi: f32) -> f32 {
    let g = 0.618_034_f32;
    let (mut a, mut b) = (lo, hi);
    let mut c = b - g * (b - a);
    let mut d = a + g * (b - a);
    let (mut fc, mut fd) = (f(c), f(d));
    for _ in 0..40 {
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - g * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + g * (b - a);
            fd = f(d);
        }
    }
    (a + b) * 0.5
}

fn seed_angle(s: &Setup, fit: &Fitted, d: &[Vec3], mask: &[f32], pivot: Vec3, fallback: f32) -> f32 {
    for floor in [0.99f32, 0.5] {
        let (mut cross, mut dot, mut n) = (0.0f32, 0.0f32, 0);
        for i in 0..fit.pos.len() {
            if mask[i] > 0.0 && s.weight[i] >= floor {
                let u = fit.pos[i] - pivot;
                let w = fit.pos[i] + d[i] - pivot;
                let (u, w) = (u - s.axis * u.dot(s.axis), w - s.axis * w.dot(s.axis));
                cross += s.axis.dot(u.cross(w));
                dot += u.dot(w);
                n += 1;
            }
        }
        if n >= 10 {
            return cross.atan2(dot);
        }
    }
    fallback
}

pub fn synthetic(s: &Setup, fit: &Fitted, d: &[Vec3], degrees: f32) -> Vec<Vec3> {
    let r = rotation(s.axis, degrees.to_radians());
    (0..fit.pos.len()).map(|i| skinned(s.weight[i], &r, s.pivot, fit.pos[i]) - fit.pos[i] + d[i]).collect()
}

pub fn residual(s: &Setup, fit: &Fitted, d: &[Vec3], pivot: Vec3, theta: f32) -> Vec<Vec3> {
    let r = rotation(s.axis, theta);
    (0..fit.pos.len())
        .map(|i| {
            let w = s.weight[i];
            let v = fit.pos[i];
            let posed = skinned(w, &r, pivot, v);
            let target = v + d[i];
            let a = Mat3::IDENTITY * (1.0 - w) + r * w;
            let diff = target - posed;
            if a.determinant().abs() < 0.2 {
                diff
            } else {
                a.inverse() * diff
            }
        })
        .collect()
}

fn arc_error(s: &Setup, fit: &Fitted, d: &[Vec3], res: &[Vec3], pivot: Vec3, theta: f32) -> f32 {
    let r = rotation(s.axis, theta * 0.5);
    let mut worst = 0.0f32;
    for i in 0..fit.pos.len() {
        let w = s.weight[i];
        let v = fit.pos[i];
        let hybrid = skinned(w, &r, pivot, v + res[i] * 0.5);
        let shape = v + d[i] * 0.5;
        worst = worst.max((hybrid - shape).length());
    }
    worst
}

fn max_error_at_one(s: &Setup, fit: &Fitted, d: &[Vec3], res: &[Vec3], pivot: Vec3, theta: f32) -> f32 {
    let r = rotation(s.axis, theta);
    let mut worst = 0.0f32;
    for i in 0..fit.pos.len() {
        let w = s.weight[i];
        let v = fit.pos[i];
        let a = Mat3::IDENTITY * (1.0 - w) + r * w;
        let hybrid = skinned(w, &r, pivot, v) + a * res[i];
        worst = worst.max((hybrid - (v + d[i])).length());
    }
    worst
}

pub fn fit_jaw(s: &Setup, fit: &Fitted, d: &[Vec3], opts: &JawOptions) -> JawResult {
    let started = std::time::Instant::now();
    let n = fit.pos.len();
    let mask: Vec<f32> = (0..n).map(|i| if s.weight[i] > 0.0 || d[i].length_squared() > 1e-12 { 1.0 } else { 0.0 }).collect();
    let total: f32 = (0..n).map(|i| mask[i] * d[i].length_squared()).sum();
    let tmax = opts.max_degrees.to_radians();
    let mouth_w = match (landmark(&fit.state, "mouth_l"), landmark(&fit.state, "mouth_r")) {
        (Some(a), Some(b)) => a.distance(b),
        _ => 0.05,
    };
    let none = |reason: &str| JawResult {
        accepted: false,
        reason: Some(reason.into()),
        angle: 0.0,
        fit_angle: 0.0,
        seed: 0.0,
        r2: 0.0,
        r2_seed: 0.0,
        pivot: s.pivot,
        pivot_moved: false,
        arc_error: 0.0,
        arc_percent: 0.0,
        max_error: 0.0,
        residual: Vec::new(),
        seconds: started.elapsed().as_secs_f32(),
    };
    if total < 1e-12 {
        return none("the jawOpen shape has no motion");
    }
    let mut pivot = s.pivot;
    let mut theta_seed = seed_angle(s, fit, d, &mask, pivot, 0.5 * tmax);
    let mut axis_s = s;
    let flipped;
    let flip_setup;
    if theta_seed < 0.0 {
        flip_setup = Setup { jaw: s.jaw, joint: s.joint.clone(), pivot: s.pivot, axis: -s.axis, weight: s.weight.clone(), subtree: s.subtree.clone() };
        axis_s = &flip_setup;
        theta_seed = -theta_seed;
        flipped = true;
    } else {
        flipped = false;
    }
    let s2 = axis_s;
    let theta_seed = theta_seed.clamp(0.0, tmax);
    let solve = |p: Vec3| golden(&|t| energy(s2, fit, d, &mask, p, t), 0.0, tmax);
    let mut theta = solve(pivot);
    let e = energy(s2, fit, d, &mask, pivot, theta);
    let r2_of = |e: f32| 1.0 - e / total;
    let r2_seed = r2_of(energy(s2, fit, d, &mask, pivot, theta_seed));
    let mut moved = false;
    if opts.refine_pivot {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &fit.pos {
            lo = lo.min(p.z);
            hi = hi.max(p.z);
        }
        let reach = 0.1 * (hi - lo);
        let base = pivot;
        let r2_before = r2_of(e);
        let mut step = reach * 0.5;
        let mut at = pivot;
        let mut best = e;
        let mut t_best = theta;
        for _ in 0..6 {
            let mut improved = false;
            for (dy, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let cand = at + Vec3::new(0.0, dy * step, dz * step);
                if (cand.y - base.y).abs() > reach || (cand.z - base.z).abs() > reach {
                    continue;
                }
                let t = solve(cand);
                let ec = energy(s2, fit, d, &mask, cand, t);
                if ec < best {
                    best = ec;
                    at = cand;
                    t_best = t;
                    improved = true;
                }
            }
            if !improved {
                step *= 0.5;
            }
        }
        if r2_of(best) - r2_before >= 0.05 {
            pivot = at;
            theta = t_best;
            moved = true;
        }
    }
    let fit_angle = theta;
    let mut used = theta;
    let limit = opts.arc_limit * mouth_w;
    let mut res = residual(s2, fit, d, pivot, used);
    let mut arc = arc_error(s2, fit, d, &res, pivot, used);
    let mut guard = 0;
    while arc > limit && used > 2.0_f32.to_radians() && guard < 40 {
        used *= 0.9;
        res = residual(s2, fit, d, pivot, used);
        arc = arc_error(s2, fit, d, &res, pivot, used);
        guard += 1;
    }
    let e_used = energy(s2, fit, d, &mask, pivot, used);
    let r2 = r2_of(e_used);
    let max_err = max_error_at_one(s2, fit, d, &res, pivot, used);
    let mut out = JawResult {
        accepted: true,
        reason: None,
        angle: used.to_degrees(),
        fit_angle: fit_angle.to_degrees(),
        seed: theta_seed.to_degrees(),
        r2,
        r2_seed,
        pivot,
        pivot_moved: moved,
        arc_error: arc,
        arc_percent: arc / mouth_w * 100.0,
        max_error: max_err,
        residual: res,
        seconds: started.elapsed().as_secs_f32(),
    };
    if flipped {
        out.angle = -out.angle;
    }
    if arc > limit {
        out.accepted = false;
        out.reason = Some(format!("the half way arc error stays at {:.2} percent of the mouth width", arc / mouth_w * 100.0));
    } else if r2 < opts.min_r2 {
        out.accepted = false;
        out.reason = Some(format!("the jaw explains {:.0} percent of jawOpen at the largest angle that keeps the half way error in bounds, under the {:.0} percent needed", r2 * 100.0, opts.min_r2 * 100.0));
    }
    out
}

pub const COUPLED_SHARE: f32 = 0.5;
pub const ALWAYS_COUPLED: &str = "mouthClose";

#[derive(Debug, Clone)]
pub struct Coupled {
    pub name: String,
    pub share: f32,
    pub alone_error: f32,
    pub with_jaw_error: f32,
    pub naive_error: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Seal {
    pub neutral: f32,
    pub shapes: f32,
    pub hybrid: f32,
    pub naive: f32,
}

fn turn(s: &Setup, r: &JawResult) -> Mat3 {
    let axis = if r.angle < 0.0 { -s.axis } else { s.axis };
    rotation(axis, r.angle.abs().to_radians())
}

fn linear(w: f32, r: &Mat3) -> Mat3 {
    Mat3::IDENTITY * (1.0 - w) + *r * w
}

fn unturn(w: f32, r: &Mat3, d: Vec3) -> Vec3 {
    let a = linear(w, r);
    if a.determinant().abs() < 0.2 {
        d
    } else {
        a.inverse() * d
    }
}

pub fn rotate_coupled(s: &Setup, fit: &Fitted, r: &JawResult, jaw: &[Vec3], set: &mut ShapeSet) -> (Vec<Coupled>, Option<Seal>) {
    let rot = turn(s, r);
    let n = fit.pos.len();
    let mut found: Vec<usize> = Vec::new();
    let mut shares: Vec<f32> = Vec::new();
    for (k, (name, d)) in set.names.iter().zip(&set.deltas).enumerate() {
        if name == CHANNEL || name == RESIDUAL || d.len() != n {
            continue;
        }
        let total: f32 = d.iter().map(|x| x.length_squared()).sum();
        let on: f32 = (0..n).filter(|i| s.weight[*i] >= 0.5).map(|i| d[i].length_squared()).sum();
        let share = if total > 1e-12 { on / total } else { 0.0 };
        if share >= COUPLED_SHARE || name == ALWAYS_COUPLED {
            found.push(k);
            shares.push(share);
        }
    }
    let seal_input = set.names.iter().position(|x| x == ALWAYS_COUPLED).map(|k| set.deltas[k].clone());
    let mut report = Vec::new();
    for (j, k) in found.iter().enumerate() {
        let before = set.deltas[*k].clone();
        let turned: Vec<Vec3> = (0..n).map(|i| unturn(s.weight[i], &rot, before[i])).collect();
        let (mut alone, mut with_jaw, mut naive) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0..n {
            let a = linear(s.weight[i], &rot);
            let base = skinned(s.weight[i], &rot, r.pivot, fit.pos[i]) + a * r.residual[i];
            let target = fit.pos[i] + jaw[i] + before[i];
            with_jaw = with_jaw.max((base + a * turned[i] - target).length());
            naive = naive.max((base + a * before[i] - target).length());
            alone = alone.max(turned[i].distance(before[i]));
        }
        report.push(Coupled { name: set.names[*k].clone(), share: shares[j], alone_error: alone, with_jaw_error: with_jaw, naive_error: naive });
        set.deltas[*k] = turned;
    }
    let seal = seal_input.and_then(|close| seal_gap(s, fit, r, &rot, jaw, &close));
    (report, seal)
}

fn nearest(fit: &Fitted, p: Vec3) -> usize {
    (0..fit.pos.len()).min_by(|a, b| fit.pos[*a].distance_squared(p).total_cmp(&fit.pos[*b].distance_squared(p))).unwrap_or(0)
}

fn seal_gap(s: &Setup, fit: &Fitted, r: &JawResult, rot: &Mat3, jaw: &[Vec3], close: &[Vec3]) -> Option<Seal> {
    let u = nearest(fit, landmark(&fit.state, "lip_upper_mid")?);
    let l = nearest(fit, landmark(&fit.state, "lip_lower_mid")?);
    let up = fit.frame.up;
    let gap = |pu: Vec3, pl: Vec3| (pu - pl).dot(up);
    let posed = |i: usize, extra: Vec3| skinned(s.weight[i], rot, r.pivot, fit.pos[i]) + linear(s.weight[i], rot) * (r.residual[i] + extra);
    let turned = |i: usize| unturn(s.weight[i], rot, close[i]);
    Some(Seal {
        neutral: gap(fit.pos[u], fit.pos[l]),
        shapes: gap(fit.pos[u] + jaw[u] + close[u], fit.pos[l] + jaw[l] + close[l]),
        hybrid: gap(posed(u, turned(u)), posed(l, turned(l))),
        naive: gap(posed(u, close[u]), posed(l, close[l])),
    })
}

pub fn convert(set: &mut ShapeSet, result: &JawResult) -> bool {
    let Some(at) = set.names.iter().position(|n| n == CHANNEL) else { return false };
    if !result.accepted || result.residual.len() != set.deltas[at].len() {
        return false;
    }
    set.deltas[at] = result.residual.clone();
    set.names[at] = RESIDUAL.to_string();
    true
}

pub fn manifest(s: &Setup, r: &JawResult, tongue: &str, names: &[String], rotated: &[String]) -> Value {
    let mut channels = serde_json::Map::new();
    for n in names {
        if n == CHANNEL {
            continue;
        }
        let driver = if n.starts_with("eyeLook") { "bone+shape" } else { "shape" };
        let mut entry = json!({"driver": driver});
        if rotated.contains(n) {
            entry["jaw_rotated"] = json!(true);
            entry["angle_degrees"] = json!(r.angle.abs());
        }
        channels.insert(n.clone(), entry);
    }
    channels.insert(
        CHANNEL.into(),
        json!({
            "driver": "bone",
            "joint": s.joint,
            "axis": [1.0, 0.0, 0.0],
            "sign": if r.angle < 0.0 { -1.0 } else { 1.0 },
            "pivot": r.pivot.to_array(),
            "angle_degrees": r.angle.abs(),
            "fit_degrees": r.fit_angle.abs(),
            "r2": r.r2,
            "residual": RESIDUAL,
        }),
    );
    json!({"profile": "hybrid", "channels": channels, "tongue": tongue})
}

pub fn manifest_shapes(names: &[String], tongue: &str) -> Value {
    let mut channels = serde_json::Map::new();
    for n in names {
        channels.insert(n.clone(), json!({"driver": "shape"}));
    }
    json!({"profile": "shapes", "channels": channels, "tongue": tongue})
}

pub fn load(doc: &Document) -> Option<Value> {
    doc.ext.get(KEY).cloned()
}

pub fn store(doc: &mut Document, v: Value) {
    doc.ext.insert(KEY.to_string(), v);
}

pub fn jaw_channel(doc: &Document) -> Option<(String, [f32; 3], f32)> {
    let v = doc.ext.get(KEY)?;
    let c = v.get("channels")?.get(CHANNEL)?;
    if c.get("driver")?.as_str()? != "bone" {
        return None;
    }
    let sign = c.get("sign").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let angle = c.get("angle_degrees").and_then(Value::as_f64)? as f32;
    Some((c.get("joint")?.as_str()?.to_string(), [sign, 0.0, 0.0], angle))
}
