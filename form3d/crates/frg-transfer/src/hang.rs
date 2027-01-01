use std::collections::HashMap;

use glam::{Mat3, Vec3};

use crate::carry::Carried;
use crate::fit::{blended, class, kin, Fit, Tie};
use crate::form::{normals, weld, Beside, Form, Row, BONES};
use crate::tree::Tree;

const REACH: f32 = 0.35;
const NEAR: f32 = 0.05;
const FAR: f32 = 0.22;
const SNUG: f32 = 0.0025;
const SOLID: f32 = 0.11;
const CLEAR: usize = 4;
const LAYER: f32 = 0.012;

/// What kind of thing hangs on a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hang {
    /// Cloth: lies on the skin as it lay before, and small solid bits on it, such as a buckle, keep their form.
    Cloth,
    /// Solid hair, and anything that should hold its own shape while it moves with the body.
    Firm,
    /// Lashes, brows, and what else is stuck to the skin.
    Stuck,
}

struct Hold {
    skin: [u32; 3],
    share: [f32; 3],
    clear: f32,
    much: f32,
}

/// The room around a garment in cells, so that layers of cloth that lie on each other move as one and none comes through.
struct Room {
    cells: usize,
    corners: Vec<[(u32, f32); 8]>,
}

impl Room {
    fn new(points: &[Vec3]) -> Room {
        let mut of: HashMap<[i32; 3], u32> = HashMap::new();
        let corners = points
            .iter()
            .map(|p| {
                let at = *p / LAYER;
                let low = at.floor();
                let (f, low) = (at - low, low.as_ivec3().to_array());
                std::array::from_fn(|k| {
                    let on = [k & 1, k >> 1 & 1, k >> 2 & 1];
                    let w: f32 = (0..3).map(|a| if on[a] == 1 { f[a] } else { 1.0 - f[a] }).product();
                    let next = of.len() as u32;
                    (*of.entry(std::array::from_fn(|a| low[a] + on[a] as i32)).or_insert(next), w)
                })
            })
            .collect();
        Room { cells: of.len(), corners }
    }

    fn even(&self, field: &mut [Vec3]) {
        let mut sums = vec![(Vec3::ZERO, 0.0f32); self.cells];
        for (d, c) in field.iter().zip(&self.corners) {
            for (k, w) in c {
                let s = &mut sums[*k as usize];
                *s = (s.0 + *d * *w, s.1 + w);
            }
        }
        for (d, c) in field.iter_mut().zip(&self.corners) {
            *d = c.iter().filter(|x| x.1 > 0.0).map(|(k, w)| sums[*k as usize].0 * (w / sums[*k as usize].1.max(1e-9))).sum();
        }
    }
}

/// Points that hang on a body, tied to it once so that they follow any change of it.
pub struct Hung {
    of: Vec<u32>,
    points: Vec<Vec3>,
    rows: Vec<Row>,
    holds: Vec<Option<Hold>>,
    beside: Beside,
    solid: Vec<Vec<u32>>,
    room: Option<Room>,
    kind: Hang,
}

fn pieces(count: usize, beside: &Beside) -> Vec<Vec<u32>> {
    let mut seen = vec![false; count];
    let mut out = Vec::new();
    for v in 0..count {
        if seen[v] {
            continue;
        }
        seen[v] = true;
        let (mut all, mut k) = (vec![v as u32], 0);
        while k < all.len() {
            for u in beside.of(all[k] as usize) {
                if !std::mem::replace(&mut seen[*u as usize], true) {
                    all.push(*u);
                }
            }
            k += 1;
        }
        out.push(all);
    }
    out
}

