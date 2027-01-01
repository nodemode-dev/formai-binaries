use glam::{Quat, Vec3};

use crate::form::Beside;
use crate::tree::Tree;

const GRAIN: f32 = 520.0;
const MOST: usize = 700;
const VIEWS: [[f32; 2]; 7] = [[0.0, 0.0], [0.7, 0.0], [-0.7, 0.0], [0.0, 0.5], [0.0, -0.6], [1.4, 0.0], [-1.4, 0.0]];
const SLACK: f32 = 0.9;
const FACING: f32 = 0.2;
const SPREAD: usize = 6;
const THIN: f32 = 0.003;
const DEEP: f32 = 0.03;
const PUSH: f32 = 0.008;
const FRONT: usize = 220;

/// Which of some vertices a person looking at the face from around the front can see; the inside of a mouth, a
/// nostril or an eye socket is not among them.
pub fn seen(points: &[Vec3], triangles: &[[u32; 3]], of: &[bool]) -> Vec<bool> {
    let own: Vec<&[u32; 3]> = triangles.iter().filter(|t| t.iter().any(|v| of[*v as usize])).collect();
    let (lo, hi) = own.iter().flat_map(|t| t.iter()).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), v| (l.min(points[*v as usize]), h.max(points[*v as usize])));
    let mut out: Vec<bool> = of.iter().map(|o| !o).collect();
    if own.is_empty() {
        return out;
    }
    let (middle, size) = ((lo + hi) * 0.5, (hi - lo).length().max(1e-4));
    let cell = size / GRAIN;
    let wide = ((size / cell) as usize + 4).min(MOST);
    let facing = crate::form::normals(points, triangles);
    for [yaw, pitch] in VIEWS {
        let turn = Quat::from_rotation_x(pitch) * Quat::from_rotation_y(yaw);
        let at = |v: u32| {
            let p = turn * (points[v as usize] - middle);
            Vec3::new(p.x / cell + wide as f32 * 0.5, p.y / cell + wide as f32 * 0.5, p.z)
        };
        let mut deep = vec![f32::NEG_INFINITY; wide * wide];
        for t in &own {
            fill(t.map(at), wide, &mut deep);
        }
        for (v, o) in out.iter_mut().enumerate().filter(|(v, _)| of[*v]) {
            if !*o && (turn * facing[v]).z > FACING {
                let p = at(v as u32);
                let (x, y) = (p.x as usize, p.y as usize);
                *o = x < wide && y < wide && p.z + cell * SLACK >= deep[y * wide + x];
            }
        }
    }
    out
}

struct Lining {
    of: u32,
    skin: [u32; 3],
    share: [f32; 3],
    deep: f32,
}

/// Vertices nobody sees: each moves with the nearest skin in front of it, so the lining of a lip keeps its thickness
/// and never comes through the lip, then evenly among themselves.
pub(crate) struct Inside {
    of: Vec<Lining>,
}

impl Inside {
    pub(crate) fn new(points: &[Vec3], triangles: &[[u32; 3]], shown: &[bool], allowed: impl Fn(u32, u32) -> bool) -> Inside {
        let loose: Vec<u32> = (0..points.len() as u32).filter(|v| !shown[*v as usize]).collect();
        if loose.is_empty() {
            return Inside { of: Vec::new() };
        }
        let tree = Tree::new(points, triangles);
        let open = |t: u32| triangles[t as usize].iter().all(|v| shown[*v as usize]);
        let of = loose
            .into_iter()
            .filter_map(|v| {
                let p = points[v as usize];
                let n = tree.near(p, 0.2, |t| open(t) && allowed(v, t)).or_else(|| tree.near(p, 10.0, open))?;
                let skin = triangles[n.triangle as usize];
                let [a, b, c] = skin.map(|u| points[u as usize]);
                let way = (b - a).cross(c - a).normalize_or_zero();
                Some(Lining { of: v, skin, share: n.share, deep: (n.at - p).dot(way) })
            })
            .collect();
        Inside { of }
    }

