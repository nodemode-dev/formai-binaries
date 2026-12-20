use std::collections::HashMap;

use frg_core::Document;

use crate::infl::{self, blend, channel, finalize, read, set_joint, sort_desc, swapped, Fill, Infl, Norm};
use crate::sym::Sym;
use crate::topo::Topo;

#[derive(Debug)]
pub struct Fail {
    pub code: &'static str,
    pub message: String,
}

pub(crate) fn fail(code: &'static str, message: impl Into<String>) -> Fail {
    Fail { code, message: message.into() }
}

pub(crate) fn bad(message: impl Into<String>) -> Fail {
    fail("bad_args", message)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Replace,
    Add,
    Subtract,
    Scale,
    Smooth,
    Sharpen,
}

impl Mode {
    pub fn parse(text: &str) -> Option<Mode> {
        match text {
            "replace" => Some(Mode::Replace),
            "add" => Some(Mode::Add),
            "subtract" => Some(Mode::Subtract),
            "scale" => Some(Mode::Scale),
            "smooth" => Some(Mode::Smooth),
            "sharpen" => Some(Mode::Sharpen),
            _ => None,
        }
    }

    fn dab(self, w: f32, value: f32, f: f32, avg: f32) -> f32 {
        let out = match self {
            Mode::Replace => w + (value - w) * f,
            Mode::Add => w + value * f,
            Mode::Subtract => w - value * f,
            Mode::Scale => w * (1.0 + (value - 1.0) * f),
            Mode::Smooth => w + (avg - w) * value * f,
            Mode::Sharpen => w + (w - avg) * value * f,
        };
        out.clamp(0.0, 1.0)
    }

    fn needs_neighbours(self) -> bool {
        matches!(self, Mode::Smooth | Mode::Sharpen)
    }
}

pub struct Target {
    pub mesh: usize,
    pub indices: Vec<u32>,
    pub falloff: Vec<f32>,
}

#[derive(Debug, Default)]
pub struct Stats {
    pub changed: usize,
    pub unweighted: usize,
    pub unmatched: usize,
    pub symmetry_before: Option<f32>,
    pub symmetry_after: Option<f32>,
    pub pairs: usize,
    pub skipped: usize,
    pub blocked: usize,
    pub deviation: Option<f32>,
}

pub(crate) struct Ctx {
    pub(crate) joints: usize,
    pub(crate) locked: Vec<bool>,
    pub(crate) parents: Vec<Option<usize>>,
}

pub(crate) fn prepare(doc: &Document) -> Result<Ctx, Fail> {
    let joints = doc.skeleton.as_ref().map_or(0, |s| s.joints.len());
    if joints == 0 || !doc.meshes.iter().any(|m| m.skinned()) {
        return Err(fail("no_skin", "build a skeleton with skin weights first"));
    }
    let mut locked = vec![false; joints];
    for j in &doc.skin_locks {
        if *j < joints {
            locked[*j] = true;
        }
    }
    let parents = doc.skeleton.as_ref().map_or(Vec::new(), |s| s.joints.iter().map(|j| j.parent).collect());
    Ok(Ctx { joints, locked, parents })
}

pub(crate) fn skinned(doc: &Document) -> Vec<usize> {
    doc.meshes.iter().enumerate().filter(|(_, m)| m.skinned()).map(|(i, _)| i).collect()
}

pub(crate) fn store(doc: &mut Document, mi: usize, v: usize, old: &Infl, new: &Infl) -> bool {
    if old == new {
        return false;
    }
    infl::write(&mut doc.meshes[mi], v, new);
    true
}

pub(crate) fn close(doc: &mut Document, stats: &Stats) {
    for m in doc.meshes.iter_mut() {
        infl::trim(m);
    }
    if stats.changed > 0 {
        doc.rig.provisional_skin = false;
    }
}

fn paint(doc: &mut Document, ctx: &Ctx, mode: Mode, value: f32, all: HashMap<(usize, u32, u16), f32>, norm: Norm) -> Stats {
    let mut topos: HashMap<usize, Topo> = HashMap::new();
    if mode.needs_neighbours() {
        for (mi, _, _) in all.keys() {
            topos.entry(*mi).or_insert_with(|| Topo::build(&doc.meshes[*mi]));
        }
    }
    let mut news: Vec<((usize, u32, u16), f32)> = Vec::with_capacity(all.len());
    for ((mi, v, j), f) in &all {
        let mesh = &doc.meshes[*mi];
        let w = channel(&read(mesh, *v as usize), *j);
        let mut avg = w;
        if mode.needs_neighbours() {
            let topo = &topos[mi];
            let nb = &topo.nbr[topo.rep[*v as usize] as usize];
            if !nb.is_empty() {
                avg = nb.iter().map(|u| channel(&read(mesh, *u as usize), *j)).sum::<f32>() / nb.len() as f32;
            }
        }
        news.push(((*mi, *v, *j), mode.dab(w, value, *f, avg)));
    }
    news.sort_by_key(|e| e.0);
    let mut stats = Stats::default();
    for ((mi, v, j), nw) in news {
        let old = read(&doc.meshes[mi], v as usize);
        let new = set_joint(&old, j, nw, &ctx.locked, norm);
        if store(doc, mi, v as usize, &old, &new) {
            stats.changed += 1;
        }
    }
    close(doc, &stats);
    stats
}

