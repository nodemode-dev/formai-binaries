use glam::Vec3;

use crate::field::Field;
use crate::head::{chart_centre, connected_to_top, hairline_density, only, smoothstep, Anchors, Head, BODY_CELL, FIELD_CELL, FIELD_MARGIN};
use crate::scalp::{vertex_normals, Scalp};

const ADULT_HEAD: f32 = 0.225;
const ROWS: usize = 240;
const BODY_REACH: [f32; 3] = [1.9, 4.2, 1.6];

/// A character's own skin mesh (a head, a bust or a whole body; any triangles, closed or not) to make a grooming
/// head from: positions in metres, +y up and +z front; `origin` the head joint, or the middle of the head when
/// there is none; the face anchors (relative to `origin`) and the eye centres when they are known; and how much
/// each vertex moves with the head joint and with the neck joint, when the mesh is skinned.
#[derive(Debug, Clone, Copy)]
pub struct HeadMesh<'a> {
    pub positions: &'a [[f32; 3]],
    pub triangles: &'a [[u32; 3]],
    pub origin: [f32; 3],
    pub anchors: Option<Anchors>,
    pub eyes: Option<[[f32; 3]; 2]>,
    pub head: Option<&'a [f32]>,
    pub neck: Option<&'a [f32]>,
}

struct Profile {
    top: f32,
    step: f32,
    z: Vec<f32>,
}

impl Profile {
    /// The front of the head on the plane x = `x`, by height.
    fn cut(p: &[Vec3], tris: &[[u32; 3]], x: f32, top: f32, bottom: f32) -> Profile {
        let step = (top - bottom) / (ROWS - 1) as f32;
        let mut z = vec![f32::NEG_INFINITY; ROWS];
        for t in tris {
            let q = t.map(|v| p[v as usize]);
            let mut ends = [Vec3::ZERO; 3];
            let mut n = 0;
            for k in 0..3 {
                let (a, b) = (q[k], q[(k + 1) % 3]);
                if (a.x - x) * (b.x - x) <= 0.0 && (a.x - b.x).abs() > 1e-12 {
                    ends[n] = a.lerp(b, (x - a.x) / (b.x - a.x));
                    n += 1;
                }
            }
            if n < 2 {
                continue;
            }
            let (a, b) = if ends[0].y >= ends[1].y { (ends[0], ends[1]) } else { (ends[1], ends[0]) };
            let (from, to) = (((top - a.y) / step).floor().max(0.0) as usize, (((top - b.y) / step).ceil().max(0.0) as usize).min(ROWS - 1));
            for (k, slot) in z.iter_mut().enumerate().take(to + 1).skip(from) {
                let y = top - k as f32 * step;
                let f = if a.y - b.y > 1e-9 { ((a.y - y) / (a.y - b.y)).clamp(0.0, 1.0) } else { 0.0 };
                *slot = slot.max(a.z + (b.z - a.z) * f);
            }
        }
        for k in 1..ROWS {
            if !z[k].is_finite() {
                z[k] = z[k - 1];
            }
        }
        for k in (0..ROWS - 1).rev() {
            if !z[k].is_finite() {
                z[k] = z[k + 1];
            }
        }
        Profile { top, step, z }
    }

    fn row(&self, y: f32) -> usize {
        (((self.top - y) / self.step).round().max(0.0) as usize).min(ROWS - 1)
    }

    fn y(&self, k: usize) -> f32 {
        self.top - k as f32 * self.step
    }

    fn at(&self, y: f32) -> f32 {
        self.z[self.row(y)]
    }

    fn rows(&self, from: f32, to: f32) -> std::ops::RangeInclusive<usize> {
        let (a, b) = (self.row(from), self.row(to));
        a.min(b)..=a.max(b)
    }

    fn highest(&self, from: f32, to: f32) -> usize {
        self.rows(from, to).fold(self.row(from), |m, k| if self.z[k] > self.z[m] { k } else { m })
    }

    /// How far row `k` lies behind the straight line between the rows `from` and `to`.
    fn hollow(&self, k: usize, from: usize, to: usize) -> f32 {
        let t = (k - from) as f32 / (to - from).max(1) as f32;
        self.z[from] + (self.z[to] - self.z[from]) * t - self.z[k]
    }

    fn deepest(&self, from: usize, to: usize) -> usize {
        (from..=to).fold((from + to) / 2, |m, k| if self.hollow(k, from, to) > self.hollow(m, from, to) + 1e-6 { k } else { m })
    }
}

