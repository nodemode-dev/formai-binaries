use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::Vec3;

use crate::mesh::Mesh;
use crate::space::{blur, eigen, outer, Ground, Space, AIR, HAIR};

const FINE: f32 = 1.4;
const BROAD: f32 = 3.2;
const SPREAD: f32 = 1.3;
const ENOUGH: f32 = 0.05;
const TOLD: f32 = 0.12;

/// The outside of the hair as points, one per cell the mesh runs through beside open air: where it is, which way it
/// faces, the axis the hair runs along there and how sure that is, and after `direct` the way from root to tip.
pub(crate) struct Shell {
    pub at: Vec<u32>,
    pub place: Vec<Vec3>,
    pub normal: Vec<Vec3>,
    pub broad: Vec<Vec3>,
    pub axis: Vec<Vec3>,
    pub sure: Vec<f32>,
    pub way: Vec<Vec3>,
    pub colour: Vec<Vec3>,
    pub relief: Vec<f32>,
    pub outside: Vec<bool>,
    pub node: Vec<u32>,
    pub travel: Vec<f32>,
}

#[derive(PartialEq)]
struct Item(f32, u32);

impl Eq for Item {}

impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

fn around(space: &Space, r: i32) -> Vec<(isize, f32)> {
    let (x, xy) = (space.dims[0] as isize, (space.dims[0] * space.dims[1]) as isize);
    let mut out = Vec::new();
    for dz in -r..=r {
        for dy in -r..=r {
            for dx in -r..=r {
                if (dx, dy, dz) != (0, 0, 0) {
                    out.push((dz as isize * xy + dy as isize * x + dx as isize, ((dx * dx + dy * dy + dz * dz) as f32).sqrt()));
                }
            }
        }
    }
    out
}

/// How far the hair at each cell has come from the growing scalp, through the hair only (metres).
pub(crate) fn travel(space: &Space, ground: &Ground) -> Vec<f32> {
    let near = around(space, 1);
    let mut d = vec![f32::INFINITY; space.kind.len()];
    let mut heap = BinaryHeap::new();
    for i in (0..space.kind.len()).filter(|i| space.kind[*i] == HAIR) {
        let p = space.centre(i);
        let (_, out) = ground.out(p);
        if out < 1.8 * space.h && ground.grows(p) > 0.05 {
            d[i] = out.max(0.0);
            heap.push(Item(d[i], i as u32));
        }
    }
    while let Some(Item(x, i)) = heap.pop() {
        let i = i as usize;
        if x > d[i] || !space.inner(i) {
            continue;
        }
        for (o, len) in &near {
            let j = (i as isize + o) as usize;
            let to = x + len * space.h;
            if space.kind[j] == HAIR && to < d[j] {
                d[j] = to;
                heap.push(Item(to, j as u32));
            }
        }
    }
    d
}

