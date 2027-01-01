use glam::Vec3;

const LEAF: usize = 6;

/// Where a point lies on a surface: the triangle, its three shares, the place itself and how far off it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Near {
    pub triangle: u32,
    pub share: [f32; 3],
    pub at: Vec3,
    pub far: f32,
}

struct Box3 {
    lo: Vec3,
    hi: Vec3,
    from: u32,
    count: u32,
    next: u32,
}

/// Triangles in nested boxes, for the nearest one that a caller allows.
pub struct Tree {
    boxes: Vec<Box3>,
    order: Vec<u32>,
    corners: Vec<[Vec3; 3]>,
}

pub(crate) fn closest(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-30);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-30);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-30);
        return [0.0, 1.0 - w, w];
    }
    let all = (va + vb + vc).max(1e-30);
    [va / all, vb / all, vc / all]
}

fn off(p: Vec3, b: &Box3) -> f32 {
    (b.lo - p).max(p - b.hi).max(Vec3::ZERO).length_squared()
}

impl Tree {
    pub fn new(points: &[Vec3], triangles: &[[u32; 3]]) -> Tree {
        let corners: Vec<[Vec3; 3]> = triangles.iter().map(|t| t.map(|v| points[v as usize])).collect();
        let middle: Vec<Vec3> = corners.iter().map(|c| (c[0] + c[1] + c[2]) / 3.0).collect();
        let mut order: Vec<u32> = (0..corners.len() as u32).collect();
        let mut boxes = Vec::new();
        if !order.is_empty() {
            let end = order.len();
            split(&corners, &middle, &mut order, 0, end, &mut boxes);
        }
        Tree { boxes, order, corners }
    }

    pub fn near(&self, p: Vec3, reach: f32, allowed: impl Fn(u32) -> bool) -> Option<Near> {
        let mut best: Option<Near> = None;
        let mut most = reach * reach;
        let mut stack = [0u32; 64];
        let mut top = usize::from(!self.boxes.is_empty());
        while top > 0 {
            top -= 1;
            let k = stack[top] as usize;
            let b = &self.boxes[k];
            if off(p, b) > most {
                continue;
            }
            if b.count > 0 {
                for t in &self.order[b.from as usize..(b.from + b.count) as usize] {
                    let [x, y, z] = self.corners[*t as usize];
                    let share = closest(p, x, y, z);
                    let at = x * share[0] + y * share[1] + z * share[2];
                    let d = at.distance_squared(p);
                    if d <= most && allowed(*t) {
                        most = d;
                        best = Some(Near { triangle: *t, share, at, far: d.sqrt() });
                    }
                }
                continue;
            }
            let (l, r) = (k as u32 + 1, b.next);
            let (near, far) = if off(p, &self.boxes[l as usize]) < off(p, &self.boxes[r as usize]) { (l, r) } else { (r, l) };
            stack[top] = far;
            stack[top + 1] = near;
            top += 2;
        }
        best
    }
}

fn split(corners: &[[Vec3; 3]], middle: &[Vec3], order: &mut [u32], from: usize, to: usize, boxes: &mut Vec<Box3>) {
    let (mut lo, mut hi, mut clo, mut chi) = (Vec3::INFINITY, Vec3::NEG_INFINITY, Vec3::INFINITY, Vec3::NEG_INFINITY);
    for t in &order[from..to] {
        for c in corners[*t as usize] {
            lo = lo.min(c);
            hi = hi.max(c);
        }
        clo = clo.min(middle[*t as usize]);
        chi = chi.max(middle[*t as usize]);
    }
    let at = boxes.len();
    let wide = chi - clo;
    let leaf = to - from <= LEAF || wide.max_element() <= 0.0;
    boxes.push(Box3 { lo, hi, from: from as u32, count: if leaf { (to - from) as u32 } else { 0 }, next: 0 });
    if leaf {
        return;
    }
    let axis = if wide.x >= wide.y && wide.x >= wide.z { 0 } else if wide.y >= wide.z { 1 } else { 2 };
    let half = (to - from) / 2;
    order[from..to].select_nth_unstable_by(half, |a, b| middle[*a as usize][axis].total_cmp(&middle[*b as usize][axis]));
    split(corners, middle, order, from, from + half, boxes);
    boxes[at].next = boxes.len() as u32;
    split(corners, middle, order, from + half, to, boxes);
}
