use glam::{Vec3, Vec3A, Vec4};

const DEPTH: usize = 96;
const LEAF: u32 = 1 << 31;
/// The tag of a part of the tree whose triangles do not all have the same one.
const MANY: u32 = u32::MAX;
const NONE: u32 = u32::MAX;
const SPARE: f32 = 1.000_001;
const FLAT: f32 = 1e-14;
const BINS: usize = 16;
const TIGHT_DEPTH: usize = 20;

type Three = [Vec4; 3];

/// Four boxes side by side, each of a further node or of four triangles.
#[derive(Clone, Copy)]
struct Node {
    lo: Three,
    hi: Three,
    at: [u32; 4],
    tag: [u32; 4],
    full: u32,
}

const EMPTY: Node = Node { lo: [Vec4::INFINITY; 3], hi: [Vec4::NEG_INFINITY; 3], at: [0; 4], tag: [MANY; 4], full: 0 };

#[derive(Clone, Copy)]
struct Four {
    a: Three,
    ab: Three,
    ac: Three,
    id: [u32; 4],
    tag: [u32; 4],
    full: u32,
}

/// The triangles of a surface in boxes of boxes, four at a time, for the nearest hit of a ray and the closest triangle
/// to a point. Each triangle carries a tag, so a question can leave one tag out or ask for one alone.
#[derive(Clone, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    fours: Vec<Four>,
}

/// The closest triangle to a point: the squared distance to it, its number and its tag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Closest {
    pub squared: f32,
    pub triangle: u32,
    pub tag: u32,
}

fn dot(a: &Three, b: &Three) -> Vec4 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: &Three, b: &Three) -> Three {
    [a[1] * b[2] - b[1] * a[2], a[2] * b[0] - b[2] * a[0], a[0] * b[1] - b[0] * a[1]]
}

