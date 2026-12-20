use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use frg_core::Document;

use crate::infl::{channel, finalize, read, set_joint, Fill, Infl, Norm};
use crate::ops::{bad, check_joint, close, fail, prepare, skinned, store, Ctx, Fail, Stats};
use crate::topo::{diagonal, Topo};

pub struct Pick {
    pub mesh: Option<usize>,
    pub vertices: Option<Vec<u32>>,
}

type Picked = Vec<(usize, Vec<u32>)>;

fn context(doc: &Document, respect_locks: bool) -> Result<Ctx, Fail> {
    let mut ctx = prepare(doc)?;
    if !respect_locks {
        ctx.locked.iter_mut().for_each(|l| *l = false);
    }
    Ok(ctx)
}

fn resolve(doc: &Document, pick: &Pick) -> Result<Picked, Fail> {
    let meshes: Vec<usize> = match pick.mesh {
        Some(m) if doc.meshes.get(m).is_some_and(|x| x.skinned()) => vec![m],
        Some(m) => return Err(bad(format!("mesh {m} is not a skinned mesh"))),
        None if pick.vertices.is_some() => return Err(bad("mesh is required when vertices are given")),
        None => skinned(doc),
    };
    let mut out = Vec::new();
    for mi in meshes {
        let n = doc.meshes[mi].positions.len();
        let list = match &pick.vertices {
            None => (0..n as u32).collect(),
            Some(vs) => {
                if let Some(v) = vs.iter().find(|v| **v as usize >= n) {
                    return Err(bad(format!("vertex {v} is outside mesh {mi}")));
                }
                let topo = Topo::build(&doc.meshes[mi]);
                let mut all: Vec<u32> = vs.iter().flat_map(|v| topo.members(*v)).collect();
                all.sort_unstable();
                all.dedup();
                all
            }
        };
        out.push((mi, list));
    }
    Ok(out)
}

fn same(a: &Infl, b: &Infl) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.0 == y.0 && (x.1 - y.1).abs() < 1e-7)
}

fn held(row: &Infl, locked: &[bool]) -> f64 {
    row.iter().filter(|e| crate::infl::is_locked(locked, e.0)).map(|e| e.1 as f64).sum()
}

fn settle(old: &Infl, joint: u16, want: f32, ctx: &Ctx) -> Infl {
    let row = set_joint(old, joint, want, &ctx.locked, Norm::Interactive);
    let w = channel(old, joint);
    if (channel(&row, joint) - want).abs() <= 1e-4 || want >= w {
        return row;
    }
    let free_others: f32 = old.iter().filter(|e| e.0 != joint && !crate::infl::is_locked(&ctx.locked, e.0)).map(|e| e.1).sum();
    let Some(parent) = ctx.parents.get(joint as usize).copied().flatten().filter(|p| !ctx.locked[*p]) else { return row };
    if free_others > 1e-6 {
        return row;
    }
    let mut out: Infl = old.iter().filter(|e| e.0 != joint && e.0 as usize != parent).copied().collect();
    out.push((joint, want));
    out.push((parent as u16, channel(old, parent as u16) + (w - want)));
    out
}

fn apply(doc: &mut Document, ctx: &Ctx, picked: &Picked, mut f: impl FnMut(usize, u32, &Infl) -> Option<Infl>) -> Stats {
    let mut stats = Stats::default();
    for (mi, list) in picked {
        for v in list {
            let old = read(&doc.meshes[*mi], *v as usize);
            if old.is_empty() {
                stats.unweighted += 1;
            }
            if held(&old, &ctx.locked) >= 1.0 - 1e-6 {
                stats.skipped += 1;
                continue;
            }
            let Some(new) = f(*mi, *v, &old) else { continue };
            let new = finalize(&old, new, &ctx.locked, Fill::Proportional);
            if same(&old, &new) {
                continue;
            }
            if store(doc, *mi, *v as usize, &old, &new) {
                stats.changed += 1;
            }
        }
    }
    close(doc, &stats);
    stats
}

