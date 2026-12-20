use std::collections::HashMap;

use frg_analyze::Kind;
use frg_core::Document;
use glam::Vec3;

pub struct Csr {
    pub start: Vec<u32>,
    pub list: Vec<u32>,
}

impl Csr {
    pub fn of(&self, i: usize) -> &[u32] {
        &self.list[self.start[i] as usize..self.start[i + 1] as usize]
    }
}

pub struct Comp {
    pub mesh: usize,
    pub vertices: Vec<u32>,
    pub local: Vec<u32>,
    pub pos: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub nrm: Vec<Vec3>,
    pub adj: Csr,
    pub closed: bool,
    pub min: Vec3,
    pub max: Vec3,
    pub kind: Kind,
    pub label: String,
    pub orphan: bool,
}

fn find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        parent[x as usize] = parent[parent[x as usize] as usize];
        x = parent[x as usize];
    }
    x
}

fn label_of(doc: &Document, mi: usize) -> String {
    let mut label = doc.meshes[mi].name.to_lowercase();
    for node in doc.nodes.iter().filter(|n| n.meshes.contains(&mi)) {
        label.push(' ');
        label.push_str(&node.name.to_lowercase());
    }
    label
}

fn build_adj(n: usize, tris: &[[u32; 3]]) -> Csr {
    let mut deg = vec![0u32; n];
    let mut edges: Vec<(u32, u32)> = Vec::with_capacity(tris.len() * 3);
    for t in tris {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            edges.push(if a < b { (a, b) } else { (b, a) });
        }
    }
    edges.sort_unstable();
    edges.dedup();
    for (a, b) in &edges {
        deg[*a as usize] += 1;
        deg[*b as usize] += 1;
    }
    let mut start = vec![0u32; n + 1];
    for i in 0..n {
        start[i + 1] = start[i] + deg[i];
    }
    let mut fill = start.clone();
    let mut list = vec![0u32; start[n] as usize];
    for (a, b) in &edges {
        list[fill[*a as usize] as usize] = *b;
        fill[*a as usize] += 1;
        list[fill[*b as usize] as usize] = *a;
        fill[*b as usize] += 1;
    }
    Csr { start, list }
}

pub fn positions(doc: &Document) -> Vec<Vec<Vec3>> {
    let world = doc.world_matrices();
    let mut out: Vec<Option<Vec<Vec3>>> = vec![None; doc.meshes.len()];
    for (ni, node) in doc.nodes.iter().enumerate() {
        for &mi in &node.meshes {
            let Some(mesh) = doc.meshes.get(mi) else { continue };
            if out[mi].is_some() {
                continue;
            }
            let m = if mesh.skinned() { glam::Mat4::IDENTITY } else { world[ni] };
            out[mi] = Some(mesh.positions.iter().map(|p| m.transform_point3(Vec3::from(*p))).collect());
        }
    }
    doc.meshes.iter().zip(out).map(|(m, p)| p.unwrap_or_else(|| m.positions.iter().map(|p| Vec3::from(*p)).collect())).collect()
}