fn less(a: &Three, b: &Three) -> Three {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// What is left of `p` after `t` of `along`, as a squared length.
fn beside(p: &Three, along: &Three, t: Vec4) -> Vec4 {
    let d = [p[0] - along[0] * t, p[1] - along[1] * t, p[2] - along[2] * t];
    dot(&d, &d)
}

fn lanes(v: Vec3) -> Three {
    v.to_array().map(Vec4::splat)
}

fn only(tags: &[u32; 4], full: u32, keep: impl Fn(u32) -> bool) -> u32 {
    (0..4).fold(0, |m, k| if full & 1 << k != 0 && keep(tags[k]) { m | 1 << k } else { m })
}

/// The boxes of `open` in the order of `near`: how near each is, with its number in the two lowest bits; `NONE` after
/// the last.
#[inline(always)]
fn ordered(near: Vec4, open: u32) -> [u32; 4] {
    let near = near.to_array();
    let [a, b, c, d]: [u32; 4] = std::array::from_fn(|k| if open >> k & 1 == 1 { near[k].to_bits() & !3 | k as u32 } else { NONE });
    let (a, b, c, d) = (a.min(b), a.max(b), c.min(d), c.max(d));
    let (a, c, b, d) = (a.min(c), a.max(c), b.min(d), b.max(d));
    [a, b.min(c), b.max(c), d]
}

impl Tree {
    /// The boxes are chosen for the least a ray or a point will meet of them.
    pub fn new(triangles: &[[Vec3; 3]], tag: impl Fn(usize) -> u32) -> Tree {
        let mut out = Tree::default();
        if triangles.is_empty() {
            return out;
        }
        out.nodes.reserve(triangles.len() / 10 + 1);
        out.fours.reserve(triangles.len() / 4 + 1);
        let boxes = triangles.iter().map(|t| {
            let [a, b, c] = t.map(Vec3A::from);
            (a.min(b).min(c), a.max(b).max(c))
        });
        let held = Held { triangles, middles: triangles.iter().map(|t| t[0] + t[1] + t[2]).collect(), boxes: boxes.collect(), tag };
        out.grow(&held, &mut (0..triangles.len() as u32).collect::<Vec<u32>>(), 0);
        out
    }

    fn grow<T: Fn(usize) -> u32>(&mut self, held: &Held<T>, order: &mut [u32], deep: usize) -> u32 {
        let me = self.nodes.len();
        self.nodes.push(EMPTY);
        let two = |order| if deep < TIGHT_DEPTH { held.parted(order) } else { held.halved(order) };
        let (left, right) = two(order);
        let ((a, b), (c, d)) = (two(left), two(right));
        for (k, part) in [a, b, c, d].into_iter().enumerate().filter(|(_, p)| !p.is_empty()) {
            let first = (held.tag)(part[0] as usize);
            let same = part.iter().all(|t| (held.tag)(*t as usize) == first);
            let (lo, hi) = part.iter().map(|t| held.boxes[*t as usize]).fold((Vec3A::INFINITY, Vec3A::NEG_INFINITY), |(l, h), b| (l.min(b.0), h.max(b.1)));
            let at = if part.len() <= 4 {
                self.fours.push(held.four(part));
                LEAF | (self.fours.len() - 1) as u32
            } else {
                self.grow(held, part, deep + 1)
            };
            let n = &mut self.nodes[me];
            (0..3).for_each(|i| (n.lo[i][k], n.hi[i][k]) = (lo[i], hi[i]));
            (n.at[k], n.tag[k]) = (at, if same { first } else { MANY });
            n.full |= 1 << k;
        }
        me as u32
    }

    /// How far along `way` (a unit vector) from `from` the nearest triangle is, within `reach`; triangles tagged `skip`
    /// are not there.
    pub fn ray(&self, from: Vec3, way: Vec3, reach: f32, skip: Option<u32>) -> Option<f32> {
        let mut hint = NONE;
        self.ray_by(from, way, reach, skip, &mut hint)
    }

    /// As `ray`. `hint` is where a ray close to this one met the surface, and holds where this one did after: it makes
    /// the search shorter and never changes the answer.
    pub fn ray_by(&self, from: Vec3, way: Vec3, reach: f32, skip: Option<u32>, hint: &mut u32) -> Option<f32> {
        if self.nodes.is_empty() {
            return None;
        }
        let (o, d, back) = (lanes(from), lanes(way), lanes(way.recip()));
        let mut best = reach;
        let mut found = NONE;
        if let Some(t) = self.fours.get(*hint as usize).and_then(|f| f.hit(&o, &d, best, skip)) {
            (best, found) = (t, *hint);
        }
        let mut stack = [(0u32, 0.0f32); DEPTH];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (at, from) = stack[top];
            if from > best {
                continue;
            }
            let n = &self.nodes[at as usize];
            let (mut near, mut far) = (Vec4::ZERO, Vec4::splat(best));
            for k in 0..3 {
                let (a, b) = ((n.lo[k] - o[k]) * back[k], (n.hi[k] - o[k]) * back[k]);
                near = a.min(b).max(near);
                far = a.max(b).min(far);
            }
            let mut open = near.cmple(far * SPARE).bitmask() & n.full;
            if let (Some(s), true) = (skip, open != 0) {
                open = only(&n.tag, open, |t| t != s);
            }
            let next = ordered(near, open);
            for key in next.into_iter().take_while(|k| *k != NONE) {
                let at = n.at[(key & 3) as usize];
                if at & LEAF != 0 && f32::from_bits(key & !3) <= best {
                    if let Some(t) = self.fours[(at & !LEAF) as usize].hit(&o, &d, best, skip) {
                        (best, found) = (t, at & !LEAF);
                    }
                }
            }
            for key in next.into_iter().rev().filter(|k| *k != NONE) {
                let (at, from) = (n.at[(key & 3) as usize], f32::from_bits(key & !3));
                if at & LEAF == 0 && from <= best {
                    stack[top] = (at, from);
                    top += 1;
                }
            }
        }
        *hint = found;
        (found != NONE).then_some(best)
    }

    /// The closest triangle to `p` nearer than `within` (squared); with `own`, of those with that tag alone.
    pub fn closest(&self, p: Vec3, within: f32, own: Option<u32>) -> Option<Closest> {
        if self.nodes.is_empty() {
            return None;
        }
        let at = lanes(p);
        let mut best = Closest { squared: within, triangle: u32::MAX, tag: MANY };
        let mut stack = [(0u32, 0.0f32); DEPTH];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (node, far) = stack[top];
            if far > best.squared {
                continue;
            }
            let n = &self.nodes[node as usize];
            let gap = [0, 1, 2].map(|k| (n.lo[k] - at[k]).max(at[k] - n.hi[k]).max(Vec4::ZERO));
            let gap = dot(&gap, &gap);
            let mut open = gap.cmple(Vec4::splat(best.squared)).bitmask() & n.full;
            if let (Some(own), true) = (own, open != 0) {
                open = only(&n.tag, open, |t| t == own || t == MANY);
            }
            let next = ordered(gap, open);
            for key in next.into_iter().take_while(|k| *k != NONE) {
                let of = n.at[(key & 3) as usize];
                if of & LEAF != 0 && f32::from_bits(key & !3) <= best.squared {
                    let f = &self.fours[(of & !LEAF) as usize];
                    let d = f.squared(&at);
                    let mut on = d.cmplt(Vec4::splat(best.squared)).bitmask() & f.full;
                    if let (Some(own), true) = (own, on != 0) {
                        on = only(&f.tag, on, |t| t == own);
                    }
                    while on != 0 {
                        let i = on.trailing_zeros() as usize;
                        on &= on - 1;
                        if d[i] < best.squared {
                            best = Closest { squared: d[i], triangle: f.id[i], tag: f.tag[i] };
                        }
                    }
                }
            }
            for key in next.into_iter().rev().filter(|k| *k != NONE) {
                let (of, gap) = (n.at[(key & 3) as usize], f32::from_bits(key & !3));
                if of & LEAF == 0 && gap <= best.squared {
                    stack[top] = (of, gap);
                    top += 1;
                }
            }
        }
        (best.triangle != u32::MAX).then_some(best)
    }
}

