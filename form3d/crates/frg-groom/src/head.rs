use frg_body::{BodyModel, Evaluated};
use frg_facesolve::Face;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::field::{Capsule, Field};
use crate::scalp::{rigid_fit, vertex_normals, Scalp};

pub(crate) const FIELD_CELL: f32 = 0.004;
pub(crate) const FIELD_MARGIN: f32 = 0.05;
const HAIRLINE_SOFT: f32 = 0.013;
const EAR_MID: [f32; 2] = [-0.014, 0.009];
const EAR_HALF: [f32; 2] = [0.033, 0.016];
pub(crate) const BODY_CELL: f32 = 0.008;
const BODY_REACH: f32 = 0.06;
const BODY_BOX: [[f32; 3]; 2] = [[-0.42, -0.96, -0.36], [0.42, 0.08, 0.32]];

/// Face and head points in the head frame (metres): `[left, right]` pairs, left being the body's +x side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchors {
    pub top: [f32; 3],
    pub forehead: [f32; 3],
    pub bridge: [f32; 3],
    pub nose_base: [f32; 3],
    pub mouth: [f32; 3],
    pub chin: [f32; 3],
    pub eye: [[f32; 3]; 2],
    pub brow: [[f32; 3]; 2],
    pub ear: [[f32; 3]; 2],
    pub jaw: [[f32; 3]; 2],
}

impl Anchors {
    pub fn get(&self, name: &str) -> Option<Vec3> {
        let pick = |v: [f32; 3]| Some(Vec3::from(v));
        match name {
            "top" => pick(self.top),
            "forehead" => pick(self.forehead),
            "bridge" => pick(self.bridge),
            "nose_base" => pick(self.nose_base),
            "mouth" => pick(self.mouth),
            "chin" => pick(self.chin),
            "eye_l" => pick(self.eye[0]),
            "eye_r" => pick(self.eye[1]),
            "brow_l" => pick(self.brow[0]),
            "brow_r" => pick(self.brow[1]),
            "ear_l" => pick(self.ear[0]),
            "ear_r" => pick(self.ear[1]),
            "jaw_l" => pick(self.jaw[0]),
            "jaw_r" => pick(self.jaw[1]),
            _ => None,
        }
    }

    /// The height of the lower face (nose base to chin), the unit the hairline and brow placement use.
    pub fn lower_face(&self) -> f32 {
        (self.nose_base[1] - self.chin[1]).abs().max(0.02)
    }
}

/// A head ready for grooming, in its head frame (metres, origin at the head joint of the body it came from, the
/// body's axes: +y up, +z front, +x the body's left): the head skin, the scalp with its hairline density, distance
/// fields of the closed body (`field` the head itself, the skin that moves with the head joint, over a fine grid
/// round it; `body` the rest of the body, neck, shoulders, chest and back, over a coarser grid, with the head taken
/// out; `whole` everything round the head on the fine grid, which growing and fitting use), body capsules (neck,
/// chest, shoulders, upper arms) and the face anchors. Hair dynamics carries `field` with the head and keeps `body`
/// in the world, so neither holds a copy of the other that stays behind when the head turns.
#[derive(Debug, Clone)]
pub struct Head {
    pub origin: Vec3,
    pub skin: Vec<Vec3>,
    pub skin_triangles: Vec<[u32; 3]>,
    pub vertices: Vec<u32>,
    pub scalp: Scalp,
    pub field: Field,
    pub body: Field,
    pub capsules: Vec<Capsule>,
    pub anchors: Anchors,
    pub whole: Field,
}

/// `own`, a field of part of a closed body, outside wherever `whole` (the same grid over the whole body) is nearer
/// to the rest of the body than to that part, so the rest reads as empty space.
pub(crate) fn only(mut own: Field, whole: &Field) -> Field {
    for (v, w) in own.values.iter_mut().zip(&whole.values) {
        if w.abs() + 1e-6 < v.abs() {
            *v = v.abs();
        }
    }
    own
}