impl Shell {
    pub fn new(space: &Space, ground: &Ground, mesh: &Mesh) -> Shell {
        let n = space.kind.len();
        let near = around(space, 1);
        let wide = around(space, 2);
        let mut normal = vec![[0.0f32; 6]; n];
        let mut filled = vec![[0.0f32; 1]; n];
        for (k, c) in space.cells.iter().enumerate() {
            normal[*c as usize] = space.surface[k].tensor;
        }
        for i in 0..n {
            filled[i][0] = if space.kind[i] == AIR { 0.0 } else { 1.0 };
        }
        let mut broad = normal.clone();
        blur(&mut normal, space.dims, FINE);
        blur(&mut broad, space.dims, BROAD);
        blur(&mut filled, space.dims, 2.2);
        let mut shell = Shell { at: Vec::new(), place: Vec::new(), normal: Vec::new(), broad: Vec::new(), axis: Vec::new(), sure: Vec::new(), way: Vec::new(), colour: Vec::new(), relief: Vec::new(), outside: Vec::new(), node: vec![u32::MAX; n], travel: Vec::new() };
        let mut pull = vec![[0.0f32; 6]; n];
        for (k, c) in space.cells.iter().enumerate() {
            let i = *c as usize;
            if !space.inner(i) || space.kind[i] != HAIR || !near.iter().any(|(o, _)| space.kind[(i as isize + o) as usize] == AIR) {
                continue;
            }
            let s = &space.surface[k];
            let (out, _) = ground.out(s.place);
            let c2 = space.coords(i);
            let mut open = Vec3::ZERO;
            if (0..3).all(|a| c2[a] > 1 && (c2[a] as usize) < space.dims[a] - 2) {
                for (o, len) in &wide {
                    let j = (i as isize + o) as usize;
                    if space.kind[j] == AIR {
                        open += (space.centre(j) - space.centre(i)) / (len * space.h);
                    }
                }
            }
            let hint = open / 30.0 + out * 0.35;
            let (_, fine) = eigen(normal[i]);
            let facing = if fine[0].dot(hint) < 0.0 { -fine[0] } else { fine[0] };
            let (bl, bv) = eigen(broad[i]);
            let (fl, fv) = eigen(normal[i]);
            let broad_n = if bv[0].dot(hint) < 0.0 { -bv[0] } else { bv[0] };
            let sure = |l: [f32; 3]| -> f32 {
                let t = (l[0] + l[1] + l[2]).max(1e-20);
                let (m, s) = (l[1] / t, l[2].max(0.0) / t);
                (m - s) / (m + s + 1e-3) * (m / ENOUGH).min(1.0)
            };
            let (a, b) = (sure(fl), sure(bl));
            let t = &mut pull[i];
            let (x, y) = (outer(fv[2], 0.8 * a * a), outer(bv[2], b * b));
            let e = s.edge;
            let el = (e[0] + e[1] + e[2]) / (1.5 * space.h);
            let (el, ev) = if el > 0.0 { (el.min(1.5), eigen(e).1[0]) } else { (0.0, Vec3::X) };
            let z = outer(ev, el);
            (0..6).for_each(|q| t[q] = x[q] + y[q] + z[q]);
            shell.node[i] = shell.at.len() as u32;
            shell.at.push(i as u32);
            shell.place.push(s.place);
            shell.normal.push(facing);
            shell.broad.push(broad_n);
            shell.colour.push(s.colour);
            shell.relief.push(filled[i][0]);
            shell.outside.push(facing.dot(out) > 0.2 && facing.y > -0.8);
        }
        let _ = mesh;
        blur(&mut pull, space.dims, SPREAD);
        for k in 0..shell.at.len() {
            let t = pull[shell.at[k] as usize];
            let n = shell.normal[k];
            let (l, v) = eigen(t);
            let axis = (v[0] - n * v[0].dot(n)).try_normalize().unwrap_or_else(|| n.any_orthonormal_vector());
            let strength = ((l[0] + l[1] + l[2]) / 0.35).min(1.0);
            shell.axis.push(axis);
            shell.sure.push(((l[0] - l[1]) / (l[0] + l[1] + 1e-6)).clamp(0.0, 1.0) * strength);
            shell.way.push(Vec3::ZERO);
        }
        shell
    }

    pub fn len(&self) -> usize {
        self.at.len()
    }

    /// Neighbouring points of every point, each pair once, with how alike their axes are (signed).
    fn links(&self, space: &Space) -> Vec<(u32, u32, f32)> {
        let near: Vec<(isize, f32)> = around(space, 1).into_iter().filter(|(o, _)| *o > 0).collect();
        let mut out = Vec::with_capacity(self.len() * 6);
        for (i, c) in self.at.iter().enumerate() {
            for (o, _) in &near {
                let j = self.node[(*c as isize + o) as usize];
                if j != u32::MAX && self.normal[i].dot(self.normal[j as usize]) > -0.2 {
                    out.push((i as u32, j, self.axis[i].dot(self.axis[j as usize])));
                }
            }
        }
        out
    }

