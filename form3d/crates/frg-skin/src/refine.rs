use glam::Vec3;

use crate::comp::Comp;
use crate::skel::{Seg, Skel};
use crate::voxel::{self, Params, Sparse};

fn root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn above(parent: &[Option<usize>], mut j: usize, anc: usize) -> bool {
    let mut guard = 0;
    while let Some(p) = parent[j] {
        if p == anc {
            return true;
        }
        j = p;
        guard += 1;
        if guard > parent.len() {
            break;
        }
    }
    false
}

fn related(parent: &[Option<usize>], a: usize, b: usize) -> bool {
    a == b || above(parent, a, b) || above(parent, b, a)
}

fn common_ancestor(parent: &[Option<usize>], a: usize, b: usize) -> Option<usize> {
    let mut up = vec![a];
    let mut at = a;
    while let Some(p) = parent[at] {
        up.push(p);
        at = p;
        if up.len() > parent.len() {
            break;
        }
    }
    let mut at = Some(b);
    let mut guard = 0;
    while let Some(x) = at {
        if up.contains(&x) {
            return Some(x);
        }
        at = parent[x];
        guard += 1;
        if guard > parent.len() {
            break;
        }
    }
    None
}

pub fn bridge(adj: &crate::comp::Csr, parent: &[Option<usize>], w: &mut [Sparse], rounds: usize, share: f32) {
    for _ in 0..rounds {
        let dom: Vec<usize> = w.iter().map(|s| s.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |e| e.0 as usize)).collect();
        let mut pick: Vec<(usize, usize)> = Vec::new();
        for v in 0..w.len() {
            if let Some(n) = adj.of(v).iter().find(|n| !related(parent, dom[v], dom[**n as usize])) {
                if let Some(l) = common_ancestor(parent, dom[v], dom[*n as usize]) {
                    pick.push((v, l));
                }
            }
        }
        for (v, l) in pick {
            let s = &mut w[v];
            s.iter_mut().for_each(|e| e.1 *= 1.0 - share);
            match s.iter_mut().find(|e| e.0 as usize == l) {
                Some(e) => e.1 += share,
                None => s.push((l as u16, share)),
            }
        }
    }
}

pub fn chain_only(parent: &[Option<usize>], w: &mut [Sparse]) {
    for s in w.iter_mut() {
        if s.len() < 2 {
            continue;
        }
        s.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut kept: Sparse = Vec::with_capacity(s.len());
        for e in s.iter() {
            if kept.iter().all(|k| related(parent, k.0 as usize, e.0 as usize)) {
                kept.push(*e);
            }
        }
        let total: f32 = kept.iter().map(|e| e.1).sum();
        *s = kept.into_iter().map(|e| (e.0, e.1 / total)).collect();
    }
}

#[allow(clippy::needless_range_loop)]
pub fn fine_clusters(c: &Comp, skel: &Skel, h: f32, res: usize, params: &Params, w: &mut [Sparse]) {
    let fine_len = 14.0 * h;
    let n = skel.names.len();
    let mut fine = vec![false; n];
    let mut has = vec![false; n];
    for s in &skel.segs {
        has[s.joint as usize] = true;
    }
    for j in 0..n {
        fine[j] = has[j] && skel.segs.iter().filter(|s| s.joint as usize == j).all(|s| (s.b - s.a).length() < fine_len);
    }
    let mut link: Vec<usize> = (0..n).collect();
    for j in 0..n {
        if let (true, Some(p)) = (fine[j], skel.parent[j]) {
            if fine[p] {
                let (a, b) = (root(&mut link, j), root(&mut link, p));
                link[a] = b;
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); n];
    for j in 0..n {
        if fine[j] {
            let r = root(&mut link, j);
            groups[r].push(j);
        }
    }
    let margin = 3.0 * h;
    for group in groups.into_iter().filter(|g| g.len() >= 4) {
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for s in skel.segs.iter().filter(|s| group.contains(&(s.joint as usize))) {
            lo = lo.min(s.a.min(s.b));
            hi = hi.max(s.a.max(s.b));
        }
        let (lo, hi) = (lo - Vec3::splat(margin), hi + Vec3::splat(margin));
        let (wlo, whi) = (lo - Vec3::splat(2.0 * margin), hi + Vec3::splat(2.0 * margin));
        let inside = |p: Vec3, a: Vec3, b: Vec3| p.cmpge(a).all() && p.cmple(b).all();
        let members: Vec<usize> = (0..c.pos.len()).filter(|i| inside(c.pos[*i], lo, hi)).collect();
        if members.len() < 20 {
            continue;
        }
        let mut remap = vec![u32::MAX; c.pos.len()];
        let mut sub: Vec<Vec3> = Vec::new();
        let mut tris: Vec<[u32; 3]> = Vec::new();
        for t in &c.tris {
            if t.iter().any(|v| inside(c.pos[*v as usize], wlo, whi)) {
                let mut m = [0u32; 3];
                for k in 0..3 {
                    let v = t[k] as usize;
                    if remap[v] == u32::MAX {
                        remap[v] = sub.len() as u32;
                        sub.push(c.pos[v]);
                    }
                    m[k] = remap[v];
                }
                tris.push(m);
            }
        }
        for i in &members {
            if remap[*i] == u32::MAX {
                remap[*i] = sub.len() as u32;
                sub.push(c.pos[*i]);
            }
        }
        if tris.is_empty() {
            continue;
        }
        let segs: Vec<Seg> = skel
            .segs
            .iter()
            .filter(|s| {
                let (a, b) = (s.a.min(s.b), s.a.max(s.b));
                a.cmple(whi).all() && b.cmpge(wlo).all()
            })
            .copied()
            .collect();
        let (mut slo, mut shi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for p in &sub {
            slo = slo.min(*p);
            shi = shi.max(*p);
        }
        let hf = voxel::voxel_size(slo, shi, h / 3.0, res * 3);
        let fine_w = voxel::solve(&sub, &tris, &segs, hf, false, &skel.parent, params);
        for i in members {
            let s = &fine_w[remap[i] as usize];
            if s.is_empty() {
                continue;
            }
            let dominant = s.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |e| e.0 as usize);
            let kept: Sparse = s.iter().copied().filter(|e| related(&skel.parent, dominant, e.0 as usize)).collect();
            let total: f32 = kept.iter().map(|e| e.1).sum();
            w[i] = kept.into_iter().map(|e| (e.0, e.1 / total)).collect();
        }
    }
}