fn lerp_table(table: &[(f32, f32)], x: f32) -> f32 {
    if x <= table[0].0 {
        return table[0].1;
    }
    for w in table.windows(2) {
        if x <= w[1].0 {
            let t = (x - w[0].0) / (w[1].0 - w[0].0);
            return w[0].1 + (w[1].1 - w[0].1) * t;
        }
    }
    table[table.len() - 1].1
}

pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The chart centre for a head with these anchors: between the ears and the top, a little forward of the ears.
pub fn chart_centre(a: &Anchors) -> Vec3 {
    let ear_y = 0.5 * (a.ear[0][1] + a.ear[1][1]);
    let ear_z = 0.5 * (a.ear[0][2] + a.ear[1][2]);
    Vec3::new(0.0, ear_y + 0.45 * (a.top[1] - ear_y), ear_z + 0.45 * (a.forehead[2] - ear_z))
}

/// Hair growth density (0 to 1) at a head-frame point: a hairline by azimuth round the chart centre (our table,
/// in head-relative heights; its side knots are placed by distance from the ear, so the sideburn stands just in
/// front of the ear and the hair closes round it to the nape), thinning out over 13 mm so the edge is a falloff of
/// fine hairs, not a line, with the ears left bare.
pub fn hairline_density(a: &Anchors, centre: Vec3, p: Vec3) -> f32 {
    let brow = 0.5 * (a.brow[0][1] + a.brow[1][1]);
    let ear = 0.5 * (a.ear[0][1] + a.ear[1][1]);
    let (ear_x, ear_z) = (0.5 * (a.ear[0][0] - a.ear[1][0]).abs(), 0.5 * (a.ear[0][2] + a.ear[1][2]));
    let front = brow + 0.95 * a.lower_face();
    let nape = a.mouth[1] - 0.15 * a.lower_face();
    let beside = |dz: f32| (0.8 * ear_x).atan2(ear_z + dz - centre.z).to_degrees();
    let table = [
        (0.0, front),
        (28.0, front + 0.004),
        (46.0, front - 0.006),
        (beside(0.06), ear + 0.04),
        (beside(0.05), ear + 0.012),
        (beside(0.044), ear - 0.006),
        (beside(0.022), ear - 0.008),
        (beside(-0.007), ear - 0.015),
        (beside(-0.016), ear - 0.035),
        (beside(-0.036), nape + 0.008),
        (180.0, nape),
    ];
    let az = p.x.atan2(p.z - centre.z).to_degrees().abs();
    let line = lerp_table(&table, az);
    let mut d = smoothstep(line - 0.4 * HAIRLINE_SOFT, line + 0.6 * HAIRLINE_SOFT, p.y);
    let off = off_ear(a, p);
    d *= smoothstep(0.0, 0.3, off);
    if off < 1.0 {
        d *= 1.0 - smoothstep(0.89, 0.94, p.x.abs() / ear_x);
    }
    d
}

/// How far outside the nearer ear's outline `p` is seen from the side, in half-axes of the outline (negative over
/// the ear, large away from the side of the head).
fn off_ear(a: &Anchors, p: Vec3) -> f32 {
    a.ear.iter().map(|e| Vec3::from(*e)).filter(|e| p.x * e.x > 0.0 && p.x.abs() > 0.6 * e.x.abs()).map(|e| Vec2::new((p.y - e.y - EAR_MID[0]) / EAR_HALF[0], (p.z - e.z - EAR_MID[1]) / EAR_HALF[1]).length() - 1.0).fold(10.0, f32::min)
}

/// Whether hair at `p` lies over an ear, where clipped hair is cut.
pub(crate) fn over_ear(a: &Anchors, p: Vec3) -> bool {
    off_ear(a, p) < 0.06
}

