use glam::Vec3;

const LEAF: usize = 4;

struct Node {
    lo: Vec3,
    hi: Vec3,
    first: u32,
    count: u32,
}

pub(crate) struct Tree {
    nodes: Vec<Node>,
    tris: Vec<[Vec3; 3]>,
    pub id: Vec<u32>,
}

#[derive(Clone, Copy)]
pub(crate) struct Near {
    pub tri: u32,
    pub at: Vec3,
    pub far2: f32,
    pub share: [f32; 3],
}

#[derive(Clone, Copy)]
pub(crate) struct Hit {
    pub far: f32,
    pub front: bool,
}

impl Tree {
    pub fn new(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Tree {
        Tree::of(triangles.iter().enumerate().map(|(i, t)| (i as u32, t.map(|v| Vec3::from(positions[v as usize])))).collect())
    }

    pub fn of(list: Vec<(u32, [Vec3; 3])>) -> Tree {
        let mut order: Vec<u32> = (0..list.len() as u32).collect();
        let mid: Vec<Vec3> = list.iter().map(|(_, t)| (t[0] + t[1] + t[2]) / 3.0).collect();
        let mut nodes = Vec::with_capacity(list.len() / 2 + 1);
        if !list.is_empty() {
            nodes.push(Node { lo: Vec3::ZERO, hi: Vec3::ZERO, first: 0, count: list.len() as u32 });
            let mut stack = vec![0usize];
            while let Some(k) = stack.pop() {
                let (first, count) = (nodes[k].first as usize, nodes[k].count as usize);
                let part = &mut order[first..first + count];
                let (mut lo, mut hi, mut a, mut b) = (Vec3::INFINITY, Vec3::NEG_INFINITY, Vec3::INFINITY, Vec3::NEG_INFINITY);
                for i in part.iter() {
                    for p in list[*i as usize].1 {
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                    a = a.min(mid[*i as usize]);
                    b = b.max(mid[*i as usize]);
                }
                (nodes[k].lo, nodes[k].hi) = (lo, hi);
                if count <= LEAF {
                    continue;
                }
                let d = b - a;
                let axis = if d.x >= d.y && d.x >= d.z { 0 } else if d.y >= d.z { 1 } else { 2 };
                let half = count / 2;
                part.select_nth_unstable_by(half, |x, y| mid[*x as usize][axis].total_cmp(&mid[*y as usize][axis]));
                let left = nodes.len() as u32;
                nodes.push(Node { lo, hi, first: first as u32, count: half as u32 });
                nodes.push(Node { lo, hi, first: (first + half) as u32, count: (count - half) as u32 });
                (nodes[k].first, nodes[k].count) = (left, 0);
                stack.push(left as usize);
                stack.push(left as usize + 1);
            }
        }
        Tree { nodes, tris: order.iter().map(|i| list[*i as usize].1).collect(), id: order.iter().map(|i| list[*i as usize].0).collect() }
    }

    pub fn nearest(&self, p: Vec3, reach: f32) -> Option<Near> {
        let box_far = |n: &Node| (p - p.clamp(n.lo, n.hi)).length_squared();
        let mut best: Option<Near> = None;
        let mut limit = reach * reach;
        let mut stack = [0u32; 64];
        let mut top = usize::from(!self.nodes.is_empty());
        while top > 0 {
            top -= 1;
            let n = &self.nodes[stack[top] as usize];
            if box_far(n) >= limit {
                continue;
            }
            if n.count > 0 {
                for k in n.first..n.first + n.count {
                    let t = &self.tris[k as usize];
                    let (at, share) = closest(p, t);
                    let d = (p - at).length_squared();
                    if d < limit {
                        limit = d;
                        best = Some(Near { tri: self.id[k as usize], at, far2: d, share });
                    }
                }
            } else if top + 2 <= stack.len() {
                let (a, b) = (n.first, n.first + 1);
                let swap = box_far(&self.nodes[a as usize]) < box_far(&self.nodes[b as usize]);
                stack[top] = if swap { b } else { a };
                stack[top + 1] = if swap { a } else { b };
                top += 2;
            }
        }
        best
    }

    pub fn ray(&self, from: Vec3, dir: Vec3, least: f32, most: f32, take: &dyn Fn(u32) -> bool) -> Option<Hit> {
        let inv = dir.recip();
        let mut best: Option<Hit> = None;
        let mut limit = most;
        let mut stack = [0u32; 64];
        let mut top = usize::from(!self.nodes.is_empty());
        while top > 0 {
            top -= 1;
            let n = &self.nodes[stack[top] as usize];
            let (a, b) = ((n.lo - from) * inv, (n.hi - from) * inv);
            let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
            if near > far || far < least || near > limit {
                continue;
            }
            if n.count > 0 {
                for k in n.first..n.first + n.count {
                    let [a, b, c] = self.tris[k as usize];
                    let (e1, e2) = (b - a, c - a);
                    let h = dir.cross(e2);
                    let det = e1.dot(h);
                    if det.abs() < 1e-18 {
                        continue;
                    }
                    let s = (from - a) / det;
                    let u = s.dot(h);
                    let q = s.cross(e1);
                    let v = dir.dot(q);
                    let t = e2.dot(q);
                    if u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 && t > least && t < limit && take(self.id[k as usize]) {
                        limit = t;
                        best = Some(Hit { far: t, front: det > 0.0 });
                    }
                }
            } else if top + 2 <= stack.len() {
                stack[top] = n.first;
                stack[top + 1] = n.first + 1;
                top += 2;
            }
        }
        best
    }
}

fn closest(p: Vec3, t: &[Vec3; 3]) -> (Vec3, [f32; 3]) {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-30);
        return (a + ab * v, [1.0 - v, v, 0.0]);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-30);
        return (a + ac * w, [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-30);
        return (b + (c - b) * w, [0.0, 1.0 - w, w]);
    }
    let sum = va + vb + vc;
    if sum.abs() < 1e-30 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let (v, w) = (vb / sum, vc / sum);
    (a + ab * v + ac * w, [1.0 - v - w, v, w])
}