impl Fit {
    /// Ties points, given as their mesh has them, to the target at rest. `weights` names the target's own joints.
    pub fn hang(&self, target: &Form, points: &[[f32; 3]], triangles: &[[u32; 3]], weights: &dyn Fn(usize) -> Vec<(usize, f32)>, kind: Hang) -> Hung {
        let (of, first) = weld(points);
        let own: Vec<Vec3> = first.iter().map(|v| Vec3::from(points[*v as usize])).collect();
        let joined: Vec<[u32; 3]> = triangles.iter().map(|t| t.map(|v| of[v as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
        let hanging = Form { points: own.clone(), triangles: Vec::new(), joints: target.joints.clone(), parents: target.parents.clone(), human: target.human.clone(), weights: first.iter().map(|v| weights(*v as usize)).collect(), marks: Vec::new() };
        let rows = hanging.rows(&self.target_above);
        let beside = Beside::new(own.len(), &joined);
        let skin_class: Vec<u8> = target.triangles.iter().map(|t| class(self.target_rows[t[0] as usize][0].0 as usize)).collect();
        let shown: Vec<bool> = target.triangles.iter().map(|t| t.iter().all(|v| self.shown[*v as usize])).collect();
        let faces: Vec<Vec3> = target.triangles.iter().map(|t| { let [a, b, c] = t.map(|v| target.points[v as usize]); (b - a).cross(c - a).normalize_or_zero() }).collect();
        let tree = Tree::new(&target.points, &target.triangles);
        let facing = normals(&own, &joined);
        let holds = own
            .iter()
            .zip(&rows)
            .zip(&facing)
            .map(|((p, r), _)| {
                let c = class(r[0].0 as usize);
                let n = tree.near(*p, REACH, |t| shown[t as usize] && kin(c, skin_class[t as usize]))?;
                let way = faces[n.triangle as usize];
                let t = ((n.far - NEAR) / (FAR - NEAR)).clamp(0.0, 1.0);
                Some(Hold { skin: target.triangles[n.triangle as usize], share: n.share, clear: (*p - n.at).dot(way), much: 1.0 - t * t * (3.0 - 2.0 * t) })
            })
            .collect();
        let solid = if kind == Hang::Cloth {
            pieces(own.len(), &beside)
                .into_iter()
                .filter(|p| {
                    let (lo, hi) = p.iter().map(|v| own[*v as usize]).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), q| (l.min(q), h.max(q)));
                    p.len() > 2 && (hi - lo).max_element() < SOLID
                })
                .collect()
        } else {
            Vec::new()
        };
        let room = (kind == Hang::Cloth).then(|| Room::new(&own));
        Hung { of, points: own, rows, holds, beside, solid, room, kind }
    }

    /// The same points on the target after a change, one for each point `hang` was given.
    pub fn hung(&self, target: &Form, now: &Carried, hung: &Hung) -> Vec<Vec3> {
        let on = |row: &Row, p: Vec3| {
            blended(row, Vec3::ZERO, |b| match (now.bones[b], target.human.get(BONES[b])) {
                (Some((to, by)), Some(j)) => to + by * (p - target.joints[*j]),
                _ => p,
            })
        };
        let mut extra: Vec<Vec3> = hung
            .holds
            .iter()
            .zip(&hung.rows)
            .map(|(h, r)| {
                let Some(h) = h else { return Vec3::ZERO };
                let of = |p: &[Vec3]| (0..3).map(|k| p[h.skin[k] as usize] * h.share[k]).sum::<Vec3>();
                (of(&now.points) - on(r, of(&target.points))) * h.much
            })
            .collect();
        let (rounds, share) = match hung.kind {
            Hang::Cloth => (8, 0.5),
            Hang::Firm => (40, 1.0),
            Hang::Stuck => (0, 0.0),
        };
        hung.beside.even(&mut extra, rounds, |_| share);
        let mut out: Vec<Vec3> = hung.points.iter().zip(&hung.rows).zip(&extra).map(|((p, r), x)| on(r, *p) + *x).collect();
        if let Some(room) = hung.room.as_ref() {
            let mut moves: Vec<Vec3> = out.iter().zip(&hung.points).map(|(a, b)| *a - *b).collect();
            room.even(&mut moves);
            out.iter_mut().zip(hung.points.iter().zip(moves)).for_each(|(o, (p, d))| *o = *p + d);
            for _ in 0..CLEAR {
                let mut push: Vec<Vec3> = hung
                    .holds
                    .iter()
                    .zip(&out)
                    .map(|(h, x)| {
                        let Some(h) = h.as_ref().filter(|h| h.much > 0.99) else { return Vec3::ZERO };
                        let [a, b, c] = h.skin.map(|v| now.points[v as usize]);
                        let way = (b - a).cross(c - a).normalize_or_zero();
                        let least = h.clear.min(SNUG).max(h.clear * 0.5);
                        let short = least - (*x - (a * h.share[0] + b * h.share[1] + c * h.share[2])).dot(way);
                        if short > 0.0 { way * short } else { Vec3::ZERO }
                    })
                    .collect();
                hung.beside.even(&mut push, 2, |_| 0.5);
                room.even(&mut push);
                out.iter_mut().zip(push).for_each(|(p, d)| *p += d);
            }
            for piece in &hung.solid {
                let n = piece.len() as f32;
                let (from, to) = piece.iter().fold((Vec3::ZERO, Vec3::ZERO), |(a, b), v| (a + hung.points[*v as usize], b + out[*v as usize]));
                let (from, to) = (from / n, to / n);
                let spread = |p: &[Vec3], m: Vec3| piece.iter().map(|v| p[*v as usize].distance_squared(m)).sum::<f32>().sqrt();
                let size = (spread(&out, to) / spread(&hung.points, from).max(1e-6)).clamp(0.5, 2.0);
                piece.iter().for_each(|v| out[*v as usize] = to + (hung.points[*v as usize] - from) * size);
            }
        }
        hung.of.iter().map(|v| out[*v as usize]).collect()
    }

    /// Where a place that moves whole with one bone, such as the middle of an eye, goes.
    pub fn on_bone(&self, target: &Form, now: &Carried, name: &str, p: Vec3) -> (Vec3, Mat3) {
        let found = BONES.iter().position(|b| *b == name).and_then(|b| now.bones[b].zip(target.human.get(name)));
        found.map_or((p, Mat3::IDENTITY), |((to, by), j)| (to + by * (p - target.joints[*j]), by))
    }

    /// A field of the source's as plain numbers, neither turned nor made larger.
    pub fn numbers(&self, of: &[f32]) -> Vec<f32> {
        self.ties.iter().map(|t: &Tie| (0..3).map(|k| of.get(t.of[k] as usize).copied().unwrap_or(0.0) * t.share[k]).sum()).collect()
    }
}