impl Anchors {
    /// The face anchors of a head mesh read from its own shape, in the mesh's frame (metres, +y up, +z front): the
    /// outline of the face on the middle plane gives the nose, mouth and chin, the eye centres (when known) set its
    /// height and width, and the rest follow from the proportions of an adult head. `bottom` is where the head ends.
    pub fn from_shape(positions: &[Vec3], triangles: &[[u32; 3]], eyes: Option<[Vec3; 2]>, bottom: f32) -> Result<Anchors, String> {
        let used: Vec<Vec3> = triangles.iter().flatten().filter_map(|v| positions.get(*v as usize)).copied().filter(|p| p.y >= bottom && p.is_finite()).collect();
        if used.len() < 30 {
            return Err("This mesh has no head to read.".into());
        }
        let (lo, hi) = used.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
        let mid = eyes.map_or(0.5 * (lo.x + hi.x), |e| 0.5 * (e[0].x + e[1].x));
        let top = hi.y;
        let face = Profile::cut(positions, triangles, mid, top, bottom);
        let eye_y = eyes.map_or(top - 0.5 * (top - bottom), |e| 0.5 * (e[0].y + e[1].y));
        let crown = (top - eye_y).max(1e-3);
        let tip = face.highest(eye_y - 0.08 * crown, eye_y - 0.62 * crown);
        let chin = {
            let out = |k: usize| 0.8 * face.z[k] - 0.6 * face.y(k);
            face.rows(face.y(tip) - 0.28 * crown, face.y(tip) - 1.05 * crown).fold(face.row(face.y(tip) - 0.28 * crown), |m, k| if out(k) > out(m) { k } else { m })
        };
        let span = chin.saturating_sub(tip).max(4);
        let lips = face.highest(face.y(tip + span * 2 / 5), face.y(tip + span * 3 / 4));
        let base = face.deepest(tip, lips.max(tip + 2));
        let mouth = {
            let from = base + (lips.saturating_sub(base)) / 2;
            let to = (lips + span / 6).min(chin);
            if to > from + 2 { face.deepest(from, to) } else { lips }
        };
        let upright = eyes.map_or(0.5 * (hi.x - lo.x) * 0.42, |e| 0.5 * (e[0].x - e[1].x).abs());
        let eye_x = [mid + upright, mid - upright];
        let brow_y = eye_y + 0.215 * crown;
        let front = |x: f32, y: f32| Profile::cut(positions, triangles, x, top, bottom).at(y);
        let point = |x: f32, y: f32| [x, y, front(x, y)];
        let depth = hi.z - lo.z;
        let ear_y = 0.5 * (brow_y + face.y(base));
        let side = |sign: f32| -> [f32; 3] {
            let near = used.iter().filter(|p| (p.y - ear_y).abs() < 0.3 * crown && p.z > lo.z + 0.3 * depth && p.z < lo.z + 0.68 * depth);
            let far = near.clone().map(|p| sign * (p.x - mid)).fold(0.0f32, f32::max);
            let (mut sum, mut n) = (Vec3::ZERO, 0.0f32);
            for p in near.filter(|p| sign * (p.x - mid) > 0.94 * far) {
                sum += *p;
                n += 1.0;
            }
            let c = if n > 0.0 { sum / n } else { Vec3::new(mid + sign * 0.5 * (hi.x - lo.x), ear_y, lo.z + 0.5 * depth) };
            [mid + sign * far, c.y, c.z]
        };
        let ear = [side(1.0), side(-1.0)];
        let on = |k: usize| [mid, face.y(k), face.z[k]];
        let bridge = face.row(eye_y + 0.04 * crown);
        let forehead = brow_y + 0.38 * (top - brow_y);
        let crest = used.iter().fold(used[0], |m, p| if p.y > m.y { *p } else { m });
        let jaw_y = 0.5 * (face.y(mouth) + face.y(chin));
        let jaw = |e: [f32; 3]| [mid + (e[0] - mid) * 0.78, jaw_y, e[2] + 0.12 * depth];
        Ok(Anchors {
            top: [mid, top, crest.z],
            forehead: [mid, forehead, face.at(forehead)],
            bridge: on(bridge),
            nose_base: on(base),
            mouth: on(mouth),
            chin: on(chin),
            eye: eyes.map_or([point(eye_x[0], eye_y), point(eye_x[1], eye_y)], |e| if e[0].x >= e[1].x { [e[0].to_array(), e[1].to_array()] } else { [e[1].to_array(), e[0].to_array()] }),
            brow: [point(eye_x[0], brow_y), point(eye_x[1], brow_y)],
            ear,
            jaw: [jaw(ear[0]), jaw(ear[1])],
        })
    }

    /// How much larger this head is than the adult head the hair lengths are written for (top to chin 22.5 cm).
    pub fn scale(&self) -> f32 {
        ((self.top[1] - self.chin[1]) / ADULT_HEAD).clamp(0.2, 8.0)
    }

