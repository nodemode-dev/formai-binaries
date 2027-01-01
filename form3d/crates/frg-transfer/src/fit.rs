use glam::{Mat3, Quat, Vec3};

use crate::form::{bone, next, normals, Beside, Form, Row, BONES};
use crate::seen::{seen, Inside};
use crate::tree::Tree;

const COUNT: usize = BONES.len();
const RADIAL: [f32; 2] = [0.3, 3.0];
const ALONG: [f32; 2] = [0.3, 3.0];
const ROUNDS: usize = 14;
const REACH: [f32; 2] = [0.14, 0.035];
const SMOOTH: [usize; 2] = [40, 3];
const FACING: f32 = 0.25;
const LAST_REACH: f32 = 0.02;
const MAP_REACH: f32 = 0.35;
const SETTLE: usize = 4;
const WIDENED: usize = 12;
const NEARBY: [f32; 2] = [0.45, 1.6];
pub(crate) const TRUNK: [&str; 4] = ["hips", "spine", "chest", "upperChest"];

/// What one shared bone is on both bodies: where it starts, how the one turns into the other, and their sizes.
#[derive(Debug, Clone, Copy)]
pub struct Bone {
    pub source: Vec3,
    pub target: Vec3,
    pub turn: Quat,
    pub along: f32,
    pub around: f32,
    pub axis: Vec3,
}

/// A point of the target tied to three vertices of the source.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tie {
    pub of: [u32; 3],
    pub share: [f32; 3],
}

/// How every point of one body lies on another that stands, is built and is cut differently.
pub struct Fit {
    pub(crate) shared: Vec<bool>,
    pub(crate) bones: Vec<Option<Bone>>,
    pub(crate) source_rows: Vec<Row>,
    pub(crate) target_rows: Vec<Row>,
    pub(crate) target_above: Vec<usize>,
    pub(crate) ties: Vec<Tie>,
    pub(crate) turns: Vec<Quat>,
    pub(crate) sizes: Vec<f32>,
    pub(crate) beside: Beside,
    pub(crate) inside: Inside,
    pub(crate) shown: Vec<bool>,
    pull: Option<Pull>,
    /// The source's own vertices laid on the target, and for each the triangle of the target it lies on.
    pub wrapped: Vec<Vec3>,
    pub(crate) on_target: Vec<Option<Tie>>,
    /// How far the source's vertices still are from the target after the fit, in metres: the middle one and the one that nine in ten beat.
    pub miss: [f32; 2],
}

/// 0 trunk, 1 neck, 2 head, 3 upper arm, 4 lower arm, 5 hand, 6 to 10 fingers, 11 thigh, 12 shin and foot, 13 toes; the right side 16 more.
pub(crate) fn class(b: usize) -> u8 {
    let name = BONES[b];
    let (side, rest) = match (name.strip_prefix("left"), name.strip_prefix("right")) {
        (Some(r), _) => (0, r),
        (_, Some(r)) => (16, r),
        _ => (0, name),
    };
    let k = match rest {
        "hips" | "spine" | "chest" | "upperChest" | "Shoulder" => return 0,
        "neck" => return 1,
        "head" => return 2,
        "UpperArm" => 3,
        "LowerArm" => 4,
        "Hand" => 5,
        "UpperLeg" => 11,
        "LowerLeg" | "Foot" => 12,
        "Toes" => 13,
        _ if rest.starts_with("Thumb") => 6,
        _ if rest.starts_with("Index") => 7,
        _ if rest.starts_with("Middle") => 8,
        _ if rest.starts_with("Ring") => 9,
        _ => 10,
    };
    side + k
}

pub(crate) fn kin(a: u8, b: u8) -> bool {
    if a == b {
        return true;
    }
    let (a, b) = (a.min(b), a.max(b));
    match (a, b) {
        (0, 1) | (1, 2) => true,
        (0, x) if x & 15 == 3 || x & 15 == 11 => true,
        _ if a >= 3 && a >> 4 == b >> 4 => matches!((a & 15, b & 15), (3, 4) | (4, 5) | (5, 6..=10) | (11, 12) | (12, 13)),
        _ => false,
    }
}

fn middle(mut v: Vec<f32>) -> Option<f32> {
    if v.len() < 6 {
        return None;
    }
    let k = v.len() / 2;
    Some(*v.select_nth_unstable_by(k, f32::total_cmp).1)
}

