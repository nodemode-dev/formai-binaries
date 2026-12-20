use frg_core::{Mesh, SkinSet};

pub type Infl = Vec<(u16, f32)>;

pub const MAX: usize = 8;
const FLOOR: f32 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Norm {
    Interactive,
    Post,
    Off,
}

impl Norm {
    pub fn parse(text: &str) -> Option<Norm> {
        match text {
            "interactive" => Some(Norm::Interactive),
            "post" => Some(Norm::Post),
            "off" => Some(Norm::Off),
            _ => None,
        }
    }
}

pub fn sort_desc(list: &mut Infl) {
    list.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
}

pub fn read(mesh: &Mesh, v: usize) -> Infl {
    let mut out: Infl = Vec::new();
    for set in &mesh.skin {
        let (Some(j), Some(w)) = (set.joints.get(v), set.weights.get(v)) else { continue };
        for k in 0..4 {
            if w[k] > 0.0 {
                match out.iter_mut().find(|e| e.0 == j[k]) {
                    Some(e) => e.1 += w[k],
                    None => out.push((j[k], w[k])),
                }
            }
        }
    }
    sort_desc(&mut out);
    out
}

pub fn channel(list: &Infl, joint: u16) -> f32 {
    list.iter().find(|e| e.0 == joint).map_or(0.0, |e| e.1)
}

pub fn write(mesh: &mut Mesh, v: usize, list: &Infl) {
    let n = mesh.positions.len();
    while mesh.skin.len() < 2 && list.len() > 4 * mesh.skin.len() {
        mesh.skin.push(SkinSet { joints: vec![[0; 4]; n], weights: vec![[0.0; 4]; n] });
    }
    for (si, set) in mesh.skin.iter_mut().enumerate() {
        let mut j = [0u16; 4];
        let mut w = [0f32; 4];
        for k in 0..4 {
            if let Some(e) = list.get(si * 4 + k) {
                j[k] = e.0;
                w[k] = e.1;
            }
        }
        set.joints[v] = j;
        set.weights[v] = w;
    }
}

pub fn trim(mesh: &mut Mesh) {
    while mesh.skin.len() > 1 && mesh.skin.last().is_some_and(|s| s.weights.iter().all(|w| w.iter().all(|x| *x == 0.0))) {
        mesh.skin.pop();
    }
}

fn exact(list: &mut Infl) {
    sort_desc(list);
    if list.len() > 1 {
        let rest: f64 = list[1..].iter().map(|e| e.1 as f64).sum();
        list[0].1 = (1.0 - rest) as f32;
    } else if let Some(e) = list.first_mut() {
        e.1 = 1.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Proportional,
    Largest,
}

pub fn is_locked(locked: &[bool], joint: u16) -> bool {
    locked.get(joint as usize).copied().unwrap_or(false)
}

pub fn finalize(old: &Infl, new: Infl, locked: &[bool], fill: Fill) -> Infl {
    let kept: Infl = old.iter().filter(|e| is_locked(locked, e.0)).copied().collect();
    let held: f64 = kept.iter().map(|e| e.1 as f64).sum();
    if held >= 1.0 - 1e-6 {
        return old.clone();
    }
    let mut free: Infl = new.into_iter().filter(|e| !is_locked(locked, e.0) && e.1.is_finite() && e.1 > FLOOR).collect();
    if free.is_empty() {
        free = old.iter().filter(|e| !is_locked(locked, e.0)).copied().collect();
    }
    if free.is_empty() {
        return old.clone();
    }
    sort_desc(&mut free);
    while free.len() + kept.len() > MAX {
        free.pop();
    }
    if free.is_empty() {
        return old.clone();
    }
    let target = 1.0 - held;
    let sum: f64 = free.iter().map(|e| e.1 as f64).sum();
    if fill == Fill::Largest && sum < target {
        free[0].1 += (target - sum) as f32;
    } else if sum > 0.0 {
        let k = (target / sum) as f32;
        free.iter_mut().for_each(|e| e.1 *= k);
    }
    let mut out = kept;
    let at = out.len();
    out.extend(free);
    if at == 0 {
        exact(&mut out);
    } else {
        let rest: f64 = out.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, e)| e.1 as f64).sum();
        out[at].1 = (1.0 - rest) as f32;
        sort_desc(&mut out);
    }
    out
}

pub fn set_joint(cur: &Infl, joint: u16, value: f32, locked: &[bool], norm: Norm) -> Infl {
    let held: f64 = cur.iter().filter(|e| e.0 != joint && is_locked(locked, e.0)).map(|e| e.1 as f64).sum();
    let cap = (1.0 - held).max(0.0) as f32;
    let mut value = if value.is_finite() { value.clamp(0.0, cap) } else { 0.0 };
    let mut out: Infl = cur.iter().filter(|e| e.0 != joint).copied().collect();
    let mut fill = Fill::Proportional;
    match norm {
        Norm::Interactive => {
            let others: f64 = out.iter().filter(|e| !is_locked(locked, e.0)).map(|e| e.1 as f64).sum();
            if others > 0.0 {
                let k = ((cap - value) as f64 / others) as f32;
                out.iter_mut().filter(|e| !is_locked(locked, e.0)).for_each(|e| e.1 *= k);
            } else {
                value = cap;
            }
        }
        Norm::Post => {}
        Norm::Off => fill = Fill::Largest,
    }
    out.push((joint, value));
    finalize(cur, out, locked, fill)
}

pub fn swapped(list: &Infl, swap: &[u16]) -> Infl {
    list.iter().map(|e| (swap.get(e.0 as usize).copied().unwrap_or(e.0), e.1)).collect()
}

pub fn blend(a: &Infl, ka: f32, b: &Infl, kb: f32) -> Infl {
    let mut out: Infl = a.iter().map(|e| (e.0, e.1 * ka)).collect();
    for e in b {
        match out.iter_mut().find(|x| x.0 == e.0) {
            Some(x) => x.1 += e.1 * kb,
            None => out.push((e.0, e.1 * kb)),
        }
    }
    out
}

pub fn distance(a: &Infl, b: &Infl) -> f32 {
    let mut total = 0.0;
    for e in a {
        total += (e.1 - channel(b, e.0)).abs();
    }
    for e in b {
        if !a.iter().any(|x| x.0 == e.0) {
            total += e.1;
        }
    }
    total * 0.5
}