pub(crate) fn check_joint(ctx: &Ctx, joint: usize) -> Result<(), Fail> {
    if joint >= ctx.joints {
        return Err(bad(format!("joint {joint} does not exist")));
    }
    if ctx.locked[joint] {
        return Err(fail("locked", format!("joint {joint} is locked")));
    }
    Ok(())
}

pub fn stroke(doc: &mut Document, joint: usize, mode: Mode, value: f32, targets: &[Target], norm: Norm, mirror: bool) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    check_joint(&ctx, joint)?;
    let sym = if mirror { Some(Sym::build(doc).map_err(|e| fail("no_mirror", e))?) } else { None };
    let mut ops: HashMap<(usize, u32, u16), f32> = HashMap::new();
    let j16 = joint as u16;
    for t in targets {
        let Some(mesh) = doc.meshes.get(t.mesh).filter(|m| m.skinned()) else { return Err(bad(format!("mesh {} is not a skinned mesh", t.mesh))) };
        let topo = Topo::build(mesh);
        for (k, i) in t.indices.iter().enumerate() {
            if *i as usize >= mesh.positions.len() {
                return Err(bad(format!("vertex {i} is outside mesh {}", t.mesh)));
            }
            let f = t.falloff.get(k).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            if f <= 0.0 {
                continue;
            }
            for m in topo.members(*i) {
                let slot = ops.entry((t.mesh, m, j16)).or_insert(0.0);
                *slot = slot.max(f);
                if let Some(s) = &sym {
                    if let Some((m2, v2)) = s.partner[t.mesh][m as usize] {
                        let j2 = s.swap[joint];
                        if (m2 as usize, v2, j2) != (t.mesh, m, j16) && !ctx.locked[j2 as usize] {
                            let slot = ops.entry((m2 as usize, v2, j2)).or_insert(0.0);
                            *slot = slot.max(f);
                        }
                    }
                }
            }
        }
    }
    Ok(paint(doc, &ctx, mode, value, ops, norm))
}

pub fn flood(doc: &mut Document, joint: usize, mode: Mode, value: f32, mesh: Option<usize>, norm: Norm) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    check_joint(&ctx, joint)?;
    let list = match mesh {
        Some(m) if doc.meshes.get(m).is_some_and(|x| x.skinned()) => vec![m],
        Some(m) => return Err(bad(format!("mesh {m} is not a skinned mesh"))),
        None => skinned(doc),
    };
    let mut ops: HashMap<(usize, u32, u16), f32> = HashMap::new();
    for mi in list {
        for v in 0..doc.meshes[mi].positions.len() {
            ops.insert((mi, v as u32, joint as u16), 1.0);
        }
    }
    Ok(paint(doc, &ctx, mode, value, ops, norm))
}