    pub(crate) fn spread(&self, beside: &Beside, field: &mut [Vec3]) {
        for l in &self.of {
            field[l.of as usize] = (0..3).map(|k| field[l.skin[k] as usize] * l.share[k]).sum();
        }
        for _ in 0..SPREAD {
            let next: Vec<Vec3> = self
                .of
                .iter()
                .map(|l| {
                    let near = beside.of(l.of as usize);
                    let own = field[l.of as usize];
                    let k = ((l.deep - THIN) / THIN).clamp(0.0, 1.0) * 0.5;
                    if near.is_empty() || k == 0.0 { own } else { own.lerp(near.iter().map(|u| field[*u as usize]).sum::<Vec3>() / near.len() as f32, k) }
                })
                .collect();
            self.of.iter().zip(next).for_each(|(l, d)| field[l.of as usize] = d);
        }
    }

    /// Keeps lining that the skin of the face covers from in front covered by it after a move, too.
    pub(crate) fn behind(&self, points: &[Vec3], triangles: &[[u32; 3]], shown: &[bool], field: &mut [Vec3]) {
        let moved: Vec<&Lining> = self.of.iter().filter(|l| l.deep < DEEP && field[l.of as usize].length_squared() > 1e-10).collect();
        if moved.is_empty() {
            return;
        }
        let (lo, hi) = moved.iter().map(|l| points[l.of as usize]).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)));
        let (lo, hi) = (lo - Vec3::splat(0.03), hi + Vec3::splat(0.03));
        let skin: Vec<&[u32; 3]> = triangles.iter().filter(|t| t.iter().all(|v| shown[*v as usize] && points[*v as usize].cmpge(lo).all() && points[*v as usize].cmple(hi).all())).collect();
        let wide = (hi - lo).truncate().max_element().max(1e-4);
        let cell = wide / FRONT as f32;
        let sheet = |move_by: &dyn Fn(u32) -> Vec3| {
            let at = |v: u32| { let p = points[v as usize] + move_by(v) - lo; Vec3::new(p.x / cell, p.y / cell, p.z) };
            let mut deep = vec![f32::NEG_INFINITY; FRONT * FRONT];
            skin.iter().for_each(|t| fill(t.map(at), FRONT, &mut deep));
            deep
        };
        let look = |sheet: &[f32], p: Vec3| -> Option<f32> {
            let q = (p - lo) / cell;
            let (x, y) = (q.x as usize, q.y as usize);
            (q.x >= 0.0 && q.y >= 0.0 && x < FRONT && y < FRONT).then(|| sheet[y * FRONT + x]).filter(|z| z.is_finite()).map(|z| z + lo.z)
        };
        let now = { let held: &[Vec3] = field; sheet(&|v| held[v as usize]) };
        let was = sheet(&|_| Vec3::ZERO);
        for l in moved {
            let v = l.of as usize;
            if look(&was, points[v]).is_some_and(|z| z > points[v].z) {
                let p = points[v] + field[v];
                if let Some(z) = look(&now, p).filter(|z| p.z > *z - THIN * 0.5) {
                    field[v].z -= (p.z - z + THIN * 0.5).min(PUSH);
                }
            }
        }
    }
}

fn fill([a, b, c]: [Vec3; 3], wide: usize, deep: &mut [f32]) {
    let area = (b - a).truncate().perp_dot((c - a).truncate());
    if area.abs() < 1e-9 {
        return;
    }
    let (l, m) = (a.min(b).min(c), a.max(b).max(c));
    let span = |x: f32, y: f32| x.floor().max(0.0) as usize..((y.ceil() + 1.0).max(0.0) as usize).min(wide);
    for y in span(l.y, m.y) {
        for x in span(l.x, m.x) {
            let o = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let u = (b.truncate() - o).perp_dot(c.truncate() - o) / area;
            let v = (c.truncate() - o).perp_dot(a.truncate() - o) / area;
            let w = 1.0 - u - v;
            if u >= -1e-3 && v >= -1e-3 && w >= -1e-3 {
                let slot = &mut deep[y * wide + x];
                *slot = slot.max(u * a.z + v * b.z + w * c.z);
            }
        }
    }
}