/// What a tree is grown from.
struct Held<'a, T> {
    triangles: &'a [[Vec3; 3]],
    middles: Vec<Vec3>,
    boxes: Vec<(Vec3A, Vec3A)>,
    tag: T,
}

impl Four {
    /// How far along `d` from `o` the nearest of the triangles is, where it is nearer than `best`.
    #[inline(always)]
    fn hit(&self, o: &Three, d: &Three, best: f32, skip: Option<u32>) -> Option<f32> {
        let p = cross(d, &self.ac);
        let det = dot(&self.ab, &p);
        let inv = det.recip();
        let s = less(o, &self.a);
        let u = dot(&s, &p) * inv;
        let q = cross(&s, &self.ab);
        let v = dot(d, &q) * inv;
        let t = dot(&self.ac, &q) * inv;
        let zero = Vec4::ZERO;
        let on = det.abs().cmpge(Vec4::splat(FLAT)) & u.cmpge(zero) & v.cmpge(zero) & (u + v).cmple(Vec4::ONE) & t.cmpgt(zero) & t.cmplt(Vec4::splat(best));
        let mut on = on.bitmask() & self.full;
        if let (Some(s), true) = (skip, on != 0) {
            on = only(&self.tag, on, |t| t != s);
        }
        let mut near = None;
        while on != 0 {
            let t = t[on.trailing_zeros() as usize];
            near = Some(near.map_or(t, |n: f32| n.min(t)));
            on &= on - 1;
        }
        near
    }

    /// The squared distance from a point to each of the triangles: to its plane where the point lies over it, else to the
    /// nearest of its edges.
    fn squared(&self, p: &Three) -> Vec4 {
        let (ab, ac) = (&self.ab, &self.ac);
        let least = Vec4::splat(f32::MIN_POSITIVE);
        let share = |a: Vec4, b: Vec4| (a / b.max(least)).clamp(Vec4::ZERO, Vec4::ONE);
        let ap = less(p, &self.a);
        let (d1, d2) = (dot(ab, &ap), dot(ac, &ap));
        let (bb, cc, bc) = (dot(ab, ab), dot(ac, ac), dot(ab, ac));
        let (bp, side) = (less(&ap, ab), less(ac, ab));
        let edge = beside(&ap, ab, share(d1, bb)).min(beside(&ap, ac, share(d2, cc))).min(beside(&bp, &side, share(dot(&bp, &side), dot(&side, &side))));
        let whole = bb * cc - bc * bc;
        let (v, w) = ((cc * d1 - bc * d2) / whole, (bb * d2 - bc * d1) / whole);
        let over = v.cmpge(Vec4::ZERO) & w.cmpge(Vec4::ZERO) & (v + w).cmple(Vec4::ONE) & whole.cmpgt(Vec4::ZERO);
        let flat = [0, 1, 2].map(|k| ap[k] - ab[k] * v - ac[k] * w);
        Vec4::select(over, dot(&flat, &flat).min(edge), edge)
    }
}

