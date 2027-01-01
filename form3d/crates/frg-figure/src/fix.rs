use glam::Vec3;

use crate::decimate::reduce;
use crate::health::{crack_pairs, grouped, inverted, many, part_of, same_points, skin_meshes, skin_of, solid, Cover, GAME_TRIANGLES, HIDDEN_TRIANGLES};
use crate::joints::match_joints;
use crate::parts::{guess_parts, Guess, Part};
use crate::region::Frame;
use crate::topo::{self, QuickMap};
use crate::{FigMesh, Figure};

pub fn fix(figure: &mut Figure, finding: &str) -> Result<String, String> {
    let (kind, mesh) = match finding.split_once('@') {
        Some((k, m)) => (k, Some(m.parse::<usize>().ok().filter(|m| *m < figure.meshes.len()).ok_or("That part is no longer there.")?)),
        None => (finding, None),
    };
    if kind == "triangles" {
        return lighten(figure, GAME_TRIANGLES);
    }
    let Some(i) = mesh else { return Err("This cannot be fixed here.".into()) };
    let name = figure.meshes[i].name.clone();
    let done = match kind {
        "weld" => {
            let n = weld(&mut figure.meshes[i]);
            format!("{} joined.", many(n, "double point was", "double points were"))
        }
        "degenerate" => {
            let m = &mut figure.meshes[i];
            let shell = topo::shell(&m.positions, &m.triangles);
            let mut drop = vec![false; m.triangles.len()];
            shell.thin.iter().chain(&shell.twins).for_each(|t| drop[*t as usize] = true);
            let n = drop.iter().filter(|d| **d).count();
            let mut k = 0;
            m.triangles.retain(|_| {
                k += 1;
                !drop[k - 1]
            });
            m.drop_loose();
            format!("{} taken out.", many(n, "empty triangle was", "empty triangles were"))
        }
        "cracks" => {
            let tall = figure.height();
            let m = &mut figure.meshes[i];
            let shell = topo::shell(&m.positions, &m.triangles);
            let mut at = vec![Vec3::ZERO; shell.weld.count];
            m.positions.iter().zip(&shell.weld.of).for_each(|(p, g)| at[*g as usize] = Vec3::from(*p));
            let pairs = crack_pairs(&shell, &at, tall);
            for (a, b) in &pairs {
                at[*a as usize] = at[*b as usize];
            }
            m.positions.iter_mut().zip(&shell.weld.of).for_each(|(p, g)| *p = at[*g as usize].to_array());
            format!("{} closed.", many(pairs.len(), "crack was", "cracks were"))
        }
        "flipped" => {
            let n = unflip(&mut figure.meshes[i]);
            format!("{} turned the right way.", many(n, "face was", "faces were"))
        }
        "normals" => {
            figure.meshes[i].compute_normals();
            "new shading directions were made.".into()
        }
        "weights" => {
            let n = weights(&mut figure.meshes[i])?;
            format!("the joint weights of {} now add up to one.", many(n, "point", "points"))
        }
        "hidden" => {
            let before = figure.meshes[i].triangles.len();
            let after = reduce(&mut figure.meshes[i], HIDDEN_TRIANGLES);
            format!("went from {} to {} triangles. Nothing was cut out of it.", grouped(before), grouped(after))
        }
        "hidden-skin" => {
            let n = trim_hidden(figure, i, &guess_parts(figure))?;
            format!("{} always under clothes left out.", many(n, "triangle of skin was", "triangles of skin were"))
        }
        "under-skin" => {
            let n = lift(figure, i)?;
            format!("{} lifted just above the skin.", many(n, "point was", "points were"))
        }
        _ => return Err("This cannot be fixed by itself yet.".into()),
    };
    Ok(format!("{name}: {done}"))
}

fn weld(m: &mut FigMesh) -> usize {
    let to = same_points(m);
    let n = to.iter().enumerate().filter(|(i, t)| **t as usize != *i).count();
    for t in &mut m.triangles {
        *t = t.map(|v| to[v as usize]);
    }
    m.drop_loose();
    n
}