/// The skin the scalp may grow on: vertices at least half weighted to the neck joint or below it, in the connected
/// part that holds the head skin's vertices; on MPFB2 the head joint stops above the nape, so the neck's skin is
/// needed for a nape hairline.
fn head_and_neck_skin(model: &BodyModel, head: usize, head_skin: &[u32]) -> Vec<u32> {
    let neck = model.role("neck").and_then(|r| r.first().copied()).unwrap_or(head);
    let n = model.vertex_count();
    let keep: Vec<bool> = (0..n).map(|v| model.influences_of(v).iter().filter(|(j, _)| model.descends_from(*j, neck)).map(|(_, w)| *w).sum::<f32>() >= 0.5).collect();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for t in model.triangles() {
        if t.iter().all(|v| keep[*v as usize]) {
            for k in 1..3 {
                let (a, b) = (find(&mut parent, t[0]), find(&mut parent, t[k]));
                if a != b {
                    parent[a.max(b) as usize] = a.min(b);
                }
            }
        }
    }
    let Some(seed) = head_skin.iter().copied().find(|v| keep[*v as usize]) else { return head_skin.to_vec() };
    let root = find(&mut parent, seed);
    (0..n as u32).filter(|v| keep[*v as usize] && find(&mut parent, *v) == root).collect()
}

/// Clears the density of every vertex not joined to the top of the head through vertices that grow hair, so
/// surfaces inside the mouth and nose, which meet the scalp only through bare skin, grow none.
pub(crate) fn connected_to_top(p: &[Vec3], triangles: &[[u32; 3]], density: &mut [f32]) {
    let Some(top) = (0..p.len()).filter(|v| density[*v] > 0.0).max_by(|a, b| p[*a].y.total_cmp(&p[*b].y)) else { return };
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); p.len()];
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if density[a as usize] > 0.0 && density[b as usize] > 0.0 {
                adj[a as usize].push(b);
                adj[b as usize].push(a);
            }
        }
    }
    let mut keep = vec![false; p.len()];
    let mut stack = vec![top as u32];
    keep[top] = true;
    while let Some(v) = stack.pop() {
        for u in &adj[v as usize] {
            if !keep[*u as usize] {
                keep[*u as usize] = true;
                stack.push(*u);
            }
        }
    }
    for (d, k) in density.iter_mut().zip(keep) {
        if !k {
            *d = 0.0;
        }
    }
}

fn low_quartile(mut v: Vec<f32>) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    Some(v[v.len() / 4])
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

/// Independent pieces of work, for an app to run as it likes.
pub type Jobs<'a> = Vec<Box<dyn FnOnce() + Send + 'a>>;

impl Head {
    /// The head of an evaluated body: the face landmarks of frg-facesolve give the anchors, the head skin of the
    /// default body gives the mesh, and the body's own joints give the capsules.
    pub fn from_body(model: &BodyModel, body: &Evaluated) -> Result<Head, String> {
        Head::from_body_on(model, body, &|jobs| jobs.into_iter().for_each(|j| j()))
    }