fn average(rows: &[&Infl]) -> Infl {
    let mut acc: HashMap<u16, f64> = HashMap::new();
    for r in rows {
        for e in r.iter() {
            *acc.entry(e.0).or_insert(0.0) += e.1 as f64;
        }
    }
    let k = 1.0 / rows.len().max(1) as f64;
    let mut out: Infl = acc.into_iter().map(|(j, w)| (j, (w * k) as f32)).collect();
    out.sort_by_key(|e| e.0);
    out
}

fn within(topo: &Topo, start: u32, rings: usize) -> Vec<u32> {
    let mut seen: HashSet<u32> = HashSet::new();
    seen.insert(start);
    let mut front = vec![start];
    let mut out = Vec::new();
    for _ in 0..rings {
        let mut next = Vec::new();
        for r in &front {
            for q in &topo.nbr[*r as usize] {
                if seen.insert(*q) {
                    next.push(*q);
                    out.push(*q);
                }
            }
        }
        front = next;
    }
    out
}

pub fn hammer(doc: &mut Document, pick: &Pick, rings: usize, iterations: usize, respect_locks: bool) -> Result<Stats, Fail> {
    let ctx = context(doc, respect_locks)?;
    if !(1..=8).contains(&rings) || !(1..=50).contains(&iterations) {
        return Err(bad("rings must be 1 to 8 and iterations 1 to 50"));
    }
    let picked = resolve(doc, pick)?;
    let mut plan: HashMap<(usize, u32), Infl> = HashMap::new();
    let mut isolated = 0usize;
    for (mi, list) in &picked {
        let mesh = &doc.meshes[*mi];
        let topo = Topo::build(mesh);
        let n = mesh.positions.len();
        let mut selected = vec![false; n];
        for v in list {
            selected[topo.rep[*v as usize] as usize] = true;
        }
        let reps: Vec<u32> = (0..n as u32).filter(|v| topo.rep[*v as usize] == *v && selected[*v as usize]).collect();
        let mut rows: Vec<Infl> = vec![Vec::new(); n];
        let mut known = vec![false; n];
        for v in 0..n {
            if topo.rep[v] as usize == v {
                rows[v] = read(mesh, v);
                known[v] = !selected[v];
            }
        }
        let mut pending = reps.clone();
        while !pending.is_empty() {
            let mut batch: Vec<(u32, Infl)> = Vec::new();
            let mut rest = Vec::new();
            for r in &pending {
                let donors: Vec<&Infl> = within(&topo, *r, rings).into_iter().filter(|q| known[*q as usize]).map(|q| &rows[q as usize]).collect();
                if donors.is_empty() {
                    rest.push(*r);
                } else {
                    batch.push((*r, average(&donors)));
                }
            }
            if batch.is_empty() {
                isolated += rest.len();
                break;
            }
            for (r, row) in batch {
                rows[r as usize] = row;
                known[r as usize] = true;
            }
            pending = rest;
        }
        let stuck: HashSet<u32> = pending.iter().copied().collect();
        for _ in 1..iterations {
            let mut next: Vec<(u32, Infl)> = Vec::new();
            for r in &reps {
                if stuck.contains(r) {
                    continue;
                }
                let donors: Vec<&Infl> = topo.nbr[*r as usize].iter().map(|q| &rows[*q as usize]).collect();
                if !donors.is_empty() {
                    next.push((*r, average(&donors)));
                }
            }
            for (r, row) in next {
                rows[r as usize] = row;
            }
        }
        for v in list {
            let r = topo.rep[*v as usize];
            if !selected[r as usize] || stuck.contains(&r) {
                continue;
            }
            plan.insert((*mi, *v), rows[r as usize].clone());
        }
    }
    let mut stats = apply(doc, &ctx, &picked, |mi, v, _| plan.remove(&(mi, v)));
    stats.unmatched = isolated;
    Ok(stats)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Proportional,
    Equal,
}

