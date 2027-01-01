use glam::{Vec3, Vec3A};

const LEAF: usize = 4;
const DEPTH: usize = 64;
/// The owner of a part of the tree that holds triangles of more than one.
const MANY: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Half {
    lo: Vec3A,
    hi: Vec3A,
    at: u32,
    count: u32,
    owner: u32,
}

const EMPTY: Half = Half { lo: Vec3A::INFINITY, hi: Vec3A::NEG_INFINITY, at: 0, count: 0, owner: MANY };

/// A box tree over triangles, each tagged with its owner, for the nearest hit of a ray. A part of the tree that belongs
/// to one owner alone says so, so a ray that leaves a tooth passes over that whole tooth at once.
#[derive(Clone, Default)]
pub(crate) struct Rays {
    nodes: Vec<[Half; 2]>,
    triangles: Vec<[Vec3A; 3]>,
    owners: Vec<u32>,
}

impl Rays {
    pub fn new(triangles: &[[Vec3; 3]], owners: &[u32]) -> Rays {
        if triangles.is_empty() {
            return Rays::default();
        }
        let triangles: Vec<[Vec3A; 3]> = triangles.iter().map(|t| t.map(Vec3A::from)).collect();
        let middles: Vec<Vec3A> = triangles.iter().map(|t| t[0] + t[1] + t[2]).collect();
        let mut order: Vec<u32> = (0..triangles.len() as u32).collect();
        let mut nodes = vec![[EMPTY; 2]];
        let n = order.len();
        split(&mut nodes, 0, &triangles, owners, &middles, &mut order, 0, n.min(LEAF.max(n / 2)));
        Rays { nodes, triangles: order.iter().map(|t| triangles[*t as usize]).collect(), owners: order.iter().map(|t| owners[*t as usize]).collect() }
    }

    /// The distance to the nearest triangle not owned by `skip` along `dir` (unit) from `origin`, within `reach`.
    pub fn nearest(&self, origin: Vec3, dir: Vec3, reach: f32, skip: u32) -> Option<f32> {
        if self.nodes.is_empty() {
            return None;
        }
        let (o, d) = (Vec3A::from(origin), Vec3A::from(dir));
        let back = d.recip();
        let mut best = reach;
        let mut found = false;
        let mut stack = [(0u32, 0.0f32); DEPTH];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (n, from) = stack[top];
            if from > best {
                continue;
            }
            let pair = &self.nodes[n as usize];
            let enter = [0, 1].map(|k| {
                let h = &pair[k];
                if h.owner == skip {
                    return f32::INFINITY;
                }
                let (a, b) = ((h.lo - o) * back, (h.hi - o) * back);
                let (near, far) = (a.min(b).max_element().max(0.0), a.max(b).min_element().min(best));
                if near <= far { near } else { f32::INFINITY }
            });
            let first = usize::from(enter[1] < enter[0]);
            for k in [first, 1 - first] {
                if pair[k].count == 0 || enter[k] > best {
                    continue;
                }
                for i in pair[k].at as usize..(pair[k].at + pair[k].count) as usize {
                    if self.owners[i] == skip {
                        continue;
                    }
                    if let Some(t) = hit(o, d, &self.triangles[i]).filter(|t| *t < best) {
                        best = t;
                        found = true;
                    }
                }
            }
            for k in [1 - first, first] {
                if pair[k].count == 0 && pair[k].at > 0 && enter[k] <= best {
                    stack[top] = (pair[k].at, enter[k]);
                    top += 1;
                }
            }
        }
        found.then_some(best)
    }
}

#[allow(clippy::too_many_arguments)]
fn split(nodes: &mut Vec<[Half; 2]>, at: usize, triangles: &[[Vec3A; 3]], owners: &[u32], middles: &[Vec3A], order: &mut [u32], from: usize, half: usize) {
    let (lo, hi) = order.iter().fold((Vec3A::INFINITY, Vec3A::NEG_INFINITY), |(a, b), i| (a.min(middles[*i as usize]), b.max(middles[*i as usize])));
    let wide = hi - lo;
    let axis = if wide.x >= wide.y && wide.x >= wide.z { 0 } else if wide.y >= wide.z { 1 } else { 2 };
    if half < order.len() {
        order.select_nth_unstable_by(half, |a, b| middles[*a as usize][axis].total_cmp(&middles[*b as usize][axis]).then(a.cmp(b)));
    }
    let (left, right) = order.split_at_mut(half);
    for (k, (part, from)) in [(left, from), (right, from + half)].into_iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        let first = owners[part[0] as usize];
        let owner = if part.iter().all(|i| owners[*i as usize] == first) { first } else { MANY };
        let (lo, hi) = part.iter().fold((Vec3A::INFINITY, Vec3A::NEG_INFINITY), |(a, b), i| {
            let t = &triangles[*i as usize];
            (a.min(t[0]).min(t[1]).min(t[2]), b.max(t[0]).max(t[1]).max(t[2]))
        });
        let leaf = part.len() <= LEAF;
        let next = nodes.len();
        nodes[at][k] = Half { lo, hi, at: if leaf { from as u32 } else { next as u32 }, count: if leaf { part.len() as u32 } else { 0 }, owner };
        if !leaf {
            nodes.push([EMPTY; 2]);
            let half = part.len() / 2;
            split(nodes, next, triangles, owners, middles, part, from, half);
        }
    }
}

fn hit(o: Vec3A, d: Vec3A, t: &[Vec3A; 3]) -> Option<f32> {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - t[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = e2.dot(q) * inv;
    (dist > 0.0).then_some(dist)
}
