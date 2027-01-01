use frg_groom::{closest_on_triangle, hash, resample, Binding, Guide, Rng, Scalp, Tint, MAX_GUIDES, SAMPLES};
use glam::Vec3;

use crate::flow::Shell;
use crate::lines::Line;
use crate::space::{Buckets, Ground, Space, HAIR};

const INSET: f32 = 0.0012;
const CLEAR: f32 = 0.002;
const SHORTEST: f32 = 0.008;
const EVEN: f32 = 0.3;
const TIGHT: f32 = 0.0045;

/// Finds the scalp triangle nearest a place by looking only round its nearest points.
pub(crate) struct Roots<'a> {
    scalp: &'a Scalp,
    near: Buckets,
    of: Vec<u32>,
    start: Vec<u32>,
    places: Vec<Vec3>,
    ids: Vec<u32>,
}

impl<'a> Roots<'a> {
    /// Over the points whose density is over `least`.
    pub fn new(scalp: &'a Scalp, density: &[f32], least: f32) -> Roots<'a> {
        let ids: Vec<u32> = (0..scalp.positions.len() as u32).filter(|v| density[*v as usize] > least).collect();
        let places: Vec<Vec3> = ids.iter().map(|v| scalp.positions[*v as usize]).collect();
        let mut start = vec![0u32; scalp.positions.len() + 1];
        scalp.triangles.iter().flatten().for_each(|v| start[*v as usize + 1] += 1);
        for i in 0..scalp.positions.len() {
            start[i + 1] += start[i];
        }
        let mut next = start.clone();
        let mut of = vec![0u32; scalp.triangles.len() * 3];
        for (i, t) in scalp.triangles.iter().enumerate() {
            for v in t {
                of[next[*v as usize] as usize] = i as u32;
                next[*v as usize] += 1;
            }
        }
        Roots { scalp, near: Buckets::new(&places, 0.006), of, start, places, ids }
    }

    pub fn bind(&self, p: Vec3) -> Option<(Binding, Vec3)> {
        let (_, d) = self.near.nearest(&self.places, p, 0.6)?;
        let mut tris = Vec::new();
        self.near.around(p, (d * 1.05).max(0.004), |i| {
            if self.places[i as usize].distance(p) <= d * 1.1 + 0.004 {
                let v = self.ids[i as usize] as usize;
                tris.extend_from_slice(&self.of[self.start[v] as usize..self.start[v + 1] as usize]);
            }
        });
        tris.sort_unstable();
        tris.dedup();
        let mut best: Option<(f32, Binding, Vec3)> = None;
        for t in tris {
            let [a, b, c] = self.scalp.triangles[t as usize].map(|v| self.scalp.positions[v as usize]);
            let w = closest_on_triangle(p, a, b, c);
            let q = a * w[0] + b * w[1] + c * w[2];
            let e = q.distance_squared(p);
            if best.as_ref().is_none_or(|b| e < b.0) {
                best = Some((e, Binding { triangle: t, bary: w }, q));
            }
        }
        best.map(|b| (b.1, b.2))
    }
}

/// Everything the guides of one zone are made from.
pub(crate) struct Maker<'a> {
    pub space: &'a Space,
    pub shell: &'a Shell,
    pub ground: &'a Ground<'a>,
    pub scalp: &'a Scalp,
    pub growth: &'a [f32],
    pub lock: &'a [u32],
    pub scale: f32,
    pub fill: f32,
    pub points: usize,
    pub coloured: bool,
}

/// A guide before it is bound: its path at working resolution, and the line it came from.
pub(crate) struct Path {
    pub guide: Guide,
    pub dense: Vec<Vec3>,
    pub line: Line,
}