pub fn smooth(doc: &mut Document, joint: Option<usize>, iterations: usize, strength: f32) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    if let Some(j) = joint {
        check_joint(&ctx, j)?;
    }
    let s = strength.clamp(0.0, 1.0);
    let mut stats = Stats::default();
    let mut acc = vec![0f32; ctx.joints];
    let mut mark = vec![false; ctx.joints];
    for mi in skinned(doc) {
        let n = doc.meshes[mi].positions.len();
        let topo = Topo::build(&doc.meshes[mi]);
        let orig: Vec<Infl> = (0..n).map(|v| read(&doc.meshes[mi], v)).collect();
        if let Some(j) = joint {
            let j16 = j as u16;
            let mut cur: Vec<f32> = orig.iter().map(|l| channel(l, j16)).collect();
            for _ in 0..iterations {
                let mut next = cur.clone();
                for r in 0..n {
                    let nb = &topo.nbr[r];
                    if topo.rep[r] as usize != r || nb.is_empty() {
                        continue;
                    }
                    let avg = nb.iter().map(|u| cur[*u as usize]).sum::<f32>() / nb.len() as f32;
                    next[r] = cur[r] + s * (avg - cur[r]);
                }
                cur = next;
            }
            for v in 0..n {
                let target = cur[topo.rep[v] as usize];
                if (target - channel(&orig[v], j16)).abs() > 1e-7 {
                    let new = set_joint(&orig[v], j16, target, &ctx.locked, Norm::Interactive);
                    if store(doc, mi, v, &orig[v], &new) {
                        stats.changed += 1;
                    }
                }
            }
            continue;
        }
        let mut cur = orig.clone();
        let mut touched: Vec<u16> = Vec::new();
        for _ in 0..iterations {
            let mut next = cur.clone();
            for r in 0..n {
                let nb = &topo.nbr[r];
                if topo.rep[r] as usize != r || nb.is_empty() {
                    continue;
                }
                let k = s / nb.len() as f32;
                let mut put = |j: u16, x: f32, acc: &mut Vec<f32>, touched: &mut Vec<u16>| {
                    if !mark[j as usize] {
                        mark[j as usize] = true;
                        touched.push(j);
                    }
                    acc[j as usize] += x;
                };
                for e in &cur[r] {
                    put(e.0, e.1 * (1.0 - s), &mut acc, &mut touched);
                }
                for u in nb {
                    for e in &cur[*u as usize] {
                        put(e.0, e.1 * k, &mut acc, &mut touched);
                    }
                }
                let list: Infl = touched
                    .drain(..)
                    .map(|j| {
                        let w = acc[j as usize];
                        acc[j as usize] = 0.0;
                        mark[j as usize] = false;
                        (j, w)
                    })
                    .collect();
                next[r] = finalize(&orig[r], list, &ctx.locked, Fill::Proportional);
            }
            cur = next;
        }
        for v in 0..n {
            let new = &cur[topo.rep[v] as usize];
            if store(doc, mi, v, &orig[v], new) {
                stats.changed += 1;
            }
        }
    }
    close(doc, &stats);
    Ok(stats)
}

pub fn mirror(doc: &mut Document, from_left: bool) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    let sym = Sym::build(doc).map_err(|e| fail("no_mirror", e))?;
    let mut stats = Stats { symmetry_before: Some(sym.error(doc).0), ..Stats::default() };
    let mut edits: Vec<(usize, usize, Infl, Infl)> = Vec::new();
    for mi in skinned(doc) {
        let mesh = &doc.meshes[mi];
        for v in 0..mesh.positions.len() {
            let s = sym.side(mesh.positions[v]);
            let dest = if from_left { s < -sym.eps } else { s > sym.eps };
            let center = s.abs() <= sym.eps;
            if !dest && !center {
                continue;
            }
            let Some((m2, v2)) = sym.partner[mi][v] else {
                stats.unmatched += 1;
                continue;
            };
            let own = read(mesh, v);
            let src = swapped(&read(&doc.meshes[m2 as usize], v2 as usize), &sym.swap);
            let new = if dest { src } else { blend(&own, 0.5, &src, 0.5) };
            let new = finalize(&own, new, &ctx.locked, Fill::Proportional);
            edits.push((mi, v, own, new));
        }
    }
    for (mi, v, old, new) in edits {
        if store(doc, mi, v, &old, &new) {
            stats.changed += 1;
        }
    }
    let (after, pairs) = sym.error(doc);
    stats.symmetry_after = Some(after);
    stats.pairs = pairs;
    close(doc, &stats);
    Ok(stats)
}

fn each(doc: &mut Document, ctx: &Ctx, fill: Fill, f: impl Fn(&Infl) -> Option<Infl>) -> Stats {
    let mut stats = Stats::default();
    for mi in skinned(doc) {
        for v in 0..doc.meshes[mi].positions.len() {
            let old = read(&doc.meshes[mi], v);
            if old.is_empty() {
                stats.unweighted += 1;
            }
            let Some(new) = f(&old) else { continue };
            let new = finalize(&old, new, &ctx.locked, fill);
            if store(doc, mi, v, &old, &new) {
                stats.changed += 1;
            }
        }
    }
    close(doc, &stats);
    stats
}

pub fn prune(doc: &mut Document, threshold: f32) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    if !(0.0..=1.0).contains(&threshold) {
        return Err(bad("threshold must be between 0 and 1"));
    }
    let locked = ctx.locked.clone();
    Ok(each(doc, &ctx, Fill::Proportional, |old| {
        let mut new: Infl = old.iter().filter(|e| e.1 >= threshold || infl::is_locked(&locked, e.0)).copied().collect();
        if !new.iter().any(|e| !infl::is_locked(&locked, e.0)) {
            if let Some(top) = old.iter().find(|e| !infl::is_locked(&locked, e.0)) {
                new.push(*top);
            }
        }
        Some(new)
    }))
}

