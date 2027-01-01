use frg_groom::{fibres, Context, FibreOptions, Fibres, Groom, Head, Scalp};
use glam::{Vec2, Vec3};

use crate::flow::Shell;
use crate::guides::Roots;
use crate::lines::in_air;
use crate::mesh::Mesh;
use crate::space::{Buckets, Ground, Space};
use crate::types::Quality;

const LOOKED_AT: f32 = 12000.0;
const AIR_EVERY: usize = 5;
const PIXEL: f32 = 0.0013;
const BESIDE: f32 = 0.002;

struct Mask {
    w: i32,
    h: i32,
    on: Vec<bool>,
}

impl Mask {
    fn new(w: i32, h: i32) -> Mask {
        Mask { w, h, on: vec![false; (w * h) as usize] }
    }

    fn set(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.on[(y * self.w + x) as usize] = true;
        }
    }

    fn get(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h && self.on[(y * self.w + x) as usize]
    }

    fn triangle(&mut self, t: [Vec2; 3]) {
        let lo = t[0].min(t[1]).min(t[2]).floor();
        let hi = t[0].max(t[1]).max(t[2]).ceil();
        for y in lo.y as i32..=hi.y as i32 {
            for x in lo.x as i32..=hi.x as i32 {
                let p = Vec2::new(x as f32, y as f32);
                let e = [0, 1, 2].map(|k| (t[(k + 1) % 3] - t[k]).perp_dot(p - t[k]));
                if e.iter().all(|v| *v >= 0.0) || e.iter().all(|v| *v <= 0.0) {
                    self.set(x, y);
                }
            }
        }
        t.iter().for_each(|p| self.set(p.x.round() as i32, p.y.round() as i32));
    }

    fn dab(&mut self, p: Vec2) {
        let (x, y) = (p.x.round() as i32, p.y.round() as i32);
        for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            self.set(x + dx, y + dy);
        }
    }

    fn shrunk(&self, grow: bool) -> Mask {
        let mut out = Mask::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                let near = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)];
                let on = if grow { near.iter().any(|(a, b)| self.get(x + a, y + b)) } else { near.iter().all(|(a, b)| self.get(x + a, y + b)) };
                out.on[(y * self.w + x) as usize] = on;
            }
        }
        out
    }

    fn filled(&self) -> Mask {
        let mut out = vec![true; self.on.len()];
        let mut stack: Vec<(i32, i32)> = (0..self.w).flat_map(|x| [(x, 0), (x, self.h - 1)]).chain((0..self.h).flat_map(|y| [(0, y), (self.w - 1, y)])).collect();
        while let Some((x, y)) = stack.pop() {
            if x < 0 || y < 0 || x >= self.w || y >= self.h {
                continue;
            }
            let i = (y * self.w + x) as usize;
            if out[i] && !self.on[i] {
                out[i] = false;
                stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
            }
        }
        Mask { w: self.w, h: self.h, on: out }
    }

    fn edge(&self) -> Vec<(i32, i32)> {
        let mut e = Vec::new();
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| !self.get(x + a, y + b)) {
                    e.push((x, y));
                }
            }
        }
        e
    }
}

fn gaps(a: &[(i32, i32)], b: &[(i32, i32)], w: i32, h: i32, out: &mut Vec<f32>) {
    let mut d = vec![1.0e6f32; (w * h) as usize];
    b.iter().for_each(|(x, y)| d[(y * w + x) as usize] = 0.0);
    let steps = [(-1, 0, 1.0f32), (0, -1, 1.0), (-1, -1, 1.414), (1, -1, 1.414)];
    for back in [false, true] {
        for k in 0..w * h {
            let i = if back { w * h - 1 - k } else { k };
            let (x, y) = (i % w, i / w);
            for (dx, dy, c) in steps {
                let (nx, ny) = if back { (x - dx, y - dy) } else { (x + dx, y + dy) };
                if nx >= 0 && ny >= 0 && nx < w && ny < h {
                    d[i as usize] = d[i as usize].min(d[(ny * w + nx) as usize] + c);
                }
            }
        }
    }
    out.extend(a.iter().map(|(x, y)| d[(y * w + x) as usize]));
}