    /// Gives every axis its direction, root to tip: hair that has clearly travelled from the scalp says which way it
    /// runs, every point agrees with its neighbours as far as their axes do, and a little weight lets hair on the top
    /// fall to its own side. Then the directions spread over the places where the mesh shows none.
    pub fn direct(&mut self, space: &Space, ground: &Ground, travelled: &[f32], scale: f32) {
        let n = self.len();
        if n == 0 {
            return;
        }
        let near = around(space, 2);
        let links = self.links(space);
        let mut vote = vec![0.0f32; n];
        let mut close = vec![0.0f32; n];
        let mut told = 0.0f32;
        for i in 0..n {
            let c = self.at[i] as usize;
            let here = travelled[c];
            self.travel.push(here);
            let mut g = Vec3::ZERO;
            let mut m = 0.0;
            if here.is_finite() {
                let cc = space.coords(c);
                if (0..3).all(|a| cc[a] > 1 && (cc[a] as usize) < space.dims[a] - 2) {
                    for (o, len) in &near {
                        let j = (c as isize + o) as usize;
                        if space.kind[j] == HAIR && travelled[j].is_finite() {
                            let d = (space.centre(j) - space.centre(c)) / (len * space.h);
                            g += d * ((travelled[j] - here) / (len * space.h));
                            m += 1.0;
                        }
                    }
                }
            }
            let g = if m > 0.0 { g * (3.0 / m) } else { g };
            let nrm = self.normal[i];
            let flat = g - nrm * g.dot(nrm);
            let gone = if here.is_finite() { ((here / scale - 0.008) / 0.02).clamp(0.0, 1.0) } else { 0.0 };
            let strong = ((flat.length() - 0.45) / 0.4).clamp(0.0, 1.0);
            let down = Vec3::NEG_Y - nrm * -nrm.y;
            let (_, off) = ground.out(self.place[i]);
            let loose = ((off - 0.03) / 0.03).clamp(0.0, 1.0);
            told += strong * gone;
            let says = strong * flat.normalize_or_zero().dot(self.axis[i]);
            let pull = down.dot(self.axis[i]);
            vote[i] = says + (0.015 + 0.05 * loose) * pull;
            close[i] = 0.07 * pull - says * (1.0 - gone);
        }
        let quiet = (2.0 - told / (TOLD * n as f32)).clamp(0.0, 1.0);
        vote.iter_mut().zip(&close).for_each(|(v, c)| *v += quiet * c);
        let mut start = vec![0u32; n + 1];
        for (a, b, _) in &links {
            start[*a as usize + 1] += 1;
            start[*b as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut to = vec![(0u32, 0.0f32); links.len() * 2];
        for (a, b, d) in &links {
            let w = d.signum() * (d.abs() - 0.5).max(0.0) * 2.0 * (0.03 + self.sure[*a as usize].min(self.sure[*b as usize]));
            to[fill[*a as usize] as usize] = (*b, w);
            fill[*a as usize] += 1;
            to[fill[*b as usize] as usize] = (*a, w);
            fill[*b as usize] += 1;
        }
        let list = |i: usize| &to[start[i] as usize..start[i + 1] as usize];
        let mut x = vec![0.0f32; n];
        let mut seen = vec![false; n];
        let mut heap: BinaryHeap<Item> = BinaryHeap::new();
        let mut from = vec![0.0f32; n];
        for i in 0..n {
            heap.push(Item(-vote[i].abs() * 0.9, i as u32));
            from[i] = vote[i];
        }
        while let Some(Item(_, i)) = heap.pop() {
            let i = i as usize;
            if seen[i] {
                continue;
            }
            seen[i] = true;
            x[i] = if from[i] >= 0.0 { 1.0 } else { -1.0 };
            for (j, w) in list(i) {
                let j = *j as usize;
                if !seen[j] {
                    from[j] += w * x[i];
                    heap.push(Item(-from[j].abs(), j as u32));
                }
            }
        }
        let anchor = 0.35;
        for sweep in 0..160 {
            let mut moved = 0.0f32;
            for step in 0..n {
                let i = if sweep % 2 == 0 { step } else { n - 1 - step };
                let (mut s, mut t) = (anchor * vote[i], anchor * vote[i].abs() + 1e-4);
                for (j, w) in list(i) {
                    s += w * x[*j as usize];
                    t += w.abs();
                }
                let v = x[i] + 1.5 * (s / t - x[i]);
                let v = v.clamp(-1.0, 1.0);
                moved += (v - x[i]).abs();
                x[i] = v;
            }
            if moved < 1e-4 * n as f32 {
                break;
            }
        }
        for i in 0..n {
            let s = if x[i] >= 0.0 { 1.0 } else { -1.0 };
            self.way[i] = self.axis[i] * s * (self.sure[i] * (x[i].abs() * 4.0).min(1.0));
        }
        let spread: Vec<Vec<u32>> = (0..n).map(|i| list(i).iter().map(|x| x.0).collect()).collect();
        self.spread(space, &spread);
    }

    /// Spreads the directions: each point takes its own where it is sure and its neighbours' mean where it is not,
    /// first on blocks of cells, then on the points.
    fn spread(&mut self, space: &Space, near: &[Vec<u32>]) {
        const BLOCK: i32 = 4;
        let n = self.len();
        let hold = |s: f32| 12.0 * s * s;
        let mut block = vec![u32::MAX; n];
        let bd = space.dims.map(|d| d as i32 / BLOCK + 1);
        let mut names = vec![u32::MAX; (bd[0] * bd[1] * bd[2]) as usize];
        let mut blocks = 0u32;
        for i in 0..n {
            let c = space.coords(self.at[i] as usize).map(|x| x / BLOCK);
            let k = ((c[2] * bd[1] + c[1]) * bd[0] + c[0]) as usize;
            if names[k] == u32::MAX {
                names[k] = blocks;
                blocks += 1;
            }
            block[i] = names[k];
        }
        let m = blocks as usize;
        let mut pull = vec![Vec3::ZERO; m];
        let mut weight = vec![0.0f32; m];
        let mut links: Vec<(u32, u32)> = Vec::new();
        for i in 0..n {
            let b = block[i] as usize;
            let w = hold(self.sure[i]);
            pull[b] += self.way[i].normalize_or_zero() * w;
            weight[b] += w;
            links.extend(near[i].iter().map(|j| block[*j as usize]).filter(|j| *j != block[i]).map(|j| (block[i], j)));
        }
        links.sort_unstable();
        links.dedup();
        let mut to: Vec<Vec<u32>> = vec![Vec::new(); m];
        links.iter().for_each(|(a, b)| to[*a as usize].push(*b));
        let mut v: Vec<Vec3> = (0..m).map(|b| pull[b] / weight[b].max(1e-6)).collect();
        for _ in 0..120 {
            for b in 0..m {
                let s: Vec3 = to[b].iter().map(|j| v[*j as usize]).sum();
                v[b] = (pull[b] + s) / (weight[b] + to[b].len() as f32).max(1e-6);
            }
        }
        let own: Vec<Vec3> = self.way.iter().map(|w| w.normalize_or_zero()).collect();
        let mut x: Vec<Vec3> = (0..n).map(|i| own[i].lerp(v[block[i] as usize], 1.0 - self.sure[i])).collect();
        for _ in 0..24 {
            for i in 0..n {
                let w = hold(self.sure[i]);
                let s: Vec3 = near[i].iter().map(|j| x[*j as usize]).sum();
                let q = (own[i] * w + s) / (w + near[i].len() as f32).max(1e-6);
                x[i] = q - self.normal[i] * q.dot(self.normal[i]);
            }
        }
        for i in 0..n {
            let len = x[i].length();
            self.way[i] = if len > 1e-4 { x[i] / len.max(0.25) } else { Vec3::ZERO };
        }
    }
}