impl Split {
    pub fn parse(text: &str) -> Option<Split> {
        match text {
            "proportional_to_existing_else_equal" | "proportional" => Some(Split::Proportional),
            "equal" => Some(Split::Equal),
            _ => None,
        }
    }
}

pub fn move_weights(doc: &mut Document, pick: &Pick, source: usize, targets: &[usize], amount: f32, split: Split, respect_locks: bool) -> Result<Stats, Fail> {
    let ctx = context(doc, respect_locks)?;
    check_joint(&ctx, source)?;
    if targets.is_empty() {
        return Err(bad("targets must name at least one joint"));
    }
    if let Some(t) = targets.iter().find(|t| **t >= ctx.joints) {
        return Err(bad(format!("joint {t} does not exist")));
    }
    if targets.contains(&source) {
        return Err(bad("the source joint cannot also be a target"));
    }
    if !(0.0..=1.0).contains(&amount) {
        return Err(bad("amount must be between 0 and 1"));
    }
    let usable: Vec<u16> = targets.iter().filter(|t| !ctx.locked[**t]).map(|t| *t as u16).collect();
    let picked = resolve(doc, pick)?;
    let src = source as u16;
    let blocked = Cell::new(0usize);
    let mut stats = apply(doc, &ctx, &picked, |_, _, old| {
        let s = channel(old, src);
        if s <= 0.0 {
            return None;
        }
        if usable.is_empty() {
            blocked.set(blocked.get() + 1);
            return None;
        }
        let moved = s * amount;
        let existing: f32 = usable.iter().map(|t| channel(old, *t)).sum();
        let mut row: Infl = old.iter().filter(|e| e.0 != src).copied().collect();
        row.push((src, s - moved));
        for t in &usable {
            let share = if split == Split::Proportional && existing > 0.0 { channel(old, *t) / existing } else { 1.0 / usable.len() as f32 };
            match row.iter_mut().find(|e| e.0 == *t) {
                Some(e) => e.1 += moved * share,
                None => row.push((*t, moved * share)),
            }
        }
        Some(row)
    });
    stats.blocked = blocked.get();
    Ok(stats)
}

#[derive(Debug, Clone)]
pub struct ClipRow {
    pub vertex: u32,
    pub position: [f32; 3],
    pub weights: Vec<(String, f32)>,
}

#[derive(Debug, Clone, Default)]
pub struct Clip {
    pub mesh: usize,
    pub rows: Vec<ClipRow>,
    pub ancestors: HashMap<String, Vec<String>>,
}