pub fn build(doc: &Document) -> Vec<Comp> {
    let pts = positions(doc);
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in pts.iter().flatten() {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let diag = if lo.x <= hi.x { (hi - lo).length() } else { 1.0 };
    let eps = (1e-5 * diag).max(1e-9);
    let mut comps: Vec<Comp> = Vec::new();
    for (mi, mesh) in doc.meshes.iter().enumerate() {
        let p = &pts[mi];
        let n = p.len();
        let mut seen: HashMap<[i64; 3], u32> = HashMap::with_capacity(n);
        let mut wid: Vec<u32> = Vec::with_capacity(n);
        let mut first: Vec<u32> = Vec::new();
        for (i, q) in p.iter().enumerate() {
            let key = [(q.x / eps).round() as i64, (q.y / eps).round() as i64, (q.z / eps).round() as i64];
            let next = seen.len() as u32;
            let id = *seen.entry(key).or_insert(next);
            if id == next {
                first.push(i as u32);
            }
            wid.push(id);
        }
        let wn = first.len();
        let mut parent: Vec<u32> = (0..wn as u32).collect();
        let mut used = vec![false; wn];
        let mut tris: Vec<[u32; 3]> = Vec::new();
        for t in mesh.indices.as_chunks::<3>().0 {
            if t.iter().any(|i| *i as usize >= n) {
                continue;
            }
            let (a, b, c) = (wid[t[0] as usize], wid[t[1] as usize], wid[t[2] as usize]);
            if a == b || b == c || a == c {
                continue;
            }
            tris.push([a, b, c]);
            for x in [a, b, c] {
                used[x as usize] = true;
            }
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            parent[rb as usize] = ra;
            let (ra, rc) = (find(&mut parent, a), find(&mut parent, c));
            parent[rc as usize] = ra;
        }
        let mut order: HashMap<u32, usize> = HashMap::new();
        let mut groups: Vec<Vec<u32>> = Vec::new();
        for w in 0..wn as u32 {
            if !used[w as usize] {
                continue;
            }
            let r = find(&mut parent, w);
            let g = *order.entry(r).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[g].push(w);
        }
        let mut gof = vec![u32::MAX; wn];
        let mut lidx = vec![0u32; wn];
        for (g, list) in groups.iter().enumerate() {
            for (k, w) in list.iter().enumerate() {
                gof[*w as usize] = g as u32;
                lidx[*w as usize] = k as u32;
            }
        }
        let mut group_tris: Vec<Vec<[u32; 3]>> = vec![Vec::new(); groups.len()];
        for t in &tris {
            let g = gof[t[0] as usize] as usize;
            group_tris[g].push([lidx[t[0] as usize], lidx[t[1] as usize], lidx[t[2] as usize]]);
        }
        let mut group_verts: Vec<Vec<u32>> = vec![Vec::new(); groups.len()];
        let mut orphans: Vec<u32> = Vec::new();
        for (i, w) in wid.iter().enumerate() {
            let g = gof[*w as usize];
            if g == u32::MAX {
                orphans.push(i as u32);
            } else {
                group_verts[g as usize].push(i as u32);
            }
        }
        let label = label_of(doc, mi);
        for (g, list) in groups.iter().enumerate() {
            let cp: Vec<Vec3> = list.iter().map(|w| p[first[*w as usize] as usize]).collect();
            let ct = std::mem::take(&mut group_tris[g]);
            let mut nrm = vec![Vec3::ZERO; cp.len()];
            let mut edge: HashMap<(u32, u32), u32> = HashMap::new();
            for t in &ct {
                let nn = (cp[t[1] as usize] - cp[t[0] as usize]).cross(cp[t[2] as usize] - cp[t[0] as usize]);
                for k in 0..3 {
                    nrm[t[k] as usize] += nn;
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    *edge.entry(if a < b { (a, b) } else { (b, a) }).or_insert(0) += 1;
                }
            }
            let closed = edge.values().all(|c| *c >= 2);
            for v in nrm.iter_mut() {
                *v = v.normalize_or_zero();
            }
            let (mut cmin, mut cmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for q in &cp {
                cmin = cmin.min(*q);
                cmax = cmax.max(*q);
            }
            let vertices = std::mem::take(&mut group_verts[g]);
            let local: Vec<u32> = vertices.iter().map(|v| lidx[wid[*v as usize] as usize]).collect();
            let adj = build_adj(cp.len(), &ct);
            comps.push(Comp { mesh: mi, vertices, local, pos: cp, tris: ct, nrm, adj, closed, min: cmin, max: cmax, kind: Kind::Unknown, label: label.clone(), orphan: false });
        }
        if !orphans.is_empty() {
            let cp: Vec<Vec3> = orphans.iter().map(|v| p[*v as usize]).collect();
            let (mut cmin, mut cmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for q in &cp {
                cmin = cmin.min(*q);
                cmax = cmax.max(*q);
            }
            let local: Vec<u32> = (0..orphans.len() as u32).collect();
            let adj = build_adj(cp.len(), &[]);
            comps.push(Comp { mesh: mi, vertices: orphans, local, nrm: vec![Vec3::ZERO; cp.len()], pos: cp, tris: Vec::new(), adj, closed: false, min: cmin, max: cmax, kind: Kind::Unknown, label: label.clone(), orphan: true });
        }
    }
    assign_kinds(&mut comps);
    comps
}

fn name_kind(name: &str) -> Option<Kind> {
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["lash", "brow", "hair", "beard", "mustache", "moustache", "fur"]) {
        Some(Kind::Hair)
    } else if has(&["eye", "iris", "pupil", "cornea"]) {
        Some(Kind::Eye)
    } else if has(&["teeth", "tooth", "gum"]) {
        Some(Kind::Teeth)
    } else if has(&["tongue"]) {
        Some(Kind::Tongue)
    } else if has(&["prop", "weapon", "sword", "gun", "shield"]) {
        Some(Kind::Prop)
    } else if has(&["body", "skin", "surface", "torso"]) {
        Some(Kind::Body)
    } else {
        None
    }
}

#[allow(clippy::needless_range_loop)]
fn assign_kinds(comps: &mut [Comp]) {
    let Some(main) = (0..comps.len()).filter(|i| !comps[*i].orphan).max_by_key(|i| comps[*i].tris.len()) else { return };
    let max_tris = comps[main].tris.len();
    let core_min = ((max_tris as f32 * 0.03).ceil() as usize).max(1);
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for c in comps.iter().filter(|c| c.tris.len() >= core_min) {
        lo = lo.min(c.min);
        hi = hi.max(c.max);
    }
    let height = (hi.y - lo.y).max(1e-6);
    let (mmin, mmax) = (comps[main].min, comps[main].max);
    let reach = 0.1 * height;
    for i in 0..comps.len() {
        let c = &comps[i];
        let kind = if c.orphan {
            Kind::Unknown
        } else if let Some(k) = name_kind(&c.label) {
            k
        } else {
            let centre = 0.5 * (c.min + c.max);
            let size = c.max - c.min;
            let inside = (0..3).all(|a| centre[a] >= mmin[a] - reach && centre[a] <= mmax[a] + reach);
            let rel = (centre.y - lo.y) / height;
            let sphericity = size.min_element() / size.max_element().max(1e-12);
            if c.tris.len() * 4 >= max_tris || (c.tris.len() >= core_min && inside) {
                Kind::Body
            } else if !inside || rel < -0.02 {
                Kind::Prop
            } else if rel > 0.8 && size.length() < 0.08 * height && sphericity > 0.5 {
                Kind::Eye
            } else if rel > 0.85 && size.length() >= 0.1 * height && !c.closed {
                Kind::Hair
            } else {
                Kind::Unknown
            }
        };
        comps[i].kind = kind;
    }
}