impl<T: Fn(usize) -> u32> Held<'_, T> {
    fn four(&self, part: &[u32]) -> Four {
        let zero = [Vec4::ZERO; 3];
        let mut f = Four { a: zero, ab: zero, ac: zero, id: [0; 4], tag: [MANY; 4], full: (1 << part.len()) - 1 };
        for (k, t) in part.iter().enumerate() {
            let [a, b, c] = self.triangles[*t as usize];
            for i in 0..3 {
                (f.a[i][k], f.ab[i][k], f.ac[i][k]) = (a[i], b[i] - a[i], c[i] - a[i]);
            }
            (f.id[k], f.tag[k]) = (*t, (self.tag)(*t as usize));
        }
        f
    }

    /// `order` in two along its longest side, the first a whole number of fours.
    fn halved<'a>(&self, order: &'a mut [u32]) -> (&'a mut [u32], &'a mut [u32]) {
        let half = order.len().div_ceil(4).div_ceil(2) * 4;
        if half >= order.len() {
            return order.split_at_mut(order.len());
        }
        let (lo, hi) = order.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), t| (a.min(self.middles[*t as usize]), b.max(self.middles[*t as usize])));
        let wide = hi - lo;
        let axis = if wide.x >= wide.y && wide.x >= wide.z { 0 } else if wide.y >= wide.z { 1 } else { 2 };
        order.select_nth_unstable_by(half, |a, b| self.middles[*a as usize][axis].total_cmp(&self.middles[*b as usize][axis]).then(a.cmp(b)));
        order.split_at_mut(half)
    }

    /// `order` in two where the two boxes, each by its surface and how many fours it holds, cost a ray the least.
    fn parted<'a>(&self, order: &'a mut [u32]) -> (&'a mut [u32], &'a mut [u32]) {
        if order.len() <= 4 {
            return self.halved(order);
        }
        let none = (Vec3A::INFINITY, Vec3A::NEG_INFINITY, 0usize);
        let join = |a: (Vec3A, Vec3A, usize), b: (Vec3A, Vec3A, usize)| (a.0.min(b.0), a.1.max(b.1), a.2 + b.2);
        let cost = |b: (Vec3A, Vec3A, usize)| {
            let d = b.1 - b.0;
            if b.2 == 0 { 0.0 } else { (d.x * d.y + d.y * d.z + d.z * d.x) * b.2.div_ceil(4) as f32 }
        };
        let (lo, hi) = order.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), t| (a.min(self.middles[*t as usize]), b.max(self.middles[*t as usize])));
        let scale = (hi - lo).map(|w| if w > 0.0 { BINS as f32 * 0.9999 / w } else { 0.0 });
        let mut bins = [[none; BINS]; 3];
        for t in order.iter() {
            let at = (self.middles[*t as usize] - lo) * scale;
            let b = self.boxes[*t as usize];
            for (k, bins) in bins.iter_mut().enumerate() {
                let bin = &mut bins[(at[k] as usize).min(BINS - 1)];
                *bin = join(*bin, (b.0, b.1, 1));
            }
        }
        let mut best = (f32::INFINITY, 0, 0);
        for (k, bins) in bins.iter().enumerate() {
            let mut after = [0.0f32; BINS];
            (1..BINS).rev().fold(none, |sum, i| {
                let sum = join(sum, bins[i]);
                after[i] = if sum.2 == 0 { f32::INFINITY } else { cost(sum) };
                sum
            });
            (1..BINS).fold(none, |sum, i| {
                let sum = join(sum, bins[i - 1]);
                if sum.2 > 0 && cost(sum) + after[i] < best.0 {
                    best = (cost(sum) + after[i], k, i);
                }
                sum
            });
        }
        let (found, k, at) = best;
        if !found.is_finite() {
            return self.halved(order);
        }
        let mut n = 0;
        for i in 0..order.len() {
            if (((self.middles[order[i] as usize] - lo) * scale)[k] as usize) < at {
                order.swap(i, n);
                n += 1;
            }
        }
        order.split_at_mut(n)
    }
}