pub fn copy(doc: &Document, pick: &Pick) -> Result<Clip, Fail> {
    prepare(doc)?;
    let picked = resolve(doc, pick)?;
    let Some((mi, list)) = picked.first() else { return Err(bad("nothing to copy")) };
    if picked.len() > 1 {
        return Err(bad("copy works on one mesh at a time; give mesh"));
    }
    let skeleton = doc.skeleton.as_ref().ok_or_else(|| fail("no_skeleton", "build a skeleton first"))?;
    let mesh = &doc.meshes[*mi];
    let mut clip = Clip { mesh: *mi, ..Clip::default() };
    for v in list {
        let row = read(mesh, *v as usize);
        let weights: Vec<(String, f32)> = row.iter().filter_map(|e| skeleton.joints.get(e.0 as usize).map(|j| (j.name.clone(), e.1))).collect();
        for (name, _) in &weights {
            if clip.ancestors.contains_key(name) {
                continue;
            }
            let Some(start) = skeleton.joints.iter().position(|j| &j.name == name) else { continue };
            let mut chain = Vec::new();
            let mut at = skeleton.joints[start].parent;
            while let Some(p) = at {
                if chain.len() > skeleton.joints.len() {
                    break;
                }
                chain.push(skeleton.joints[p].name.clone());
                at = skeleton.joints[p].parent;
            }
            clip.ancestors.insert(name.clone(), chain);
        }
        clip.rows.push(ClipRow { vertex: *v, position: mesh.positions[*v as usize], weights });
    }
    if clip.rows.is_empty() {
        return Err(bad("nothing to copy"));
    }
    Ok(clip)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteMode {
    SingleToAll,
    ByIndex,
    ByPosition,
}

impl PasteMode {
    pub fn parse(text: &str) -> Option<PasteMode> {
        match text {
            "single_to_all" => Some(PasteMode::SingleToAll),
            "by_index" => Some(PasteMode::ByIndex),
            "by_position" => Some(PasteMode::ByPosition),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Error,
    Drop,
    Fold,
}

impl Missing {
    pub fn parse(text: &str) -> Option<Missing> {
        match text {
            "error" => Some(Missing::Error),
            "drop_renormalize" => Some(Missing::Drop),
            "fold" => Some(Missing::Fold),
            _ => None,
        }
    }
}

pub struct PasteOpts {
    pub mode: PasteMode,
    pub row: usize,
    pub tolerance: f32,
    pub missing: Missing,
    pub respect_locks: bool,
}

fn cell_key(p: [f32; 3], cell: f32) -> [i64; 3] {
    [(p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64, (p[2] / cell).floor() as i64]
}

pub fn paste(doc: &mut Document, clip: &Clip, pick: &Pick, opts: &PasteOpts) -> Result<Stats, Fail> {
    let ctx = context(doc, opts.respect_locks)?;
    let picked = resolve(doc, pick)?;
    let skeleton = doc.skeleton.as_ref().ok_or_else(|| fail("no_skeleton", "build a skeleton first"))?;
    let by_name: HashMap<String, u16> = skeleton.joints.iter().enumerate().rev().map(|(i, j)| (j.name.clone(), i as u16)).collect();
    let resolve_name = |name: &str| -> Option<u16> {
        if let Some(j) = by_name.get(name) {
            return Some(*j);
        }
        if opts.missing == Missing::Fold {
            return clip.ancestors.get(name).and_then(|chain| chain.iter().find_map(|a| by_name.get(a.as_str()).copied()));
        }
        None
    };
    let to_row = |row: &ClipRow| -> Infl {
        let mut out: Infl = Vec::new();
        for (name, w) in &row.weights {
            let Some(j) = resolve_name(name) else { continue };
            match out.iter_mut().find(|e| e.0 == j) {
                Some(e) => e.1 += *w,
                None => out.push((j, *w)),
            }
        }
        out
    };
    let used: Vec<&ClipRow> = match opts.mode {
        PasteMode::SingleToAll => vec![clip.rows.get(opts.row).ok_or_else(|| bad(format!("row {} is outside the {} copied rows", opts.row, clip.rows.len())))?],
        _ => clip.rows.iter().collect(),
    };
    let mut missing: Vec<String> = Vec::new();
    for r in &used {
        for (name, _) in &r.weights {
            if !by_name.contains_key(name.as_str()) && !missing.contains(name) {
                missing.push(name.clone());
            }
        }
    }
    if !missing.is_empty() && opts.missing == Missing::Error {
        return Err(fail("missing_influence", format!("the target skeleton has no joint named {}", missing.join(", "))));
    }
    let by_vertex: HashMap<u32, &ClipRow> = clip.rows.iter().map(|r| (r.vertex, r)).collect();
    let reach = {
        let mesh_diag = picked.first().map_or(0.0, |(mi, _)| diagonal(&doc.meshes[*mi].positions));
        (opts.tolerance * mesh_diag).max(1e-9)
    };
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    if opts.mode == PasteMode::ByPosition {
        for (i, r) in clip.rows.iter().enumerate() {
            grid.entry(cell_key(r.position, reach)).or_default().push(i);
        }
    }
    let positions: Vec<Vec<[f32; 3]>> = picked.iter().map(|(mi, _)| doc.meshes[*mi].positions.clone()).collect();
    let slot: HashMap<usize, usize> = picked.iter().enumerate().map(|(i, (mi, _))| (*mi, i)).collect();
    let unmatched = Cell::new(0usize);
    let mut stats = apply(doc, &ctx, &picked, |mi, v, _| {
        let source: Option<&ClipRow> = match opts.mode {
            PasteMode::SingleToAll => Some(used[0]),
            PasteMode::ByIndex => by_vertex.get(&v).copied(),
            PasteMode::ByPosition => {
                let p = positions[slot[&mi]][v as usize];
                let k = cell_key(p, reach);
                let mut best: Option<(f32, usize)> = None;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else { continue };
                            for i in list {
                                let q = clip.rows[*i].position;
                                let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
                                if d <= reach && best.is_none_or(|b| d < b.0) {
                                    best = Some((d, *i));
                                }
                            }
                        }
                    }
                }
                best.map(|b| &clip.rows[b.1])
            }
        };
        match source {
            Some(r) => Some(to_row(r)),
            None => {
                unmatched.set(unmatched.get() + 1);
                None
            }
        }
    });
    stats.unmatched = unmatched.get();
    Ok(stats)
}

pub struct Gradient {
    pub joint: usize,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub radial: bool,
    pub value: f32,
    pub strength: f32,
    pub view: Option<[f32; 16]>,
}

fn project(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    let x = m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12];
    let y = m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13];
    let w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
    let w = if w.abs() < 1e-12 { 1e-12 } else { w };
    [x / w, y / w, 0.0]
}