    fn scaled(&self, k: f32) -> Anchors {
        let m = |p: [f32; 3]| p.map(|x| x * k);
        let two = |p: [[f32; 3]; 2]| p.map(m);
        Anchors { top: m(self.top), forehead: m(self.forehead), bridge: m(self.bridge), nose_base: m(self.nose_base), mouth: m(self.mouth), chin: m(self.chin), eye: two(self.eye), brow: two(self.brow), ear: two(self.ear), jaw: two(self.jaw) }
    }
}

/// Where the head of an unskinned mesh ends: the narrowest level under the widest one, going down from the top.
fn neck_level(p: &[Vec3], tris: &[[u32; 3]]) -> f32 {
    let used = || tris.iter().flatten().filter_map(|v| p.get(*v as usize)).filter(|q| q.is_finite());
    let (lo, hi) = used().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), q| (a.min(*q), b.max(*q)));
    let reach = (hi.y - lo.y).min(2.4 * (hi.x - lo.x).max(hi.z - lo.z));
    let rows = 60usize;
    let mut wide = vec![(f32::INFINITY, f32::NEG_INFINITY); rows];
    for q in used() {
        let k = (((hi.y - q.y) / reach.max(1e-6)) * rows as f32) as usize;
        if let Some(w) = wide.get_mut(k) {
            *w = (w.0.min(q.x), w.1.max(q.x));
        }
    }
    let width: Vec<f32> = wide.iter().map(|w| (w.1 - w.0).max(0.0)).collect();
    let mut peak = 0;
    let mut neck = None;
    for k in 1..rows {
        if width[k] <= 0.0 {
            continue;
        }
        if neck.is_none() && width[k] > width[peak] {
            peak = k;
        }
        if width[k] < 0.72 * width[peak] && neck.is_none_or(|n: usize| width[k] < width[n]) {
            neck = Some(k);
        }
        if neck.is_some_and(|n| width[k] > 1.5 * width[n]) {
            break;
        }
    }
    neck.map_or(lo.y, |k| hi.y - (k as f32 + 0.5) / rows as f32 * reach)
}

