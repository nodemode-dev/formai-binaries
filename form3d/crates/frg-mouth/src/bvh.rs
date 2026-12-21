use glam::Vec3;

const LEAF: usize = 4;

#[derive(Debug, Clone, Copy)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    left: u32,
    start: u32,
    count: u32,
}

/// A bounding volume hierarchy over triangles, each tagged with its owner, for nearest-hit ray queries.
#[derive(Debug, Clone, Default)]
pub(crate) struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<[Vec3; 3]>,
    owners: Vec<u32>,
}

impl Bvh {
    pub fn new(tris: Vec<[Vec3; 3]>, owners: Vec<u32>) -> Bvh {
        let mut order: Vec<u32> = (0..tris.len() as u32).collect();
        let centers: Vec<Vec3> = tris.iter().map(|t| (t[0] + t[1] + t[2]) / 3.0).collect();
        let mut nodes = Vec::new();
        if !tris.is_empty() {
            build(&mut nodes, &tris, &centers, &mut order, 0, tris.len());
        }
        let tris_sorted = order.iter().map(|i| tris[*i as usize]).collect();
        let owners_sorted = order.iter().map(|i| owners[*i as usize]).collect();
        Bvh { nodes, tris: tris_sorted, owners: owners_sorted }
    }

    /// The distance to the nearest triangle not owned by `skip` along `dir` (unit) from `origin`, within `reach`.
    pub fn nearest(&self, origin: Vec3, dir: Vec3, reach: f32, skip: u32) -> Option<f32> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = Vec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z);
        let mut best = reach;
        let mut found = false;
        let mut stack = vec![0u32];
        while let Some(n) = stack.pop() {
            let node = self.nodes[n as usize];
            if !slab(origin, inv, node.lo, node.hi, best) {
                continue;
            }
            if node.count > 0 {
                for i in node.start..node.start + node.count {
                    if self.owners[i as usize] == skip {
                        continue;
                    }
                    if let Some(t) = hit(origin, dir, &self.tris[i as usize]) {
                        if t < best {
                            best = t;
                            found = true;
                        }
                    }
                }
            } else {
                stack.push(node.left);
                stack.push(node.left + 1);
            }
        }
        found.then_some(best)
    }
}

fn bounds(tris: &[[Vec3; 3]], order: &[u32]) -> (Vec3, Vec3) {
    order.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(lo, hi), i| {
        let t = &tris[*i as usize];
        (lo.min(t[0]).min(t[1]).min(t[2]), hi.max(t[0]).max(t[1]).max(t[2]))
    })
}

const EMPTY: Node = Node { lo: Vec3::ZERO, hi: Vec3::ZERO, left: 0, start: 0, count: 0 };

fn build(nodes: &mut Vec<Node>, tris: &[[Vec3; 3]], centers: &[Vec3], order: &mut [u32], start: usize, end: usize) {
    nodes.push(EMPTY);
    fill(nodes, 0, tris, centers, order, start, end);
}

fn fill(nodes: &mut Vec<Node>, at: usize, tris: &[[Vec3; 3]], centers: &[Vec3], order: &mut [u32], start: usize, end: usize) {
    let (lo, hi) = bounds(tris, &order[start..end]);
    if end - start <= LEAF {
        nodes[at] = Node { lo, hi, left: 0, start: start as u32, count: (end - start) as u32 };
        return;
    }
    let (clo, chi) = order[start..end].iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(a, b), i| (a.min(centers[*i as usize]), b.max(centers[*i as usize])));
    let ext = chi - clo;
    let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
    order[start..end].sort_by(|a, b| centers[*a as usize][axis].total_cmp(&centers[*b as usize][axis]).then(a.cmp(b)));
    let mid = (start + end) / 2;
    let left = nodes.len();
    nodes.push(EMPTY);
    nodes.push(EMPTY);
    nodes[at] = Node { lo, hi, left: left as u32, start: 0, count: 0 };
    fill(nodes, left, tris, centers, order, start, mid);
    fill(nodes, left + 1, tris, centers, order, mid, end);
}

fn slab(o: Vec3, inv: Vec3, lo: Vec3, hi: Vec3, reach: f32) -> bool {
    let t1 = (lo - o) * inv;
    let t2 = (hi - o) * inv;
    let tmin = t1.min(t2).max_element().max(0.0);
    let tmax = t1.max(t2).min_element().min(reach);
    tmin <= tmax
}

fn hit(o: Vec3, d: Vec3, t: &[Vec3; 3]) -> Option<f32> {
    let e1 = t[1] - t[0];
    let e2 = t[2] - t[0];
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