pub fn limit(doc: &mut Document, max: usize) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    if !(1..=infl::MAX).contains(&max) {
        return Err(bad("max must be between 1 and 8"));
    }
    let locked = ctx.locked.clone();
    Ok(each(doc, &ctx, Fill::Proportional, |old| {
        if old.len() <= max {
            return None;
        }
        let mut new: Infl = old.iter().filter(|e| infl::is_locked(&locked, e.0)).copied().collect();
        for e in old.iter().filter(|e| !infl::is_locked(&locked, e.0)) {
            if new.len() >= max {
                break;
            }
            new.push(*e);
        }
        sort_desc(&mut new);
        Some(new)
    }))
}

pub fn normalize(doc: &mut Document) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    Ok(each(doc, &ctx, Fill::Proportional, |old| if old.is_empty() { None } else { Some(old.clone()) }))
}

pub fn reset(doc: &mut Document, joint: usize) -> Result<Stats, Fail> {
    let ctx = prepare(doc)?;
    check_joint(&ctx, joint)?;
    let parent = doc.skeleton.as_ref().and_then(|s| s.joints[joint].parent).filter(|p| !ctx.locked[*p]);
    let locked = ctx.locked.clone();
    let j16 = joint as u16;
    Ok(each(doc, &ctx, Fill::Proportional, |old| {
        let w = channel(old, j16);
        if w <= 0.0 {
            return None;
        }
        let mut new: Infl = old.iter().filter(|e| e.0 != j16).copied().collect();
        if !new.iter().any(|e| !infl::is_locked(&locked, e.0)) {
            new.push((parent? as u16, w));
        }
        Some(new)
    }))
}

pub fn at(doc: &Document, mesh: usize, vertex: usize) -> Result<Vec<(usize, String, f32)>, Fail> {
    let m = doc.meshes.get(mesh).ok_or_else(|| bad(format!("mesh {mesh} does not exist")))?;
    if vertex >= m.positions.len() {
        return Err(bad(format!("vertex {vertex} is outside mesh {mesh}")));
    }
    let names = doc.skeleton.as_ref().map(|s| &s.joints);
    Ok(read(m, vertex).into_iter().map(|(j, w)| (j as usize, names.and_then(|n| n.get(j as usize)).map_or(String::new(), |x| x.name.clone()), w)).collect())
}

pub fn set_locks(doc: &mut Document, joints: &[usize], locked: bool) -> Result<bool, Fail> {
    let count = doc.skeleton.as_ref().map_or(0, |s| s.joints.len());
    if count == 0 {
        return Err(fail("no_skeleton", "build a skeleton first"));
    }
    if let Some(j) = joints.iter().find(|j| **j >= count) {
        return Err(bad(format!("joint {j} does not exist")));
    }
    let mut next: Vec<usize> = doc.skin_locks.iter().copied().filter(|j| *j < count).collect();
    for j in joints {
        if locked && !next.contains(j) {
            next.push(*j);
        }
        if !locked {
            next.retain(|x| x != j);
        }
    }
    next.sort_unstable();
    next.dedup();
    let changed = next != doc.skin_locks;
    doc.skin_locks = next;
    Ok(changed)
}

pub fn has_skin(doc: &Document) -> bool {
    doc.skeleton.as_ref().is_some_and(|s| !s.joints.is_empty()) && doc.meshes.iter().any(|m| m.skinned())
}

pub fn counts(doc: &Document) -> Vec<usize> {
    doc.meshes.iter().map(|m| m.positions.len()).collect()
}

pub fn joint_weights(doc: &Document, joint: i32) -> Result<Vec<u8>, String> {
    let count = doc.skeleton.as_ref().map_or(0, |s| s.joints.len());
    if joint < -1 || joint >= count as i32 {
        return Err(format!("joint {joint} does not exist"));
    }
    let total: usize = doc.meshes.iter().map(|m| m.positions.len()).sum();
    let mut out = Vec::with_capacity(total * 4);
    for mesh in &doc.meshes {
        for v in 0..mesh.positions.len() {
            let x = if !mesh.skinned() {
                if joint < 0 { -1.0 } else { 0.0 }
            } else if joint < 0 {
                read(mesh, v).first().map_or(-1.0, |e| e.0 as f32)
            } else {
                channel(&read(mesh, v), joint as u16)
            };
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    Ok(out)
}