fn unflip(m: &mut FigMesh) -> usize {
    let shell = topo::shell(&m.positions, &m.triangles);
    let mut by_edge: QuickMap<u64, Vec<(u32, bool)>> = QuickMap::default();
    let code = |a: u32, b: u32| (a.min(b) as u64) << 32 | a.max(b) as u64;
    for (i, t) in m.triangles.iter().enumerate() {
        if shell.piece[i] == u32::MAX {
            continue;
        }
        let g = t.map(|v| shell.weld.of[v as usize]);
        for k in 0..3 {
            let (a, b) = (g[k], g[(k + 1) % 3]);
            by_edge.entry(code(a, b)).or_default().push((i as u32, a < b));
        }
    }
    let mut state: Vec<Option<bool>> = vec![None; m.triangles.len()];
    for start in 0..m.triangles.len() {
        if state[start].is_some() || shell.piece[start] == u32::MAX {
            continue;
        }
        let mut patch = vec![start];
        state[start] = Some(false);
        let mut k = 0;
        while k < patch.len() {
            let i = patch[k];
            k += 1;
            let me = state[i].unwrap_or(false);
            let g = m.triangles[i].map(|v| shell.weld.of[v as usize]);
            for e in 0..3 {
                let (a, b) = (g[e], g[(e + 1) % 3]);
                let list = &by_edge[&code(a, b)];
                if list.len() != 2 {
                    continue;
                }
                for (other, way) in list {
                    if state[*other as usize].is_none() {
                        state[*other as usize] = Some(if *way == (a < b) { !me } else { me });
                        patch.push(*other as usize);
                    }
                }
            }
        }
        let turned: f64 = patch.iter().map(|i| area(m, *i) * if state[*i] == Some(true) { 1.0 } else { -1.0 }).sum();
        if turned > 0.0 {
            patch.iter().for_each(|i| state[*i] = state[*i].map(|s| !s));
        }
    }
    let mut n = 0;
    let mut facing = vec![0i32; m.positions.len()];
    for (t, s) in m.triangles.iter_mut().zip(&state) {
        let flip = *s == Some(true);
        t.iter().for_each(|v| facing[*v as usize] += if flip { -1 } else { 1 });
        if flip {
            t.swap(1, 2);
            n += 1;
        }
    }
    let shell = topo::shell(&m.positions, &m.triangles);
    let mut at = vec![Vec3::ZERO; shell.weld.count];
    m.positions.iter().zip(&shell.weld.of).for_each(|(p, g)| at[*g as usize] = Vec3::from(*p));
    let bad = inverted(&shell, &at, &m.triangles);
    if !bad.is_empty() {
        for (i, t) in m.triangles.iter_mut().enumerate() {
            if bad.contains(&shell.piece[i]) {
                t.swap(1, 2);
                t.iter().for_each(|v| facing[*v as usize] = -1);
                n += 1;
            }
        }
    }
    if m.normals.len() == m.positions.len() {
        let old = std::mem::take(&mut m.normals);
        m.compute_normals();
        for (v, o) in old.iter().enumerate() {
            let agrees = Vec3::from(*o).dot(Vec3::from(m.normals[v])) > 0.0;
            if agrees && facing[v] > 0 {
                m.normals[v] = *o;
            }
        }
    }
    n
}

fn area(m: &FigMesh, t: usize) -> f64 {
    let [a, b, c] = m.triangles[t].map(|v| Vec3::from(m.positions[v as usize]));
    (b - a).cross(c - a).length() as f64
}