    /// As `from_body`, with its four independent fields handed to `run`, which must finish them all before it
    /// returns: an app with threads can work on them side by side. The result is the same.
    pub fn from_body_on(model: &BodyModel, body: &Evaluated, run: &dyn Fn(Jobs)) -> Result<Head, String> {
        let face = Face::new(model)?;
        let head_joint = *model.role("head").and_then(|r| r.first()).ok_or("the body has no head joint")?;
        let world = |j: usize| -> Result<Vec3, String> { body.joints.get(j).map(|m| m.w_axis.truncate()).ok_or_else(|| format!("joint {j} is not evaluated")) };
        let origin = world(head_joint)?;
        let at = |v: u32| -> Vec3 { Vec3::from(body.positions[v as usize]) - origin };
        if body.positions.len() < model.vertex_count() {
            return Err("the evaluated body does not match the model".into());
        }
        let mark = |name: &str| -> Result<[f32; 3], String> { face.marker(name).map(|k| at(face.landmarks[k].vertex).to_array()).ok_or_else(|| format!("no {name} marker")) };
        let anchors = Anchors {
            top: mark("head_top")?,
            forehead: mark("forehead")?,
            bridge: mark("nose_bridge")?,
            nose_base: mark("nose_base")?,
            mouth: mark("mouth")?,
            chin: mark("chin")?,
            eye: [mark("eye_l")?, mark("eye_r")?],
            brow: [mark("brow_l")?, mark("brow_r")?],
            ear: [mark("ear_l")?, mark("ear_r")?],
            jaw: [mark("jaw_l")?, mark("jaw_r")?],
        };
        let mut index = vec![u32::MAX; model.vertex_count()];
        let vertices: Vec<u32> = head_and_neck_skin(model, head_joint, &face.head.skin);
        for (k, v) in vertices.iter().enumerate() {
            index[*v as usize] = k as u32;
        }
        let skin: Vec<Vec3> = vertices.iter().map(|v| at(*v)).collect();
        let skin_triangles: Vec<[u32; 3]> = model.triangles().iter().filter_map(|t| {
            let m = t.map(|v| index[v as usize]);
            m.iter().all(|x| *x != u32::MAX).then_some(m)
        }).collect();
        let centre = chart_centre(&anchors);
        let normals = vertex_normals(&skin, &skin_triangles);
        let mut density: Vec<f32> = skin.iter().zip(&normals).map(|(p, n)| hairline_density(&anchors, centre, *p) * smoothstep(0.1, 0.4, n.dot((*p - centre).normalize_or_zero()))).collect();
        connected_to_top(&skin, &skin_triangles, &mut density);
        let scalp = Scalp::new(skin.clone(), skin_triangles.clone(), density, centre)?;
        let all: Vec<Vec3> = body.positions.iter().map(|p| Vec3::from(*p) - origin).collect();
        let near = |lo: Vec3, hi: Vec3| -> Vec<[u32; 3]> {
            let reach = Vec3::splat(BODY_REACH);
            model.triangles().iter().filter(|t| t.iter().any(|v| all[*v as usize].cmpge(lo - reach).all() && all[*v as usize].cmple(hi + reach).all())).copied().collect()
        };
        let skin_lo = skin.iter().fold(Vec3::splat(f32::INFINITY), |m, p| m.min(*p)) - Vec3::splat(FIELD_MARGIN);
        let skin_hi = skin.iter().fold(Vec3::splat(f32::NEG_INFINITY), |m, p| m.max(*p)) + Vec3::splat(FIELD_MARGIN);
        let closed = model.triangles();
        let moves: Vec<bool> = (0..model.vertex_count()).map(|v| model.influences_of(v).iter().filter(|(j, _)| model.descends_from(*j, head_joint)).map(|(_, w)| *w).sum::<f32>() >= 0.5).collect();
        let of_head = |t: &[u32; 3]| t.iter().all(|v| moves[*v as usize]);
        let near_head = near(skin_lo, skin_hi);
        let head_tris: Vec<[u32; 3]> = near_head.iter().copied().filter(|t| of_head(t)).collect();
        let (lo, hi) = (Vec3::from(BODY_BOX[0]), Vec3::from(BODY_BOX[1]));
        let near_body = near(lo, hi);
        let rest_tris: Vec<[u32; 3]> = near_body.iter().copied().filter(|t| !of_head(t)).collect();
        let mut made: [Option<Result<Field, String>>; 4] = Default::default();
        let wanted = [(&near_head, FIELD_CELL, skin_lo, skin_hi), (&head_tris, FIELD_CELL, skin_lo, skin_hi), (&near_body, BODY_CELL, lo, hi), (&rest_tris, BODY_CELL, lo, hi)];
        let all_points = &all;
        let jobs: Jobs = made.iter_mut().zip(wanted).filter(|(_, (t, ..))| !t.is_empty()).map(|(slot, (t, cell, lo, hi))| -> Box<dyn FnOnce() + Send + '_> { Box::new(move || *slot = Some(Field::in_box_closed(all_points, t, closed, cell, lo, hi))) }).collect();
        run(jobs);
        let [whole, field, body_whole, body_field] = made;
        let none = || Err("a field needs triangles and a positive cell size".to_string());
        let (whole, body_whole) = (whole.unwrap_or_else(none)?, body_whole.unwrap_or_else(none)?);
        let field = match field {
            Some(f) => only(f?, &whole),
            None => whole.clone(),
        };
        let body_field = match body_field {
            Some(f) => only(f?, &body_whole),
            None => body_whole,
        };
        let role = |name: &str| model.role(name).and_then(|r| r.first().copied());
        let strongest: Vec<usize> = (0..model.vertex_count()).map(|v| model.influences_of(v).first().map_or(usize::MAX, |i| i.0)).collect();
        let radius = |a: Vec3, b: Vec3, joints: &[usize], fallback: f32| -> f32 {
            let d: Vec<f32> = (0..model.vertex_count()).filter(|v| joints.contains(&strongest[*v])).map(|v| segment_distance(Vec3::from(body.positions[v]), a, b)).collect();
            low_quartile(d).unwrap_or(fallback)
        };
        let mut capsules = Vec::new();
        let mut add = |a: Vec3, b: Vec3, r: f32| capsules.push(Capsule { a: (a - origin).to_array(), b: (b - origin).to_array(), radius: r });
        if let Some(neck) = role("neck") {
            let (a, b) = (world(neck)?, origin);
            add(a, b, 0.92 * radius(a, b, &[neck], 0.055));
        }
        let spine: Vec<usize> = model.role("spine").map(|s| s.to_vec()).unwrap_or_default();
        if spine.len() >= 2 {
            let (a, b) = (world(spine[spine.len() - 1])?, world(spine[spine.len() / 2])?);
            let mut d: Vec<f32> = (0..model.vertex_count()).filter(|v| spine.contains(&strongest[*v])).map(|v| segment_distance(Vec3::from(body.positions[v]), a, b)).collect();
            d.sort_by(|x, y| x.total_cmp(y));
            if !d.is_empty() {
                let (shallow, wide) = (d[d.len() / 10], d[d.len() / 2]);
                let side = Vec3::X * (0.8 * (wide - shallow).max(0.0));
                add(a + side, b + side, shallow);
                add(a - side, b - side, shallow);
            }
        }
        for side in ["l", "r"] {
            if let (Some(c), Some(u), Some(l)) = (role(&format!("clavicle_{side}")), role(&format!("upperarm_{side}")), role(&format!("lowerarm_{side}"))) {
                let (pc, pu, pl) = (world(c)?, world(u)?, world(l)?);
                add(pc, pu, 0.9 * radius(pc, pu, &[c], 0.06));
                add(pu, pl, 0.95 * radius(pu, pl, &[u], 0.045));
            }
        }
        Ok(Head { origin, skin, skin_triangles, vertices, scalp, field, body: body_field, capsules, anchors, whole })
    }

    /// Where this head went in another evaluation of the same body model (a pose or a shape): the rotation and
    /// translation from this head frame to that body's world, fitted to the scalp.
    pub fn follow(&self, body: &Evaluated) -> (Quat, Vec3) {
        let posed: Vec<Vec3> = self.vertices.iter().map(|v| body.positions.get(*v as usize).map_or(Vec3::ZERO, |p| Vec3::from(*p))).collect();
        let w: Vec<f32> = self.scalp.density.iter().map(|d| 0.2 + d).collect();
        rigid_fit(&self.skin, &posed, &w)
    }

    /// The skin vertices of this head in another evaluation of the same body, in this head's frame after
    /// `follow`'s rigid motion is taken out (the shape and expression change only).
    pub fn reshaped(&self, body: &Evaluated) -> Vec<Vec3> {
        let (q, t) = self.follow(body);
        let inv = q.inverse();
        self.vertices.iter().map(|v| body.positions.get(*v as usize).map_or(Vec3::ZERO, |p| inv * (Vec3::from(*p) - t))).collect()
    }
}