/// The two silhouettes from twelve directions: the mean overlap over union, and the 95th percentile gap between
/// their edges (metres).
fn outline(mesh: &Mesh, strands: &[Vec<Vec3>], scale: f32) -> (f32, f32) {
    let (lo, hi) = mesh.bounds();
    let centre = 0.5 * (lo + hi);
    let px = (PIXEL * scale).max((hi - lo).length() / 700.0);
    let half = (0.5 * (hi - lo).length() / px) as i32 + 12;
    let size = 2 * half;
    let (mut total, mut off) = (0.0f32, Vec::new());
    for k in 0..12 {
        let (yaw, pitch) = if k < 8 { (k as f32 * 22.5, 0.0f32) } else if k < 11 { ((k - 8) as f32 * 120.0, 40.0) } else { (0.0, 89.0) };
        let (sy, cy) = yaw.to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        let (right, up) = (Vec3::new(cy, 0.0, -sy), Vec3::new(-sp * sy, cp, -sp * cy));
        let flat = |p: Vec3| Vec2::new((p - centre).dot(right) / px + half as f32, (p - centre).dot(up) / px + half as f32);
        let mut a = Mask::new(size, size);
        for t in &mesh.triangles {
            a.triangle(t.map(|v| flat(mesh.points[v as usize])));
        }
        let mut b = Mask::new(size, size);
        for s in strands {
            for w in s.windows(2) {
                let (p, q) = (flat(w[0]), flat(w[1]));
                let n = p.distance(q).ceil().max(1.0) as i32;
                (0..=n).for_each(|i| b.dab(p.lerp(q, i as f32 / n as f32)));
            }
        }
        let (a, b) = (a.shrunk(true).shrunk(false).filled(), b.shrunk(true).shrunk(false).shrunk(false).filled());
        let (mut both, mut any) = (0u32, 0u32);
        a.on.iter().zip(&b.on).for_each(|(x, y)| {
            both += (*x && *y) as u32;
            any += (*x || *y) as u32;
        });
        total += both as f32 / any.max(1) as f32;
        let (ea, eb) = (a.edge(), b.edge());
        gaps(&ea, &eb, size, size, &mut off);
        gaps(&eb, &ea, size, size, &mut off);
    }
    off.sort_by(f32::total_cmp);
    (total / 12.0, off.get(off.len() * 95 / 100).copied().unwrap_or(0.0) * px)
}

/// Strands grown from `groom` for looking at, a few thousand of them, before and after they are pushed off the skin.
pub(crate) fn sample(groom: &Groom, scalp: &Scalp, head: &Head, count: usize, frizz: bool) -> (Fibres, Fibres) {
    let mut g = groom.clone();
    if !frizz {
        g.followers.frizz = 0.0;
        g.followers.flyaways = 0.0;
    }
    let before = fibres(&g, Some(scalp), &FibreOptions { lod: (LOOKED_AT / count.max(1) as f32).min(1.0), ..Default::default() });
    let mut after = before.clone();
    after.push_out(&Context { field: Some(&head.whole), body: Some(&head.body), capsules: &[] });
    (before, after)
}

fn sunk(f: &Fibres, ground: &Ground, scale: f32) -> usize {
    (0..f.count()).filter(|i| {
        let s = f.fibre(*i);
        let root = Vec3::from(s[0]);
        s.iter().map(|p| Vec3::from(*p)).any(|p| p.distance(root) > 0.003 * scale && ground.clear(p) < -0.001 * scale)
    }).count()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn measure(groom: &Groom, scalp: &Scalp, mesh: &Mesh, space: &Space, shell: &Shell, lock: &[u32], names: &[u32], ground: &Ground, count: usize, scale: f32) -> Quality {
    let (before, after) = sample(groom, scalp, ground.head, count, false);
    let strands: Vec<Vec<Vec3>> = (0..after.count()).map(|i| after.fibre(i).iter().map(|p| Vec3::from(*p)).collect()).collect();
    let mut q = Quality { skin_before: sunk(&before, ground, scale), skin: sunk(&after, ground, scale), ..Default::default() };
    (q.outline, q.outline_mm) = outline(mesh, &strands, scale);
    q.outline_mm *= 1000.0;
    let fine = 0.0025 * scale;
    let mut places = Vec::new();
    let mut ways = Vec::new();
    let (mut air, mut all) = (0usize, 0usize);
    for s in &strands {
        for w in s.windows(2) {
            let len = w[0].distance(w[1]);
            let d = (w[1] - w[0]) / len.max(1e-9);
            let n = (len / fine).ceil().max(1.0) as usize;
            for k in 0..n {
                let p = w[0].lerp(w[1], (k as f32 + 0.5) / n as f32);
                places.push(p);
                ways.push(d);
                if places.len() % AIR_EVERY == 0 {
                    all += 1;
                    air += in_air(space, p, 2) as usize;
                }
            }
        }
    }
    q.air = air as f32 / all.max(1) as f32;
    let near = Buckets::new(&places, 0.004 * scale);
    let (mut seen, mut hit) = (0usize, 0usize);
    let mut turn = Vec::new();
    for i in (0..shell.len()).filter(|i| shell.outside[*i]) {
        seen += 1;
        if let Some((j, _)) = near.nearest(&places, shell.place[i], BESIDE * scale) {
            hit += 1;
            if shell.sure[i] > 0.4 {
                turn.push(shell.axis[i].dot(ways[j as usize]).abs().min(1.0).acos().to_degrees());
            }
        }
    }
    q.coverage = hit as f32 / seen.max(1) as f32;
    turn.sort_by(f32::total_cmp);
    q.direction = turn.get(turn.len() / 2).copied().unwrap_or(0.0);
    let index = Buckets::new(&shell.place, 0.006 * scale);
    let (mut told, mut astray) = (0usize, 0usize);
    for (i, s) in strands.iter().enumerate() {
        if let Some((n, _)) = index.nearest(&shell.place, s[s.len() * 4 / 5], 0.005 * scale) {
            told += 1;
            astray += (names.get(after.lock[i] as usize) != Some(&lock[n as usize])) as usize;
        }
    }
    q.mixed = astray as f32 / told.max(1) as f32;
    let roots = Roots::new(scalp, &scalp.density, 0.0);
    q.off_scalp = strands.iter().filter(|s| roots.bind(s[0]).is_none_or(|r| r.1.distance(s[0]) > 0.0005 * scale)).count();
    q
}