fn weights(m: &mut FigMesh) -> Result<usize, String> {
    if m.weights.is_empty() {
        return Err("This part is not held by any joint.".into());
    }
    let sums: Vec<f32> = (0..m.positions.len()).map(|v| m.influences(v).map(|w| w.1).sum()).collect();
    let good: Vec<usize> = (0..sums.len()).filter(|v| sums[*v] >= 1e-4).collect();
    if good.is_empty() {
        return Err("No point of this part is held by a joint, so there is nothing to go by.".into());
    }
    let mut n = 0;
    for v in 0..sums.len() {
        if sums[v] < 1e-4 {
            let p = Vec3::from(m.positions[v]);
            let step = (good.len() / 20_000).max(1);
            let near = good.iter().step_by(step).copied().min_by(|a, b| (Vec3::from(m.positions[*a]) - p).length_squared().total_cmp(&(Vec3::from(m.positions[*b]) - p).length_squared()));
            let Some(k) = near else { continue };
            (m.joints[v], m.weights[v]) = (m.joints[k], m.weights[k].map(|w| w / sums[k]));
            if let Some((j, w)) = &mut m.more {
                (j[v], w[v]) = (j[k], w[k].map(|x| x / sums[k]));
            }
            n += 1;
        } else if (sums[v] - 1.0).abs() > 1e-4 {
            m.weights[v] = m.weights[v].map(|w| w / sums[v]);
            if let Some((_, w)) = &mut m.more {
                w[v] = w[v].map(|x| x / sums[v]);
            }
            n += usize::from((sums[v] - 1.0).abs() > 0.01);
        }
    }
    Ok(n)
}

pub fn trim_hidden(figure: &mut Figure, mesh: usize, parts: &[Guess]) -> Result<usize, String> {
    if !matches!(part_of(parts, mesh), Part::Body | Part::Head) {
        return Err("Only skin is ever left out. Clothes stay whole.".into());
    }
    let cover = Cover::of(figure, parts);
    let tall = Frame::of(figure, &match_joints(figure)).tall;
    let m = &mut figure.meshes[mesh];
    if m.normals.len() != m.positions.len() {
        m.compute_normals();
    }
    let weld = topo::weld(&m.positions);
    let mut hidden = vec![true; weld.count];
    let mut at = vec![Vec3::ZERO; weld.count];
    for (v, g) in weld.of.iter().enumerate() {
        at[*g as usize] = Vec3::from(m.positions[v]);
        if hidden[*g as usize] {
            hidden[*g as usize] = cover.hides(mesh, at[*g as usize], Vec3::from(m.normals[v]), tall, false);
        }
    }
    let margin = 0.018 * tall;
    let mut links: Vec<Vec<u32>> = vec![Vec::new(); weld.count];
    for t in &m.triangles {
        let g = t.map(|v| weld.of[v as usize]);
        for k in 0..3 {
            links[g[k] as usize].push(g[(k + 1) % 3]);
            links[g[(k + 1) % 3] as usize].push(g[k]);
        }
    }
    let mut far = vec![f32::INFINITY; weld.count];
    let mut heap = std::collections::BinaryHeap::new();
    for g in 0..weld.count {
        if !hidden[g] {
            far[g] = 0.0;
            heap.push((std::cmp::Reverse(0u32), g as u32));
        }
    }
    while let Some((std::cmp::Reverse(d), g)) = heap.pop() {
        let d = d as f32 * 1e-6;
        if d > far[g as usize] + 2e-6 {
            continue;
        }
        for o in &links[g as usize] {
            let next = d + (at[*o as usize] - at[g as usize]).length();
            if next < margin && next + 1e-6 < far[*o as usize] {
                far[*o as usize] = next;
                heap.push((std::cmp::Reverse((next * 1e6) as u32), *o));
            }
        }
    }
    let before = m.triangles.len();
    let gone = |v: u32| far[weld.of[v as usize] as usize].is_infinite();
    let keep: Vec<[u32; 3]> = m.triangles.iter().copied().filter(|t| !t.iter().all(|v| gone(*v))).collect();
    if keep.len() * 20 < before {
        return Err("Nearly all of the skin would go, so nothing was changed.".into());
    }
    m.triangles = keep;
    m.trimmed = true;
    m.drop_loose();
    Ok(before - m.triangles.len())
}