fn girth(f: &Form, rows: &[Row], b: usize, to: Vec3, from: Vec3) -> Option<f32> {
    let ab = to - from;
    let long = ab.length_squared().max(1e-9);
    middle(
        rows.iter()
            .zip(&f.points)
            .filter(|(r, _)| r[0].0 as usize == b && r[0].1 > 0.5)
            .filter_map(|(_, p)| {
                let t = (*p - from).dot(ab) / long;
                (0.05..=0.95).contains(&t).then(|| p.distance(from + ab * t))
            })
            .collect(),
    )
}

fn spread(p: &[Vec3]) -> f32 {
    let mean = p.iter().sum::<Vec3>() / p.len().max(1) as f32;
    (p.iter().map(|q| q.distance_squared(mean)).sum::<f32>() / p.len().max(1) as f32).sqrt()
}

/// How wide and deep the trunk is, about its own middle and without its height.
fn trunk(f: &Form, rows: &[Row]) -> f32 {
    let of: Vec<Vec3> = rows.iter().zip(&f.points).filter(|(r, _)| TRUNK.contains(&BONES[r[0].0 as usize]) && r[0].1 > 0.5).map(|(_, p)| Vec3::new(p.x, 0.0, p.z)).collect();
    spread(&of)
}

/// The trunk from between the thighs to between the shoulders: rigs put their spines where they like, limbs start at one place.
fn middles(f: &Form) -> Option<(Vec3, Vec3)> {
    let at = |l: &str, r: &str| bone(l).and_then(|b| f.at(b)).zip(bone(r).and_then(|b| f.at(b))).map(|(a, b)| (a + b) * 0.5);
    at("leftUpperLeg", "rightUpperLeg").zip(at("leftUpperArm", "rightUpperArm")).filter(|(a, b)| b.y - a.y > 0.05)
}

/// Solves a small symmetric system by elimination; None when it has no single answer.
fn solved(mut a: Vec<f64>, n: usize, mut b: Vec<[f64; 3]>) -> Option<Vec<Vec3>> {
    for i in 0..n {
        let p = (i..n).max_by(|x, y| a[x * n + i].abs().total_cmp(&a[y * n + i].abs()))?;
        if a[p * n + i].abs() < 1e-12 {
            return None;
        }
        if p != i {
            for k in 0..n {
                a.swap(p * n + k, i * n + k);
            }
            b.swap(p, i);
        }
        for r in i + 1..n {
            let f = a[r * n + i] / a[i * n + i];
            if f != 0.0 {
                for k in i..n {
                    a[r * n + k] -= f * a[i * n + k];
                }
                for k in 0..3 {
                    b[r][k] -= f * b[i][k];
                }
            }
        }
    }
    let mut out = vec![[0.0f64; 3]; n];
    for i in (0..n).rev() {
        for k in 0..3 {
            let s: f64 = (i + 1..n).map(|c| a[i * n + c] * out[c][k]).sum();
            out[i][k] = (b[i][k] - s) / a[i * n + i];
        }
    }
    Some(out.into_iter().map(|v| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)).collect())
}

/// Moves of a few places spread smoothly through space.
struct Pull {
    at: Vec<Vec3>,
    by: Vec<Vec3>,
    reach: f32,
}

impl Pull {
    fn new(at: Vec<Vec3>, moves: &[Vec3], reach: f32) -> Option<Pull> {
        let n = at.len();
        if n < 4 {
            return None;
        }
        let mut a = vec![0.0f64; n * n];
        for i in 0..n {
            for k in 0..n {
                a[i * n + k] = Pull::share(at[i].distance(at[k]), reach) as f64 + if i == k { 1e-3 } else { 0.0 };
            }
        }
        let by = solved(a, n, moves.iter().map(|m| m.to_array().map(f64::from)).collect())?;
        Some(Pull { at, by, reach })
    }

    fn share(r: f32, reach: f32) -> f32 {
        let t = (1.0 - r / reach).max(0.0);
        t * t * t * t * (4.0 * r / reach + 1.0)
    }

    fn of(&self, p: Vec3) -> Vec3 {
        self.at.iter().zip(&self.by).map(|(a, b)| *b * Pull::share(a.distance(p), self.reach)).sum()
    }
}