pub fn gradient(doc: &mut Document, pick: &Pick, g: &Gradient, respect_locks: bool) -> Result<Stats, Fail> {
    let ctx = context(doc, respect_locks)?;
    check_joint(&ctx, g.joint)?;
    if !(0.0..=1.0).contains(&g.value) || !(0.0..=1.0).contains(&g.strength) {
        return Err(bad("value and strength must be between 0 and 1"));
    }
    let picked = resolve(doc, pick)?;
    let ab = [g.b[0] - g.a[0], g.b[1] - g.a[1], if g.view.is_some() { 0.0 } else { g.b[2] - g.a[2] }];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if len2 < 1e-16 {
        return Err(bad("point_a and point_b must differ"));
    }
    let positions: HashMap<usize, Vec<[f32; 3]>> = picked.iter().map(|(mi, _)| (*mi, doc.meshes[*mi].positions.clone())).collect();
    let j = g.joint as u16;
    let blocked = Cell::new(0usize);
    let mut stats = apply(doc, &ctx, &picked, |mi, v, old| {
        let raw = positions[&mi][v as usize];
        let p = match &g.view {
            Some(m) => project(m, raw),
            None => raw,
        };
        let d = [p[0] - g.a[0], p[1] - g.a[1], if g.view.is_some() { 0.0 } else { p[2] - g.a[2] }];
        let t = if g.radial { ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) / len2).sqrt() } else { (d[0] * ab[0] + d[1] * ab[1] + d[2] * ab[2]) / len2 };
        let t = t.clamp(0.0, 1.0);
        let w = channel(old, j);
        let target = g.value * (1.0 - t);
        let want = (w + g.strength * (target - w)).clamp(0.0, 1.0);
        if (want - w).abs() < 1e-7 {
            return None;
        }
        let row = settle(old, j, want, &ctx);
        if (channel(&row, j) - want).abs() > 1e-4 {
            blocked.set(blocked.get() + 1);
        }
        Some(row)
    });
    stats.blocked = blocked.get();
    Ok(stats)
}

