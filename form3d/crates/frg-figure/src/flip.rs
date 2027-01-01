use glam::Vec3;

use crate::topo::{Groups, QuickMap, Shell};
use crate::FigMesh;

pub(crate) struct Wrong {
    pub faces: Vec<bool>,
    pub with_normals: Vec<bool>,
    pub count: usize,
}

type Pairs = Vec<(u32, u32, bool)>;

fn neighbours(m: &FigMesh, shell: &Shell) -> Pairs {
    let mut edges: Vec<(u64, u32, bool)> = Vec::with_capacity(m.triangles.len() * 3);
    for (i, t) in m.triangles.iter().enumerate() {
        if shell.piece[i] == u32::MAX {
            continue;
        }
        let g = t.map(|v| shell.weld.of[v as usize]);
        for k in 0..3 {
            let (a, b) = (g[k], g[(k + 1) % 3]);
            edges.push(((a.min(b) as u64) << 32 | a.max(b) as u64, i as u32, a < b));
        }
    }
    edges.sort_unstable();
    let mut out = Vec::with_capacity(edges.len() / 2);
    let mut i = 0;
    while i < edges.len() {
        let mut j = i + 1;
        while j < edges.len() && edges[j].0 == edges[i].0 {
            j += 1;
        }
        if j - i == 2 {
            out.push((edges[i].1, edges[i + 1].1, edges[i].2 == edges[i + 1].2));
        }
        i = j;
    }
    out
}

fn cross(m: &FigMesh, t: &[u32; 3]) -> Vec3 {
    let [a, b, c] = t.map(|v| Vec3::from(m.positions[v as usize]));
    (b - a).cross(c - a)
}

pub(crate) fn wrong_way(m: &FigMesh, shell: &Shell, at: &[Vec3]) -> Wrong {
    let n = m.triangles.len();
    let mut out = Wrong { faces: vec![false; n], with_normals: vec![false; n], count: 0 };
    if !shell.turned.is_empty() || m.normals.len() == m.positions.len() {
        let pairs = neighbours(m, shell);
        if m.normals.len() == m.positions.len() {
            against_normals(m, shell, &pairs, &mut out.faces);
        } else {
            by_neighbours(m, shell, &pairs, &mut out.faces);
        }
    }
    let inside = inverted(shell, at, &m.triangles, &out.faces);
    for (i, p) in shell.piece.iter().enumerate() {
        if inside.get(*p as usize).copied().unwrap_or(false) {
            out.faces[i] = !out.faces[i];
            out.with_normals[i] = true;
        }
    }
    out.count = out.faces.iter().filter(|f| **f).count();
    out
}

fn against_normals(m: &FigMesh, shell: &Shell, pairs: &Pairs, faces: &mut [bool]) {
    let against: Vec<bool> = m
        .triangles
        .iter()
        .map(|t| {
            let c = cross(m, t);
            let mean = t.iter().map(|v| Vec3::from(m.normals[*v as usize])).sum::<Vec3>();
            c.dot(mean) < -0.2 * c.length() * mean.length()
        })
        .collect();
    if !against.iter().any(|a| *a) {
        return;
    }
    let mut groups = Groups::new(against.len());
    for (a, b, turned) in pairs {
        if against[*a as usize] && against[*b as usize] && !turned {
            groups.join(*a, *b);
        }
    }
    let mut rim: QuickMap<u32, (usize, usize)> = QuickMap::default();
    for (a, b, turned) in pairs {
        if against[*a as usize] != against[*b as usize] {
            let inner = if against[*a as usize] { *a } else { *b };
            let e = rim.entry(groups.find(inner)).or_default();
            e.0 += 1;
            e.1 += usize::from(*turned);
        }
    }
    for i in 0..against.len() {
        if against[i] && shell.piece[i] != u32::MAX {
            faces[i] = rim.get(&groups.find(i as u32)).is_none_or(|(all, turned)| turned * 2 > *all);
        }
    }
}

fn by_neighbours(m: &FigMesh, shell: &Shell, pairs: &Pairs, faces: &mut [bool]) {
    let n = m.triangles.len();
    let mut links: Vec<Vec<(u32, bool)>> = vec![Vec::new(); n];
    for (a, b, turned) in pairs {
        links[*a as usize].push((*b, *turned));
        links[*b as usize].push((*a, *turned));
    }
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] || shell.piece[start] == u32::MAX {
            continue;
        }
        seen[start] = true;
        let mut patch = vec![start];
        let mut k = 0;
        while k < patch.len() {
            let i = patch[k];
            k += 1;
            for (o, turned) in &links[i] {
                let o = *o as usize;
                if !seen[o] {
                    seen[o] = true;
                    faces[o] = faces[i] != *turned;
                    patch.push(o);
                }
            }
        }
        let flipped: f64 = patch.iter().map(|i| cross(m, &m.triangles[*i]).length() as f64 * if faces[*i] { 1.0 } else { -1.0 }).sum();
        if flipped > 0.0 {
            patch.iter().for_each(|i| faces[*i] = !faces[*i]);
        }
    }
}

fn inverted(shell: &Shell, at: &[Vec3], triangles: &[[u32; 3]], flipped: &[bool]) -> Vec<bool> {
    let mut whole = vec![true; shell.pieces];
    for e in shell.open.iter().chain(&shell.crowded) {
        if let Some(w) = whole.get_mut(shell.piece[e.tri as usize] as usize) {
            *w = false;
        }
    }
    let mut size = vec![0.0f64; shell.pieces];
    let mut area = vec![0.0f64; shell.pieces];
    let mut origin: Vec<Option<Vec3>> = vec![None; shell.pieces];
    for (i, t) in triangles.iter().enumerate() {
        let p = shell.piece[i] as usize;
        if p >= shell.pieces || !whole[p] {
            continue;
        }
        let [a, b, c] = t.map(|v| at[shell.weld.of[v as usize] as usize]);
        let o = *origin[p].get_or_insert(a);
        let v = (a - o).as_dvec3().dot((b - o).as_dvec3().cross((c - o).as_dvec3())) / 6.0;
        size[p] += if flipped[i] { -v } else { v };
        area[p] += (b - a).cross(c - a).length() as f64 * 0.5;
    }
    (0..shell.pieces).map(|p| whole[p] && size[p] < -1e-3 * area[p].powf(1.5)).collect()
}

pub(crate) fn turn_back(m: &mut FigMesh, wrong: &Wrong) -> usize {
    let mut flip_normal = vec![false; m.positions.len()];
    for (i, t) in m.triangles.iter_mut().enumerate() {
        if wrong.with_normals[i] {
            t.iter().for_each(|v| flip_normal[*v as usize] = true);
        }
        if wrong.faces[i] {
            t.swap(1, 2);
        }
    }
    if m.normals.len() == m.positions.len() {
        let old = std::mem::take(&mut m.normals);
        m.compute_normals();
        let fresh = std::mem::replace(&mut m.normals, old);
        for (v, f) in fresh.iter().enumerate() {
            if flip_normal[v] && Vec3::from(m.normals[v]).dot(Vec3::from(*f)) < 0.0 {
                m.normals[v] = m.normals[v].map(|x| -x);
            }
        }
    }
    wrong.count
}
