use std::collections::{HashMap, VecDeque};

use frg_core::Mesh;
use glam::Vec3;

pub const NONE: u32 = u32::MAX;

struct Grid {
    cell: f32,
    lo: Vec3,
    map: HashMap<(i32, i32, i32), Vec<u32>>,
}

impl Grid {
    fn new(pos: &[[f32; 3]], lo: Vec3, cell: f32) -> Self {
        let mut g = Grid { cell: cell.max(1e-9), lo, map: HashMap::new() };
        for (i, p) in pos.iter().enumerate() {
            let k = g.key(Vec3::from(*p));
            g.map.entry(k).or_default().push(i as u32);
        }
        g
    }

    fn key(&self, p: Vec3) -> (i32, i32, i32) {
        let q = (p - self.lo) / self.cell;
        (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32)
    }

    fn near(&self, q: Vec3, r: f32, mut f: impl FnMut(u32)) {
        let (a, b) = (self.key(q - Vec3::splat(r)), self.key(q + Vec3::splat(r)));
        for x in a.0..=b.0 {
            for y in a.1..=b.1 {
                for z in a.2..=b.2 {
                    if let Some(list) = self.map.get(&(x, y, z)) {
                        list.iter().for_each(|j| f(*j));
                    }
                }
            }
        }
    }
}

fn reflect(p: [f32; 3], x0: f32) -> Vec3 {
    Vec3::new(2.0 * x0 - p[0], p[1], p[2])
}

pub fn estimate_plane(mesh: &Mesh) -> f32 {
    let pos = &mesh.positions;
    if pos.len() < 2 {
        return 0.0;
    }
    let (lo, hi, diag) = crate::diagonal(pos);
    if diag <= 0.0 {
        return 0.0;
    }
    let tol = diag * 1e-3;
    let grid = Grid::new(pos, lo, tol);
    let stride = (pos.len() / 20000).max(1);
    let score = |x0: f32| -> usize {
        (0..pos.len())
            .step_by(stride)
            .filter(|&v| {
                let q = reflect(pos[v], x0);
                let mut hit = false;
                grid.near(q, tol, |j| {
                    if Vec3::from(pos[j as usize]).distance(q) <= tol {
                        hit = true;
                    }
                });
                hit
            })
            .count()
    };
    let mut best = (lo.x + hi.x) * 0.5;
    let mut best_score = score(best);
    let at_zero = score(0.0);
    if at_zero >= best_score {
        best = 0.0;
        best_score = at_zero;
    }
    for _ in 0..3 {
        let mut mids = Vec::new();
        for v in (0..pos.len()).step_by(stride) {
            let q = reflect(pos[v], best);
            let mut nearest = (f32::INFINITY, 0usize);
            grid.near(q, tol * 4.0, |j| {
                let d = Vec3::from(pos[j as usize]).distance(q);
                if d < nearest.0 {
                    nearest = (d, j as usize);
                }
            });
            if nearest.0 <= tol * 4.0 && (pos[v][0] - pos[nearest.1][0]).abs() > tol {
                mids.push((pos[v][0] + pos[nearest.1][0]) * 0.5);
            }
        }
        if mids.len() < 8 {
            break;
        }
        mids.sort_by(f32::total_cmp);
        let candidate = mids[mids.len() / 2];
        let s = score(candidate);
        if s > best_score {
            best = candidate;
            best_score = s;
        } else {
            break;
        }
    }
    best
}

#[derive(Debug, Clone)]
pub struct Sym {
    pub plane: f32,
    pub partner: Vec<u32>,
    pub spatial: usize,
    pub topological: usize,
    pub on_plane: usize,
    pub unmatched: usize,
    pub error: f32,
    pub diag: f32,
}

impl Sym {
    pub fn build(mesh: &Mesh, plane: Option<f32>) -> Sym {
        let pos = &mesh.positions;
        let n = pos.len();
        let (lo, _, diag) = crate::diagonal(pos);
        let x0 = plane.unwrap_or_else(|| estimate_plane(mesh));
        let mut partner = vec![NONE; n];
        let tol = diag * 1.5e-3;
        let grid = Grid::new(pos, lo, tol);
        let mut cands: Vec<(u32, bool, u32, u32)> = Vec::new();
        for v in 0..n {
            let q = reflect(pos[v], x0);
            grid.near(q, tol, |j| {
                let d = Vec3::from(pos[j as usize]).distance(q);
                if d <= tol {
                    cands.push((d.to_bits(), v as u32 != j, v as u32, j));
                }
            });
        }
        cands.sort_unstable();
        let mut spatial = 0usize;
        for (_, _, v, j) in cands {
            if partner[v as usize] == NONE && partner[j as usize] == NONE {
                partner[v as usize] = j;
                partner[j as usize] = v;
                spatial += if v == j { 1 } else { 2 };
            }
        }
        let edges = crate::graph::edges(mesh);
        let relaxed = diag * 3e-2;
        let mut queue: VecDeque<u32> = (0..n as u32).filter(|v| partner[*v as usize] != NONE).collect();
        let mut topological = 0usize;
        while let Some(u) = queue.pop_front() {
            let p = partner[u as usize];
            if p == NONE {
                continue;
            }
            for &a in &edges[u as usize] {
                if partner[a as usize] != NONE {
                    continue;
                }
                let q = reflect(pos[a as usize], x0);
                let mut best = (f32::INFINITY, NONE);
                for &c in &edges[p as usize] {
                    if partner[c as usize] != NONE {
                        continue;
                    }
                    let d = Vec3::from(pos[c as usize]).distance(q);
                    if d < best.0 {
                        best = (d, c);
                    }
                }
                if best.1 != NONE && best.0 <= relaxed {
                    partner[a as usize] = best.1;
                    partner[best.1 as usize] = a;
                    topological += if a == best.1 { 1 } else { 2 };
                    queue.push_back(a);
                    queue.push_back(best.1);
                }
            }
        }
        let mut on_plane = 0usize;
        let mut unmatched = 0usize;
        let mut error = 0.0f32;
        for v in 0..n {
            let p = partner[v];
            if p == NONE {
                unmatched += 1;
                continue;
            }
            if p as usize == v {
                on_plane += 1;
            }
            error = error.max(Vec3::from(pos[p as usize]).distance(reflect(pos[v], x0)));
        }
        Sym { plane: x0, partner, spatial, topological, on_plane, unmatched, error, diag }
    }
}