fn hand(f: &Form, side: &str) -> Option<(Vec3, Vec3)> {
    let at = |n: &str| bone(&format!("{side}{n}")).and_then(|b| f.at(b));
    let (wrist, mid, index, little) = (at("Hand")?, at("MiddleProximal")?, at("IndexProximal")?, at("LittleProximal").or_else(|| at("RingProximal"))?);
    Some(((mid - wrist).normalize_or_zero(), (index - little).normalize_or_zero()))
}

fn frame(x: Vec3, y: Vec3) -> Mat3 {
    let x = x.normalize_or(Vec3::X);
    let z = x.cross(y).normalize_or(Vec3::Z);
    Mat3::from_cols(x, z.cross(x), z)
}

fn bones(source: &Form, target: &Form, shared: &[bool], rows: [&[Row]; 2]) -> Vec<Option<Bone>> {
    let marked: Vec<(Vec3, Vec3)> = source.marks.iter().filter_map(|(n, a)| target.marks.iter().find(|m| m.0 == *n).map(|m| (*a, m.1))).collect();
    let skull = || {
        if marked.len() > 3 {
            let (a, b): (Vec<Vec3>, Vec<Vec3>) = marked.iter().copied().unzip();
            return Some(spread(&b) / spread(&a).max(1e-6));
        }
        let head = bone("head")?;
        let of = |f: &Form, r: &[Row]| spread(&r.iter().zip(&f.points).filter(|(r, _)| r[0].0 as usize == head && r[0].1 > 0.6).map(|(_, p)| *p).collect::<Vec<_>>());
        Some(of(target, rows[1]) / of(source, rows[0]).max(1e-6))
    };
    let torso = trunk(target, rows[1]) / trunk(source, rows[0]).max(1e-5);
    (0..COUNT)
        .map(|b| {
            if !shared[b] {
                return None;
            }
            let (s, t) = (source.at(b)?, target.at(b)?);
            let mut to = next(b);
            while let Some(n) = to {
                if shared[n] {
                    break;
                }
                to = next(n);
            }
            let ends = to.and_then(|n| source.at(n).zip(target.at(n)));
            let name = BONES[b];
            if name == "head" {
                let k = skull().unwrap_or(1.0).clamp(RADIAL[0], RADIAL[1]);
                return Some(Bone { source: s, target: t, turn: Quat::IDENTITY, along: k, around: k, axis: Vec3::Y });
            }
            let limb = !TRUNK.contains(&name) && name != "neck";
            let (mut turn, mut along, mut axis) = (Quat::IDENTITY, 1.0, Vec3::Y);
            let mut around = None;
            if let Some((se, te)) = ends.filter(|(se, te)| se.distance(s) > 1e-4 && te.distance(t) > 1e-4) {
                along = te.distance(t) / se.distance(s);
                axis = (se - s).normalize();
                if limb {
                    turn = Quat::from_rotation_arc(axis, (te - t).normalize());
                }
                around = girth(target, rows[1], b, te, t).zip(girth(source, rows[0], b, se, s)).map(|(a, c)| a / c.max(1e-5));
            }
            for side in ["left", "right"] {
                if name.strip_prefix(side) == Some("Hand") {
                    if let Some(((ax, ay), (bx, by))) = hand(source, side).zip(hand(target, side)) {
                        turn = Quat::from_mat3(&(frame(bx, by) * frame(ax, ay).transpose())).normalize();
                    }
                }
            }
            if let Some(((low, top), (under, over))) = middles(source).zip(middles(target)).filter(|_| TRUNK.contains(&name)) {
                let tall = (over.y - under.y) / (top.y - low.y).max(1e-4);
                return Some(Bone { source: low, target: under, turn, along: tall.clamp(ALONG[0], ALONG[1]), around: torso.clamp(RADIAL[0], RADIAL[1]), axis: Vec3::Y });
            }
            let around = around.unwrap_or(along);
            Some(Bone { source: s, target: t, turn, along: along.clamp(ALONG[0], ALONG[1]), around: around.clamp(RADIAL[0], RADIAL[1]), axis })
        })
        .collect()
}

/// A bone with nothing after it takes its turn and size from the one before.
fn tips(made: &mut [Option<Bone>], parents: &[Option<usize>]) {
    for b in 0..COUNT {
        let ends = BONES[b].ends_with("Distal") || BONES[b].ends_with("Toes");
        let Some(up) = parents[b].filter(|_| ends).and_then(|p| made[p]) else { continue };
        if let Some(m) = made[b].as_mut() {
            (m.turn, m.along, m.around) = (up.turn, up.along, up.around);
        }
    }
}