fn lift(figure: &mut Figure, mesh: usize) -> Result<usize, String> {
    let parts = guess_parts(figure);
    let skin = skin_of(figure, &parts).ok_or("No body was found, so there is nothing to lift it from.")?;
    let tall = Frame::of(figure, &match_joints(figure)).tall;
    let m = &mut figure.meshes[mesh];
    let gap = 0.0006 * tall;
    let weld = topo::weld(&m.positions);
    let mut at = vec![Vec3::ZERO; weld.count];
    m.positions.iter().zip(&weld.of).for_each(|(p, g)| at[*g as usize] = Vec3::from(*p));
    let mut links: Vec<Vec<u32>> = vec![Vec::new(); weld.count];
    for t in &m.triangles {
        let g = t.map(|v| weld.of[v as usize]);
        for k in 0..3 {
            links[g[k] as usize].push(g[(k + 1) % 3]);
        }
    }
    let mut n = 0;
    for round in 0..3 {
        let mut push = vec![Vec3::ZERO; weld.count];
        for (g, p) in at.iter().enumerate() {
            if let Some((d, to, out)) = skin.depth(*p, 0.02 * tall).filter(|d| d.0 > 0.0) {
                push[g] = to + out * gap - *p;
                n += usize::from(round == 0 && d > 0.0006 * tall);
            }
        }
        for _ in 0..6 {
            let old = push.clone();
            for (g, l) in links.iter().enumerate().filter(|l| !l.1.is_empty()) {
                let mean = l.iter().map(|o| old[*o as usize]).sum::<Vec3>() / l.len() as f32;
                if mean.length_squared() > push[g].length_squared() {
                    push[g] = mean;
                }
            }
        }
        at.iter_mut().zip(&push).for_each(|(p, d)| *p += *d);
    }
    m.positions.iter_mut().zip(&weld.of).for_each(|(p, g)| *p = at[*g as usize].to_array());
    Ok(n)
}

fn lighten(figure: &mut Figure, budget: usize) -> Result<String, String> {
    let before = figure.triangles();
    if before <= budget {
        return Err("It is light enough already.".into());
    }
    let parts = guess_parts(figure);
    let cover = Cover::of(figure, &parts);
    let tall = figure.height();
    let skins = skin_meshes(figure, &parts);
    let share: Vec<f64> = (0..figure.meshes.len())
        .map(|i| {
            let m = &figure.meshes[i];
            let size = m.centre_and_size().map_or(0.0, |c| Vec3::from(c.1).length() as f64);
            let part = match part_of(&parts, i) {
                Part::Body | Part::Head => 3.0,
                Part::Hair => 1.3,
                Part::Eye => 0.5,
                Part::Teeth | Part::Tongue => 0.4,
                _ => 1.0,
            };
            let worn = part_of(&parts, i) == Part::Garment && !skins.is_empty() && solid(figure, i);
            let under = worn && m.normals.len() == m.positions.len() && {
                let step = (m.positions.len() / 300).max(1);
                let list: Vec<usize> = (0..m.positions.len()).step_by(step).collect();
                list.iter().filter(|v| cover.hides(i, Vec3::from(m.positions[**v]), Vec3::from(m.normals[**v]), tall, true)).count() * 3 > list.len()
            };
            part * size.sqrt() * (m.triangles.len() as f64).sqrt() * if under { 0.15 } else { 1.0 }
        })
        .collect();
    let counts: Vec<usize> = figure.meshes.iter().map(|m| m.triangles.len()).collect();
    let mut target = counts.clone();
    let (mut low, mut high) = (0.0f64, 1e7f64);
    for _ in 0..80 {
        let k = (low + high) * 0.5;
        let sum: usize = counts.iter().zip(&share).map(|(c, s)| (*c).min((k * s) as usize)).sum();
        if sum > budget {
            high = k;
        } else {
            low = k;
        }
    }
    for (t, (c, s)) in target.iter_mut().zip(counts.iter().zip(&share)) {
        *t = (*c).min((low * s) as usize);
    }
    for (m, t) in figure.meshes.iter_mut().zip(&target) {
        reduce(m, (*t).max(12));
    }
    Ok(format!("Went from {} to {} triangles.", grouped(before), grouped(figure.triangles())))
}