pub fn invert(doc: &mut Document, pick: &Pick, joint: usize, add_weights: bool, respect_locks: bool) -> Result<Stats, Fail> {
    let ctx = context(doc, respect_locks)?;
    check_joint(&ctx, joint)?;
    let picked = resolve(doc, pick)?;
    let j = joint as u16;
    let blocked = Cell::new(0usize);
    let mut stats = apply(doc, &ctx, &picked, |_, _, old| {
        let w = channel(old, j);
        if w <= 0.0 && !add_weights {
            return None;
        }
        let want = 1.0 - w;
        let row = settle(old, j, want, &ctx);
        if (channel(&row, j) - want).abs() > 1e-4 {
            blocked.set(blocked.get() + 1);
        }
        Some(row)
    });
    stats.blocked = blocked.get();
    Ok(stats)
}

pub fn levels(doc: &mut Document, pick: &Pick, joint: usize, offset: f32, gain: f32, respect_locks: bool) -> Result<Stats, Fail> {
    let ctx = context(doc, respect_locks)?;
    check_joint(&ctx, joint)?;
    if !(-1.0..=1.0).contains(&offset) || !(0.0..=16.0).contains(&gain) {
        return Err(bad("offset must be between -1 and 1 and gain between 0 and 16"));
    }
    let picked = resolve(doc, pick)?;
    let j = joint as u16;
    let blocked = Cell::new(0usize);
    let mut stats = apply(doc, &ctx, &picked, |_, _, old| {
        let w = channel(old, j);
        if w <= 0.0 {
            return None;
        }
        let want = (gain * w + offset).clamp(0.0, 1.0);
        if (want - w).abs() < 1e-7 {
            return None;
        }
        let row = settle(old, j, want, &ctx);
        if (channel(&row, j) - want).abs() > 1e-4 {
            blocked.set(blocked.get() + 1);
        }
        Some(row)
    });
    stats.blocked = blocked.get();
    Ok(stats)
}

pub fn quantize(doc: &mut Document, pick: &Pick, joint: Option<usize>, steps: usize, respect_locks: bool) -> Result<Stats, Fail> {
    let ctx = context(doc, respect_locks)?;
    if !(2..=100).contains(&steps) {
        return Err(bad("steps must be between 2 and 100"));
    }
    if let Some(j) = joint {
        check_joint(&ctx, j)?;
    }
    let picked = resolve(doc, pick)?;
    let s = steps as f32;
    let snap = |w: f32| (w * s).round() / s;
    let blocked = Cell::new(0usize);
    let mut stats = match joint {
        Some(joint) => {
            let j = joint as u16;
            apply(doc, &ctx, &picked, |_, _, old| {
                let w = channel(old, j);
                if w <= 0.0 {
                    return None;
                }
                let want = snap(w);
                if (want - w).abs() < 1e-7 {
                    return None;
                }
                let row = settle(old, j, want, &ctx);
                if (channel(&row, j) - want).abs() > 1e-4 {
                    blocked.set(blocked.get() + 1);
                }
                Some(row)
            })
        }
        None => apply(doc, &ctx, &picked, |_, _, old| {
            let mut row: Infl = old.iter().map(|e| if crate::infl::is_locked(&ctx.locked, e.0) { *e } else { (e.0, snap(e.1)) }).collect();
            if !row.iter().any(|e| e.1 > 0.0 && !crate::infl::is_locked(&ctx.locked, e.0)) {
                let top = old.iter().filter(|e| !crate::infl::is_locked(&ctx.locked, e.0)).max_by(|a, b| a.1.total_cmp(&b.1))?;
                row.retain(|e| e.0 != top.0);
                row.push(*top);
            }
            Some(row)
        }),
    };
    stats.blocked = blocked.get();
    let mut worst = 0f32;
    for (mi, list) in &picked {
        for v in list {
            for e in read(&doc.meshes[*mi], *v as usize) {
                if !crate::infl::is_locked(&ctx.locked, e.0) {
                    worst = worst.max((e.1 - snap(e.1)).abs());
                }
            }
        }
    }
    stats.deviation = Some(worst);
    Ok(stats)
}