pub(crate) fn blended<T: Copy + std::ops::Add<Output = T> + std::ops::Mul<f32, Output = T>>(row: &Row, zero: T, of: impl Fn(usize) -> T) -> T {
    row.iter().filter(|r| r.1 > 0.0).fold(zero, |sum, r| sum + of(r.0 as usize) * r.1)
}

fn turned(row: &Row, bones: &[Option<Bone>]) -> Quat {
    let first = bones[row[0].0 as usize].map_or(Quat::IDENTITY, |b| b.turn);
    let sum = row.iter().filter(|r| r.1 > 0.0).fold(glam::Vec4::ZERO, |s, r| {
        let q = bones[r.0 as usize].map_or(Quat::IDENTITY, |b| b.turn);
        let q = if q.dot(first) < 0.0 { -q } else { q };
        s + glam::Vec4::from(q) * r.1
    });
    Quat::from_vec4(sum.normalize_or(glam::Vec4::W))
}

fn strongest(t: &[u32; 3], of: &[u8]) -> u8 {
    let c = t.map(|v| of[v as usize]);
    if c[1] == c[2] { c[1] } else { c[0] }
}

/// How much wider the source's skin became at each vertex by being laid on the target.
fn grown(source: &Form, laid: &[Vec3], beside: &Beside) -> Vec<f32> {
    let mut sums = vec![Vec3::ZERO; laid.len()];
    for t in &source.triangles {
        let area = |p: &[Vec3]| { let [a, b, c] = t.map(|v| p[v as usize]); (b - a).cross(c - a).length() };
        let both = Vec3::new(area(laid), area(&source.points), 0.0);
        t.iter().for_each(|v| sums[*v as usize] += both);
    }
    beside.even(&mut sums, WIDENED, |_| 1.0);
    sums.into_iter().map(|s| (s.x / s.y.max(1e-12)).max(0.0).sqrt()).collect()
}

