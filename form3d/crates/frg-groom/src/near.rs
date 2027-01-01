use glam::{Vec3, Vec3A};

use crate::scalp::closest_on_triangle;

const LEAF: usize = 4;
const DEPTH: usize = 64;

#[derive(Clone, Copy)]
struct Pair {
    lo: [Vec3A; 2],
    hi: [Vec3A; 2],
    at: [u32; 2],
    count: [u32; 2],
}

const EMPTY: Pair = Pair { lo: [Vec3A::INFINITY; 2], hi: [Vec3A::NEG_INFINITY; 2], at: [0; 2], count: [0; 2] };

/// A bounding box tree over triangles for closest point queries. Each triangle says whether it is of the part that is
/// asked for, so one tree answers for a whole surface and for a part of it.
pub(crate) struct Nearest {
    pairs: Vec<Pair>,
    corners: Vec<[Vec3; 3]>,
    ids: Vec<u32>,
    own: Vec<bool>,
}

fn bounds(boxes: &[(Vec3A, Vec3A)], order: &[u32]) -> (Vec3A, Vec3A) {
    order.iter().fold((Vec3A::INFINITY, Vec3A::NEG_INFINITY), |(lo, hi), t| {
        let (a, b) = boxes[*t as usize];
        (lo.min(a), hi.max(b))
    })
}

impl Nearest {
    pub fn new(points: &[Vec3], triangles: &[[u32; 3]], own: impl Fn(usize) -> bool) -> Nearest {
        let boxes: Vec<(Vec3A, Vec3A)> = triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|v| Vec3A::from(points[v as usize]));
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let middles: Vec<Vec3A> = boxes.iter().map(|(a, b)| *a + *b).collect();
        let mut order: Vec<u32> = (0..triangles.len() as u32).collect();
        let mut pairs = vec![EMPTY];
        let (lo, hi) = bounds(&boxes, &order);
        if order.len() <= LEAF {
            pairs[0] = Pair { lo: [lo, Vec3A::INFINITY], hi: [hi, Vec3A::NEG_INFINITY], at: [0; 2], count: [order.len() as u32, 0] };
        } else {
            split(&mut pairs, 0, &boxes, &middles, &mut order, 0);
        }
        let corners = order.iter().map(|t| triangles[*t as usize].map(|v| points[v as usize])).collect();
        let own = order.iter().map(|t| own(*t as usize)).collect();
        Nearest { pairs, corners, ids: order, own }
    }

    /// The squared distance from `p` to the closest triangle nearer than `within` (squared), its number and whether it is
    /// of the part. With `part`, only triangles of the part count.
    pub fn closest(&self, p: Vec3, within: f32, part: bool) -> Option<(f32, u32, bool)> {
        let q = Vec3A::from(p);
        let mut best = (within, u32::MAX);
        let mut stack = [(0u32, 0.0f32); DEPTH];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (n, far) = stack[top];
            if far > best.0 {
                continue;
            }
            let pair = &self.pairs[n as usize];
            let gap = [0, 1].map(|k| (pair.lo[k] - q).max(q - pair.hi[k]).max(Vec3A::ZERO).length_squared());
            let first = usize::from(gap[1] < gap[0]);
            for k in [first, 1 - first] {
                if gap[k] > best.0 || pair.count[k] == 0 {
                    continue;
                }
                for s in pair.at[k] as usize..(pair.at[k] + pair.count[k]) as usize {
                    if part && !self.own[s] {
                        continue;
                    }
                    let [a, b, c] = self.corners[s];
                    let w = closest_on_triangle(p, a, b, c);
                    let d = (a * w[0] + b * w[1] + c * w[2]).distance_squared(p);
                    if d < best.0 {
                        best = (d, s as u32);
                    }
                }
            }
            for k in [1 - first, first] {
                if gap[k] <= best.0 && pair.count[k] == 0 && pair.at[k] > 0 {
                    stack[top] = (pair.at[k], gap[k]);
                    top += 1;
                }
            }
        }
        (best.1 != u32::MAX).then(|| (best.0, self.ids[best.1 as usize], self.own[best.1 as usize]))
    }
}

fn split(pairs: &mut Vec<Pair>, at: usize, boxes: &[(Vec3A, Vec3A)], middles: &[Vec3A], order: &mut [u32], from: usize) {
    let (lo, hi) = order.iter().fold((Vec3A::INFINITY, Vec3A::NEG_INFINITY), |(a, b), t| (a.min(middles[*t as usize]), b.max(middles[*t as usize])));
    let wide = (hi - lo).to_array();
    let axis = if wide[0] >= wide[1] && wide[0] >= wide[2] { 0 } else if wide[1] >= wide[2] { 1 } else { 2 };
    let half = order.len() / 2;
    order.select_nth_unstable_by(half, |a, b| middles[*a as usize][axis].total_cmp(&middles[*b as usize][axis]).then(a.cmp(b)));
    let (left, right) = order.split_at_mut(half);
    for (k, (part, from)) in [(left, from), (right, from + half)].into_iter().enumerate() {
        let (lo, hi) = bounds(boxes, part);
        pairs[at].lo[k] = lo;
        pairs[at].hi[k] = hi;
        if part.len() <= LEAF {
            pairs[at].at[k] = from as u32;
            pairs[at].count[k] = part.len() as u32;
        } else {
            let next = pairs.len();
            pairs.push(EMPTY);
            pairs[at].at[k] = next as u32;
            split(pairs, next, boxes, middles, part, from);
        }
    }
}