/// How much of the scalp's hair the mesh shows (0 to 1 per scalp point): 1 where the space right over the skin is
/// hair, smoothed over the neighbours.
pub(crate) fn growth(space: &Space, scalp: &Scalp) -> Vec<f32> {
    let n = scalp.positions.len();
    let mut g = vec![0.0f32; n];
    for v in 0..n {
        if scalp.density[v] > 0.0 {
            let (p, d) = (scalp.positions[v], scalp.normals[v]);
            let hit = [1.3, 2.0, 2.8].iter().filter(|k| space.kind_at(p + d * (**k * space.h)) == HAIR).count();
            g[v] = if hit >= 2 { 1.0 } else { 0.0 };
        }
    }
    for _ in 0..3 {
        let mut sum = vec![(0.0f32, 0.0f32); n];
        for t in &scalp.triangles {
            let m = t.iter().map(|v| g[*v as usize]).sum::<f32>();
            t.iter().for_each(|v| {
                sum[*v as usize].0 += m;
                sum[*v as usize].1 += 3.0;
            });
        }
        for v in 0..n {
            if sum[v].1 > 0.0 {
                g[v] = 0.5 * g[v] + 0.5 * sum[v].0 / sum[v].1;
            }
        }
    }
    g.iter().map(|x| ((x - 0.25) / 0.5).clamp(0.0, 1.0)).collect()
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Maker<'_> {
    fn node_over(&self, root: Vec3, normal: Vec3) -> Option<usize> {
        let half = 0.5 * self.space.h;
        let mut t = 2.0 * self.space.h;
        while t < 0.12 * self.scale && self.space.kind_at(root + normal * t) == HAIR {
            t += half;
        }
        let p = root + normal * t;
        let c = self.space.cell(p);
        for r in 1..=4i32 {
            let mut best: Option<(f32, usize)> = None;
            for z in -r..=r {
                for y in -r..=r {
                    for x in -r..=r {
                        let n = self.space.index([c[0] + x, c[1] + y, c[2] + z]).map_or(u32::MAX, |i| self.shell.node[i]);
                        if n == u32::MAX || !self.shell.outside[n as usize] {
                            continue;
                        }
                        let d = self.shell.place[n as usize].distance_squared(p);
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, n as usize));
                        }
                    }
                }
            }
            if best.is_some() {
                return best.map(|b| b.1);
            }
        }
        None
    }

    /// The guide that grows at `root` and joins `line` at step `from`, lying `layer` of the way in (0 on the outside,
    /// 1 on the inner wall).
    fn lay(&self, line: &Line, from: usize, root: (Binding, Vec3), layer: f32, rng: &mut Rng) -> Option<Path> {
        let s = self.scale;
        let n = line.len();
        if from + 2 >= n {
            return None;
        }
        let whole = (n - 1 - from) as f32 * line.step;
        if whole < SHORTEST * s {
            return None;
        }
        let thick = line.depth[from..(from + 20).min(n)].iter().copied().fold(0.0f32, f32::max);
        let rise = (0.03 * s).max(2.2 * thick).max(0.18 * whole).min(0.6 * whole);
        let gap = {
            let foot = line.at[from] + line.inward[from] * line.depth[from];
            root.1 - foot
        };
        let fade = (0.03 * s).max(1.5 * gap.length()).min(0.8 * whole);
        let mut path = Vec::with_capacity(n - from);
        for i in from..n {
            let t = (i - from) as f32 * line.step;
            let u = (1.0 - t / rise).clamp(0.0, 1.0);
            let deep = layer + (1.0 - layer) * u * u;
            let d = line.depth[i];
            let inset = (INSET * s).min(0.5 * d);
            let at = line.at[i] + line.inward[i] * (inset + (d - inset) * deep).min(d);
            path.push(at + gap * (1.0 - ease(t / fade)));
        }
        path[0] = root.1;
        let m = self.points.max(SAMPLES);
        let mut path = resample(&path, m);
        for round in 0..6 {
            let old = path.clone();
            for i in 1..m - 1 {
                path[i] = old[i] * 0.5 + (old[i - 1] + old[i + 1]) * 0.25;
            }
            for q in path.iter_mut().skip(1) {
                let d = self.ground.clear(*q);
                if d < CLEAR * s {
                    *q += self.ground.out(*q).0 * (CLEAR * s - d) * if round < 5 { 0.7 } else { 1.0 };
                }
            }
        }
        if path.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let end = line.scalp_end().map_or(0.0, |(_, b)| b.saturating_sub(from) as f32 * line.step);
        let hold = (end / whole).clamp(0.05, 0.9);
        let mut g = Guide::new(root.0, &resample(&path, SAMPLES), self.lock_of(line, from), hold);
        g.stagger = rng.range(0.12, 0.3);
        if self.coloured {
            let at = |a: f32, b: f32| -> Tint {
                let (a, b) = (from + ((n - 1 - from) as f32 * a) as usize, from + ((n - 1 - from) as f32 * b) as usize);
                let mut c = Vec3::ZERO;
                let mut k = 0.0;
                for p in &line.at[a..=b.min(n - 1)] {
                    if let Some(q) = self.space.index(self.space.cell(*p)).map(|i| self.shell.node[i]).filter(|q| *q != u32::MAX) {
                        c += self.shell.colour[q as usize];
                        k += 1.0;
                    }
                }
                if k > 0.0 { Tint { colour: (c / k).to_array(), weight: 0.65 } } else { Tint::default() }
            };
            g.tint = [at(0.0, 0.3), at(0.3, 0.7), at(0.7, 1.0), Tint::default()];
        }
        Some(Path { guide: g, dense: path, line: line.clone() })
    }

    fn lock_of(&self, line: &Line, from: usize) -> u32 {
        let n = line.len();
        let a = from + (n - from) * 2 / 5;
        let mut seen: Vec<(u32, u32)> = Vec::new();
        for p in line.at[a.min(n - 1)..].iter().step_by(2) {
            let Some(k) = self.space.index(self.space.cell(*p)).map(|i| self.shell.node[i]).filter(|q| *q != u32::MAX) else { continue };
            let l = self.lock[k as usize];
            match seen.iter_mut().find(|s| s.0 == l) {
                Some(s) => s.1 += 1,
                None => seen.push((l, 1)),
            }
        }
        seen.iter().fold((0, 0), |m, s| if s.1 > m.1 { *s } else { m }).0
    }

    /// Up to `most` guides: one from each of a set of roots spread evenly over the scalp the hair covers, then more
    /// through whatever part of the outside is farthest from every guide.
    pub fn guides(&self, most: usize, seed: u64) -> Vec<Path> {
        let most = most.clamp(8, MAX_GUIDES);
        let mut thin = self.scalp.clone();
        thin.density.iter_mut().zip(self.growth).for_each(|(d, g)| *d *= g);
        let roots = Roots::new(self.scalp, &thin.density, 0.05);
        let mut out: Vec<Path> = Vec::new();
        let mut placed: Vec<Vec3> = Vec::new();
        for (k, b) in thin.sample((most as f32 * EVEN) as usize, hash(seed, 0xA0)).into_iter().enumerate() {
            let mut rng = Rng::derive(hash(seed, 0xA1), k as u64);
            let (p, n) = (thin.point(&b), thin.normal(&b));
            let Some(node) = self.node_over(p, n) else { continue };
            let line = Line::through(self.shell, self.space, self.ground, node, self.scale);
            let share = line.scalp_end().map_or(0.3, |(a, e)| (line.start.saturating_sub(a) as f32 / (e - a).max(1) as f32).clamp(0.0, 1.0));
            let layer = (0.75 * self.fill * share.powf(1.4) * rng.range(0.8, 1.2)).clamp(0.0, 0.95);
            if let Some(path) = self.lay(&line, line.start, (b, p), layer, &mut rng) {
                placed.push(p);
                out.push(path);
            }
        }
        self.cover(&mut out, &mut placed, &roots, most, TIGHT * self.scale, seed);
        out
    }

    /// Adds guides through the outside point farthest from every guide until all are within `tight`, or `most`.
    pub fn cover(&self, out: &mut Vec<Path>, placed: &mut Vec<Vec3>, roots: &Roots, most: usize, tight: f32, seed: u64) {
        let reach = 0.03 * self.scale;
        let shell = self.shell;
        let index = Buckets::new(&shell.place, 0.01 * self.scale);
        let mut gap: Vec<f32> = shell.outside.iter().map(|o| if *o { reach } else { 0.0 }).collect();
        let near = |path: &[Vec3], gap: &mut Vec<f32>| {
            for p in path {
                index.around(*p, 0.012 * self.scale, |i| {
                    let d = shell.place[i as usize].distance(*p);
                    gap[i as usize] = gap[i as usize].min(d);
                });
            }
        };
        out.iter().for_each(|g| near(&g.dense, &mut gap));
        let mut tries = 0;
        while out.len() < most && tries < 8 * most {
            tries += 1;
            let (node, far) = gap.iter().enumerate().fold((0, 0.0f32), |m, (i, g)| if *g > m.1 { (i, *g) } else { m });
            if far < tight {
                break;
            }
            let mut line = Line::through(shell, self.space, self.ground, node, self.scale);
            if line.scalp_end().is_none() {
                let hung = out.iter().filter_map(|p| line.hung(&p.line, self.scale)).reduce(|a, b| if b.1 < a.1 { b } else { a });
                match hung {
                    Some((l, _)) if line.away(shell, self.space) => line = l,
                    None if line.away(shell, self.space) => {}
                    _ => {
                        gap[node] = 0.0;
                        continue;
                    }
                }
            }
            let mut rng = Rng::derive(hash(seed, 0xB7), tries as u64);
            let made = self.seat(&line, placed, roots).and_then(|(from, root)| {
                let layer = 0.12 * self.fill * rng.unit();
                self.lay(&line, from, root, layer, &mut rng).map(|p| (p, root.1))
            });
            match made {
                Some((path, root)) => {
                    near(&path.dense, &mut gap);
                    placed.push(root);
                    out.push(path);
                }
                None => {
                    let _ = far;
                }
            }
            index.around(shell.place[node], 0.3 * tight.max(0.004), |i| {
                if shell.place[i as usize].distance(shell.place[node]) < 0.5 * tight {
                    gap[i as usize] = 0.0;
                }
            });
            gap[node] = 0.0;
        }
    }

    /// Where a line may take root: the place under its scalp run that is farthest from the roots already there, or
    /// the scalp nearest its top.
    fn seat(&self, line: &Line, placed: &[Vec3], roots: &Roots) -> Option<(usize, (Binding, Vec3))> {
        if let Some((a, b)) = line.scalp_end() {
            let b = b.min(line.start.saturating_sub((0.02 * self.scale / line.step) as usize).max(a));
            let mut best: Option<(f32, usize, (Binding, Vec3))> = None;
            for i in (a..=b).step_by(4) {
                let foot = line.at[i] + line.inward[i] * line.depth[i];
                let Some(r) = roots.bind(foot) else { continue };
                if r.1.distance(foot) > 0.012 * self.scale {
                    continue;
                }
                let free = placed.iter().map(|q| q.distance_squared(r.1)).fold(f32::INFINITY, f32::min).sqrt();
                if best.as_ref().is_none_or(|x| free > x.0) {
                    best = Some((free, i, r));
                }
            }
            if let Some((_, i, r)) = best {
                return Some((i, r));
            }
        }
        let r = roots.bind(*line.at.first()?)?;
        (r.1.distance(line.at[0]) < 0.14 * self.scale).then_some((0, r))
    }
}