impl Fit {
    /// Lays `source` on `target`. `source_apart` and `target_apart` number places that touch and must not be taken for
    /// each other, such as the two lips: a point with a number never meets a point with another number.
    pub fn new(source: &Form, target: &Form, source_apart: &[u8], target_apart: &[u8]) -> Result<Fit, String> {
        source.check()?;
        target.check()?;
        let shared: Vec<bool> = BONES.iter().map(|b| source.human.contains_key(*b) && target.human.contains_key(*b)).collect();
        for need in ["hips", "head", "leftUpperArm", "rightUpperArm", "leftUpperLeg", "rightUpperLeg"] {
            if !bone(need).is_some_and(|b| shared[b]) {
                return Err(format!("the two bodies do not share the bone {need}"));
            }
        }
        let (source_above, target_above) = (source.above(&shared), target.above(&shared));
        let (source_rows, target_rows) = (source.rows(&source_above), target.rows(&target_above));
        let mut made = bones(source, target, &shared, [&source_rows, &target_rows]);
        let over: Vec<Option<usize>> = (0..COUNT).map(|b| target.human.get(BONES[b]).and_then(|j| target.parents[*j]).map(|p| target_above[p])).collect();
        tips(&mut made, &over);
        let place = |b: usize, p: Vec3| -> Vec3 {
            let Some(m) = made[b] else { return p };
            let d = p - m.source;
            let up = m.axis * d.dot(m.axis);
            m.target + m.turn * (up * m.along + (d - up) * m.around)
        };
        let mut at: Vec<Vec3> = source.points.iter().zip(&source_rows).map(|(p, r)| blended(r, Vec3::ZERO, |b| place(b, *p))).collect();
        let head = bone("head").unwrap_or(0);
        let on_head = |r: &Row| r.iter().filter(|x| x.0 as usize == head).map(|x| x.1).sum::<f32>();
        let marks: Vec<(Vec3, Vec3)> = source.marks.iter().filter_map(|(n, a)| target.marks.iter().find(|m| m.0 == *n).map(|m| (place(head, *a), m.1))).collect();
        let size = spread(&marks.iter().map(|m| m.1).collect::<Vec<_>>());
        let pull = Pull::new(marks.iter().map(|m| m.0).collect(), &marks.iter().map(|m| m.1 - m.0).collect::<Vec<_>>(), (size * 4.0).max(0.05));
        if let Some(pull) = pull.as_ref() {
            for (p, r) in at.iter_mut().zip(&source_rows) {
                let k = on_head(r);
                if k > 0.01 {
                    *p += pull.of(*p) * k;
                }
            }
        }
        let classes = |rows: &[Row]| -> Vec<u8> { rows.iter().map(|r| class(r[0].0 as usize)).collect() };
        let (source_class, target_class) = (classes(&source_rows), classes(&target_rows));
        let triangle_class: Vec<u8> = target.triangles.iter().map(|t| strongest(t, &target_class)).collect();
        let apart = |of: &[u8], t: &[u32; 3]| t.iter().map(|v| of.get(*v as usize).copied().unwrap_or(0)).max().unwrap_or(0);
        let target_side: Vec<u8> = target.triangles.iter().map(|t| apart(target_apart, t)).collect();
        let target_faces: Vec<Vec3> = target.triangles.iter().map(|t| { let [a, b, c] = t.map(|v| target.points[v as usize]); (b - a).cross(c - a).normalize_or_zero() }).collect();
        let tree = Tree::new(&target.points, &target.triangles);
        let parted = |a: u8, b: u8| a != 0 && b != 0 && a != b;
        let beside = Beside::new(source.points.len(), &source.triangles);
        let neck = bone("neck").unwrap_or(head);
        let about = |r: &Row| r.iter().filter(|x| x.0 as usize == head || x.0 as usize == neck).map(|x| x.1).sum::<f32>();
        let face = |f: &Form, rows: &[Row]| seen(&f.points, &f.triangles, &rows.iter().map(|r| about(r) > 0.1).collect::<Vec<_>>());
        let (source_shown, target_shown) = (face(source, &source_rows), face(target, &target_rows));
        let open = |of: &[bool], t: &[u32; 3]| t.iter().all(|v| of[*v as usize]);
        let target_open: Vec<bool> = target.triangles.iter().map(|t| open(&target_shown, t)).collect();
        let meet = |v: usize, p: Vec3, n: Vec3, reach: f32| {
            if !source_shown[v] {
                return None;
            }
            let (c, s) = (source_class[v], source_apart.get(v).copied().unwrap_or(0));
            tree.near(p, reach, |t| target_open[t as usize] && target_faces[t as usize].dot(n) > FACING && kin(c, triangle_class[t as usize]) && !parted(s, target_side[t as usize]))
        };
        for round in 0..ROUNDS {
            let t = round as f32 / (ROUNDS - 1) as f32;
            let reach = REACH[0] * (REACH[1] / REACH[0]).powf(t);
            let smooth = (SMOOTH[0] as f32 * (SMOOTH[1] as f32 / SMOOTH[0] as f32).powf(t)).round() as usize;
            let facing = normals(&at, &source.triangles);
            let mut shift: Vec<Vec3> = (0..at.len()).map(|v| meet(v, at[v], facing[v], reach).map_or(Vec3::ZERO, |n| n.at - at[v])).collect();
            beside.even(&mut shift, smooth, |_| 1.0);
            at.iter_mut().zip(shift).for_each(|(p, s)| *p += s);
        }
        let facing = normals(&at, &source.triangles);
        let found: Vec<_> = (0..at.len()).map(|v| meet(v, at[v], facing[v], LAST_REACH)).collect();
        let mut off: Vec<f32> = (0..at.len()).filter(|v| source_shown[*v]).map(|v| found[v].map_or(LAST_REACH, |n| n.far)).collect();
        off.sort_by(f32::total_cmp);
        let miss = [off[off.len() / 2], off[off.len() * 9 / 10]];
        for (p, n) in at.iter_mut().zip(&found) {
            if let Some(n) = n {
                *p = n.at;
            }
        }
        let on_target = found.iter().map(|n| n.map(|n| Tie { of: target.triangles[n.triangle as usize], share: n.share })).collect();
        let back = Tree::new(&at, &source.triangles);
        let source_faces: Vec<Vec3> = source.triangles.iter().map(|t| { let [a, b, c] = t.map(|v| at[v as usize]); (b - a).cross(c - a).normalize_or_zero() }).collect();
        let source_triangle: Vec<u8> = source.triangles.iter().map(|t| strongest(t, &source_class)).collect();
        let source_side: Vec<u8> = source.triangles.iter().map(|t| apart(source_apart, t)).collect();
        let source_open: Vec<bool> = source.triangles.iter().map(|t| open(&source_shown, t)).collect();
        let facing = normals(&target.points, &target.triangles);
        let ties: Vec<Tie> = (0..target.points.len())
            .map(|v| {
                let (p, n, c, s) = (target.points[v], facing[v], target_class[v], target_apart.get(v).copied().unwrap_or(0));
                let fine = |t: u32| source_open[t as usize] && kin(c, source_triangle[t as usize]) && !parted(s, source_side[t as usize]);
                let near = back
                    .near(p, 0.05, |t| source_faces[t as usize].dot(n) > FACING && fine(t))
                    .or_else(|| back.near(p, MAP_REACH, fine))
                    .or_else(|| back.near(p, 10.0, |_| true));
                near.map_or(Tie::default(), |n| Tie { of: source.triangles[n.triangle as usize], share: n.share })
            })
            .collect();
        let round = Beside::new(target.points.len(), &target.triangles);
        let turns = target_rows.iter().map(|r| turned(r, &made)).collect();
        let local = grown(source, &at, &beside);
        let sizes = (0..target.points.len())
            .map(|v| {
                let (r, t) = (&target_rows[v], &ties[v]);
                let whole = blended(r, 0.0, |b| made[b].map_or(1.0, |m| m.around));
                let here = (0..3).map(|k| local[t.of[k] as usize] * t.share[k]).sum::<f32>().clamp(whole * NEARBY[0], whole * NEARBY[1]);
                whole + (here - whole) * on_head(r)
            })
            .collect();
        let side = |v: u32| target_apart.get(v as usize).copied().unwrap_or(0);
        let inside = Inside::new(&target.points, &target.triangles, &target_shown, |v, t| !parted(side(v), target_side[t as usize]));
        let mut fit = Fit { shared, bones: made, source_rows, target_rows, target_above, ties, turns, sizes, beside: round, inside, shown: target_shown, pull, wrapped: at, on_target, miss };
        fit.soften(SETTLE);
        Ok(fit)
    }