impl Head {
    /// The head of any character's skin mesh, for one that is not a frg-body body: anchors are taken as given or read
    /// from the shape, the scalp is the head's own skin with the hairline of `hairline_density` at the head's size,
    /// and the distance fields are built from the mesh as `from_body` builds them. Without skin weights the head ends
    /// at the neck's narrowest level.
    pub fn from_mesh(mesh: &HeadMesh) -> Result<Head, String> {
        let n = mesh.positions.len();
        if mesh.triangles.iter().flatten().any(|v| *v as usize >= n) {
            return Err("A triangle of the head mesh names a point that is not there.".into());
        }
        if [mesh.head, mesh.neck].into_iter().flatten().any(|w| w.len() != n) {
            return Err("The head's weights do not match its points.".into());
        }
        let origin = Vec3::from(mesh.origin);
        let all: Vec<Vec3> = mesh.positions.iter().map(|p| Vec3::from(*p) - origin).collect();
        let triangles: Vec<[u32; 3]> = mesh.triangles.iter().copied().filter(|t| t.iter().all(|v| all[*v as usize].is_finite())).collect();
        let level = match mesh.head {
            Some(w) => all.iter().zip(w).filter(|(_, w)| **w >= 0.5).map(|(p, _)| p.y).fold(f32::INFINITY, f32::min),
            None => neck_level(&all, &triangles),
        };
        if !level.is_finite() {
            return Err("No part of this mesh moves with the head.".into());
        }
        let on_head = |v: usize| mesh.head.map_or(all[v].y >= level, |w| w[v] >= 0.5);
        let head_tris: Vec<[u32; 3]> = triangles.iter().copied().filter(|t| t.iter().all(|v| on_head(*v as usize))).collect();
        let eyes = mesh.eyes.map(|e| e.map(|p| Vec3::from(p) - origin));
        let anchors = match mesh.anchors {
            Some(a) => a,
            None => Anchors::from_shape(&all, &head_tris, eyes, level)?,
        };
        let s = anchors.scale();
        let hang = anchors.chin[1] - 0.05 * s;
        let keep: Vec<bool> = (0..n).map(|v| {
            let near = match (mesh.head, mesh.neck) {
                (Some(h), Some(k)) => h[v] + k[v] >= 0.5,
                (Some(h), None) => h[v] >= 0.1,
                _ => all[v].y >= level.min(hang),
            };
            near && all[v].is_finite()
        }).collect();
        let mut index = vec![u32::MAX; n];
        let mut vertices = Vec::new();
        let mut in_use = vec![false; n];
        triangles.iter().filter(|t| t.iter().all(|v| keep[*v as usize])).flatten().for_each(|v| in_use[*v as usize] = true);
        for v in (0..n).filter(|v| in_use[*v]) {
            index[v] = vertices.len() as u32;
            vertices.push(v as u32);
        }
        let skin: Vec<Vec3> = vertices.iter().map(|v| all[*v as usize]).collect();
        let skin_triangles: Vec<[u32; 3]> = triangles.iter().map(|t| t.map(|v| index[v as usize])).filter(|t| t.iter().all(|v| *v != u32::MAX)).collect();
        if skin_triangles.is_empty() {
            return Err("This mesh has no head to grow hair on.".into());
        }
        let centre = chart_centre(&anchors);
        let adult = anchors.scaled(1.0 / s);
        let normals = vertex_normals(&skin, &skin_triangles);
        let mut density: Vec<f32> = skin.iter().zip(&normals).map(|(p, n)| hairline_density(&adult, centre / s, *p / s) * smoothstep(0.1, 0.4, n.dot((*p - centre).normalize_or_zero()))).collect();
        joined_by_place(&skin, &skin_triangles, &mut density);
        let scalp = Scalp::new(skin.clone(), skin_triangles.clone(), density, centre)?;
        let bounds = |p: &[Vec3]| p.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), q| (a.min(*q), b.max(*q)));
        let reach = Vec3::splat(0.06 * s);
        let near = |lo: Vec3, hi: Vec3| -> Vec<[u32; 3]> { triangles.iter().filter(|t| t.iter().any(|v| all[*v as usize].cmpge(lo - reach).all() && all[*v as usize].cmple(hi + reach).all())).copied().collect() };
        let split = |tris: &[[u32; 3]], of_head: bool, whole: &Field| -> Result<Field, String> {
            let own: Vec<[u32; 3]> = tris.iter().copied().filter(|t| t.iter().all(|v| on_head(*v as usize)) == of_head).collect();
            if own.is_empty() {
                return Ok(whole.clone());
            }
            Ok(only(Field::in_box_closed(&all, &own, &triangles, whole.cell, whole.origin, whole.origin + Vec3::new((whole.dims[0] - 1) as f32, (whole.dims[1] - 1) as f32, (whole.dims[2] - 1) as f32) * whole.cell)?, whole))
        };
        let (a, b) = bounds(&skin);
        let (lo, hi) = (a - Vec3::splat(FIELD_MARGIN * s), b + Vec3::splat(FIELD_MARGIN * s));
        let near_head = near(lo, hi);
        let whole = Field::in_box_closed(&all, &near_head, &triangles, FIELD_CELL * s, lo, hi)?;
        let field = split(&near_head, true, &whole)?;
        let (a, b) = bounds(&triangles.iter().flatten().map(|v| all[*v as usize]).collect::<Vec<_>>());
        let box_reach = Vec3::from(BODY_REACH) * ADULT_HEAD * s;
        let (lo, hi) = ((a - reach).max(-box_reach), (b + reach).min(Vec3::new(box_reach.x, anchors.top[1] + 0.03 * s, box_reach.z)));
        let near_body = near(lo, hi);
        let body_whole = Field::in_box_closed(&all, &near_body, &triangles, BODY_CELL * s, lo, hi)?;
        let body = split(&near_body, false, &body_whole)?;
        Ok(Head { origin, skin, skin_triangles, vertices, scalp, field, body, capsules: Vec::new(), anchors, whole })
    }
}

/// `connected_to_top` for a mesh whose seams repeat points: joined by place, then spread back to every copy.
fn joined_by_place(p: &[Vec3], triangles: &[[u32; 3]], density: &mut [f32]) {
    let mut order: Vec<u32> = (0..p.len() as u32).collect();
    let key = |v: u32| p[v as usize].to_array().map(|x| (x * 1.0e5).round() as i64);
    order.sort_by_key(|v| (key(*v), *v));
    let mut to = vec![0u32; p.len()];
    let mut first = order.first().copied().unwrap_or(0);
    for v in order {
        if key(v) != key(first) {
            first = v;
        }
        to[v as usize] = first;
    }
    let welded: Vec<[u32; 3]> = triangles.iter().map(|t| t.map(|v| to[v as usize])).collect();
    for v in 0..p.len() {
        let t = to[v] as usize;
        if t != v {
            density[t] = density[t].max(density[v]);
            density[v] = 0.0;
        }
    }
    connected_to_top(p, &welded, density);
    for v in 0..p.len() {
        density[v] = density[to[v] as usize];
    }
}