    fn soften(&mut self, rounds: usize) {
        let mut all: Vec<Vec3> = self.sizes.iter().map(|s| Vec3::new(*s, 0.0, 0.0)).collect();
        self.beside.even(&mut all, rounds, |_| 1.0);
        self.sizes = all.into_iter().map(|v| v.x).collect();
    }

    /// Where a place in or near the source's head lies in the target's: a tooth, a hinge, the middle of an eye.
    pub fn in_head(&self, p: Vec3) -> Vec3 {
        let Some(m) = self.bones[bone("head").unwrap_or(0)] else { return p };
        let d = p - m.source;
        let up = m.axis * d.dot(m.axis);
        let at = m.target + m.turn * (up * m.along + (d - up) * m.around);
        at + self.pull.as_ref().map_or(Vec3::ZERO, |f| f.of(at))
    }

    /// The source's vertices on the target as it stands at `points`, for tapes and named places.
    pub fn wrapped_on(&self, points: &[Vec3]) -> Vec<Vec3> {
        self.on_target.iter().zip(&self.wrapped).map(|(t, p)| t.map_or(*p, |t| (0..3).map(|k| points[t.of[k] as usize] * t.share[k]).sum())).collect()
    }

    /// The share of the source's vertices that found their place on the target.
    pub fn met(&self) -> f32 {
        self.on_target.iter().filter(|t| t.is_some()).count() as f32 / self.on_target.len().max(1) as f32
    }

    /// Whether a vertex of the target can be seen, or lines the inside of a mouth, a nostril or a socket.
    pub fn sees(&self, v: usize) -> bool {
        self.shown.get(v).copied().unwrap_or(true)
    }

    pub fn ties(&self) -> &[Tie] {
        &self.ties
    }

    /// How much larger the target is at each vertex than the source is there.
    pub fn sizes(&self) -> &[f32] {
        &self.sizes
    }

    pub fn bone_of(&self, name: &str) -> Option<Bone> {
        bone(name).and_then(|b| self.bones[b])
    }

    pub fn shares(&self, name: &str) -> bool {
        bone(name).is_some_and(|b| self.shared[b])
    }

    pub fn beside(&self) -> &Beside {
        &self.beside
    }
}
