use frg_body::{BodyModel, Evaluated, Kind, Options, Pose, Shape};
use frg_facesolve::{landmarks, Head};
use glam::{Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::contour::LipContour;
use crate::teeth::Dentition;

const REFERENCE_MOUTH_MM: f32 = 47.0;
const CAVITY_MM: f32 = 25.0;
const PROBES: [f32; 4] = [2.0, 4.0, 6.0, 8.0];
const CORNER_REACH: f32 = 1.1;
const LOWER_REACH: f32 = 1.3;
pub const SKIN_CLEARANCE_MM: f32 = 1.0;
pub const SEAT_LIMIT_MM: f32 = 8.0;
const SKIN_WINDOW_M: f32 = 0.012;

/// How the mouth frame sits in a head, in millimetres and degrees: the upper incisal edges `incisal_drop` below
/// the mouth line; their labial faces `lip_gap` behind the upper lip's inner face where the head has a mouth
/// cavity (MPFB2), or `lip_thickness` behind its front where it has none (MHR), the faces reaching `labial_reach`
/// ahead of the incisal point (`Dentition::labial_reach` measures it); the bite plane rising toward the back by
/// `occlusal_tilt`; `scale` (or, when unset, the mouth width over 47 mm, kept within 0.88 to 1.12); and a final
/// `nudge` in the mouth frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlacementParams {
    pub incisal_drop: f32,
    pub lip_gap: f32,
    pub lip_thickness: f32,
    pub labial_reach: f32,
    pub occlusal_tilt: f32,
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub nudge: [f32; 3],
}

impl Default for PlacementParams {
    fn default() -> Self {
        PlacementParams { incisal_drop: 2.0, lip_gap: 0.8, lip_thickness: 12.5, labial_reach: 1.4, occlusal_tilt: 8.0, scale: None, nudge: [0.0; 3] }
    }
}

/// The lower jaw's own motion in the mouth frame: `open` degrees about the hinge (positive opens), then
/// `forward` and `side` millimetres (side toward the body's left).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Jaw {
    pub open: f32,
    pub forward: f32,
    pub side: f32,
}

/// Where a dentition sits in a frg-body head and how it rides it. `mouth` maps the mouth frame (millimetres) to
/// the rest body (metres); the upper arch rides the head joint, the lower arch and tongue ride the jaw joint
/// where the base has one (MHR `c_jaw`) and the head joint with our hinge where it has not (MPFB2). `hinge` is
/// the jaw's pivot in the mouth frame. `lip_frame` maps the frontal lip plane (millimetres, origin at the mouth
/// line, body axes) to the rest body, and `lips` is a first lip contour there from the landmarks.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub kind: Kind,
    pub head: usize,
    pub jaw: Option<usize>,
    pub head_rest: Mat4,
    pub jaw_rest: Option<Mat4>,
    pub mouth: Mat4,
    pub hinge: Vec3,
    pub scale: f32,
    pub cavity: bool,
    pub lip_frame: Mat4,
    pub lips: LipContour,
}

fn hits(e: &Evaluated, origin: Vec3) -> Vec<(f32, f32)> {
    let p = |i: u32| Vec3::from(e.positions[i as usize]);
    let q = Vec2::new(origin.x, origin.y);
    let mut out = Vec::new();
    for t in e.indices.as_chunks::<3>().0 {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let (a2, b2, c2) = (a.truncate(), b.truncate(), c.truncate());
        let d = (b2 - a2).perp_dot(c2 - a2);
        if d.abs() < 1e-14 {
            continue;
        }
        let l1 = (b2 - q).perp_dot(c2 - q) / d;
        let l2 = (c2 - q).perp_dot(a2 - q) / d;
        let l3 = 1.0 - l1 - l2;
        if l1 >= 0.0 && l2 >= 0.0 && l3 >= 0.0 {
            out.push((l1 * a.z + l2 * b.z + l3 * c.z, (b - a).cross(c - a).z));
        }
    }
    out.sort_by(|x, y| y.0.total_cmp(&x.0));
    out
}

/// The triangles of `e` whose shadow on the xy plane comes within `margin` metres of the points' xy bounds, each
/// with its index in the body's triangle list last.
fn near_triangles(e: &Evaluated, points: &[Vec3], margin: f32) -> Vec<[u32; 4]> {
    let (lo, hi) = points.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), p| (a.min(p.truncate()), b.max(p.truncate())));
    let (lo, hi) = (lo - Vec2::splat(margin), hi + Vec2::splat(margin));
    let p = |i: u32| Vec2::from_slice(&e.positions[i as usize][..2]);
    e.indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            let (a, b) = (p(t[0]).min(p(t[1])).min(p(t[2])), p(t[0]).max(p(t[1])).max(p(t[2])));
            a.x <= hi.x && b.x >= lo.x && a.y <= hi.y && b.y >= lo.y
        })
        .map(|(f, t)| [t[0], t[1], t[2], f as u32])
        .collect()
}

/// The frontmost skin depth (z, metres) over `w`'s xy among `tris`, counting only skin no more than
/// `SKIN_WINDOW_M` behind `w` (the far side of the head, or skin seen through a parted mouth, does not count), or
/// none.
fn front_at(e: &Evaluated, tris: &[[u32; 3]], w: Vec3) -> Option<f32> {
    let p = |i: u32| Vec3::from(e.positions[i as usize]);
    let q = w.truncate();
    let mut best: Option<f32> = None;
    for t in tris {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let (a2, b2, c2) = (a.truncate(), b.truncate(), c.truncate());
        let d = (b2 - a2).perp_dot(c2 - a2);
        if d.abs() < 1e-14 {
            continue;
        }
        let l1 = (b2 - q).perp_dot(c2 - q) / d;
        let l2 = (c2 - q).perp_dot(a2 - q) / d;
        let l3 = 1.0 - l1 - l2;
        if l1 >= 0.0 && l2 >= 0.0 && l3 >= 0.0 {
            let z = l1 * a.z + l2 * b.z + l3 * c.z;
            if z >= w.z - SKIN_WINDOW_M {
                best = Some(best.map_or(z, |m: f32| m.max(z)));
            }
        }
    }
    best
}

impl Placement {
    /// Places the mouth in `model`'s head for the body `shape` evaluated with `options` at rest.
    pub fn fit(model: &BodyModel, shape: &Shape, options: &Options, p: &PlacementParams) -> Result<Placement, String> {
        let rest = model.evaluate(shape, &Pose::default(), options)?;
        let head_info = Head::new(model)?;
        let marks = landmarks(model, &head_info)?;
        let at = |name: &str| -> Result<Vec3, String> {
            let l = marks.iter().find(|l| l.name == name).ok_or_else(|| format!("{}: no {name} landmark", model.name))?;
            Ok(Vec3::from(rest.positions[l.vertex as usize]) * 1000.0)
        };
        let (mouth, corner_l, corner_r) = (at("mouth")?, at("mouth_l")?, at("mouth_r")?);
        let (lip_upper, lip_lower, nose, chin) = (at("lip_upper")?, at("lip_lower")?, at("nose_base")?, at("chin")?);
        let ear = (at("ear_l")? + at("ear_r")?) * 0.5;
        let width = (corner_l - corner_r).length();
        let scale = p.scale.unwrap_or((width / REFERENCE_MOUTH_MM).clamp(0.88, 1.12)).clamp(0.5, 2.0);
        let mid_x = 0.5 * (corner_l.x + corner_r.x);
        let mut front = f32::NEG_INFINITY;
        let mut inner: Option<f32> = None;
        for k in PROBES {
            let probe = Vec3::new(mid_x, mouth.y + k * scale, 0.0) / 1000.0;
            let ray: Vec<(f32, f32)> = hits(&rest, probe).into_iter().map(|(z, n)| (z * 1000.0, n)).collect();
            let Some(f) = ray.first().map(|h| h.0) else { continue };
            front = front.max(f);
            if let Some(z) = ray.iter().skip(1).find(|h| h.1 < 0.0 && f - h.0 < CAVITY_MM * scale).map(|h| h.0) {
                inner = Some(inner.map_or(z, |i: f32| i.min(z)));
            }
        }
        if !front.is_finite() {
            front = lip_upper.z;
        }
        let labial = match inner {
            Some(z) => z - p.lip_gap * scale,
            None => front - p.lip_thickness * scale,
        };
        let tilt = p.occlusal_tilt.to_radians();
        let (s, c) = tilt.sin_cos();
        let axes = Mat4::from_cols(Vec3::X.extend(0.0), Vec3::new(0.0, c, s).extend(0.0), Vec3::new(0.0, -s, c).extend(0.0), glam::Vec4::W);
        let origin = Vec3::new(mid_x, mouth.y - p.incisal_drop * scale, labial - p.labial_reach * scale);
        let to_m = Mat4::from_scale(Vec3::splat(0.001));
        let frame = to_m * Mat4::from_translation(origin) * axes * Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(Vec3::from(p.nudge));
        let head = *model.role("head").and_then(|r| r.first()).ok_or("the body has no head joint")?;
        let jaw = model.joint("c_jaw");
        let hinge_world = match jaw {
            Some(j) => rest.joints[j].w_axis.truncate(),
            None => Vec3::new(mid_x, ear.y - 0.15 * (ear.y - mouth.y), ear.z + 0.2 * (lip_upper.z - ear.z)) / 1000.0,
        };
        let hinge = frame.inverse().transform_point3(hinge_world);
        let lip_frame = to_m * Mat4::from_translation(Vec3::new(mid_x, mouth.y, mouth.z));
        let corner_y = 0.5 * (corner_l.y + corner_r.y);
        let mut lips = LipContour {
            center: [0.0, corner_y - mouth.y],
            roll: (corner_l.y - corner_r.y).atan2(corner_l.x - corner_r.x),
            half_width: 0.5 * width * CORNER_REACH,
            upper: 0.42 * (nose.y - mouth.y) + (mouth.y - corner_y),
            notch: 0.12 * (nose.y - mouth.y),
            lower: (LOWER_REACH * (mouth.y - lip_lower.y)).min(0.45 * (mouth.y - chin.y)) - (mouth.y - corner_y),
            opening: mouth.y - corner_y,
            ..Default::default()
        };
        lips.clamp();
        Ok(Placement {
            kind: model.kind,
            head,
            jaw,
            head_rest: rest.joints[head],
            jaw_rest: jaw.map(|j| rest.joints[j]),
            mouth: frame,
            hinge,
            scale,
            cavity: inner.is_some(),
            lip_frame,
            lips,
        })
    }

    /// The jaw's own motion in the mouth frame.
    pub fn jaw_motion(&self, jaw: &Jaw) -> Mat4 {
        Mat4::from_translation(Vec3::new(jaw.side, 0.0, jaw.forward)) * crate::occlusion::hinge(self.hinge, jaw.open.to_radians())
    }

    /// The upper arch's matrix (mouth frame millimetres to world metres) for an evaluated body's joint matrices.
    pub fn upper(&self, joints: &[Mat4]) -> Mat4 {
        joints.get(self.head).map_or(Mat4::IDENTITY, |h| *h * self.head_rest.inverse()) * self.mouth
    }

    /// The lower arch's and tongue's matrix: the jaw joint's motion (MHR) or the head's (MPFB2), then `jaw`.
    pub fn lower(&self, joints: &[Mat4], jaw: &Jaw) -> Mat4 {
        let ride = match (self.jaw, self.jaw_rest) {
            (Some(j), Some(rest)) => joints.get(j).map_or(Mat4::IDENTITY, |m| *m * rest.inverse()),
            _ => joints.get(self.head).map_or(Mat4::IDENTITY, |h| *h * self.head_rest.inverse()),
        };
        ride * self.mouth * self.jaw_motion(jaw)
    }

    /// The map from `model`'s rest space and units (where frg-facesolve's `JawMotion` lives) to the rest body
    /// `fit` placed the mouth in (metres, at `options`): a uniform scale and a translation fitted by least squares
    /// over the vertices the head joint carries. Pass the shape and options given to `fit`; compute it once per shape.
    pub fn rest_map(&self, model: &BodyModel, shape: &Shape, options: &Options) -> Result<Mat4, String> {
        let rest = model.rest(shape);
        let placed = model.evaluate(shape, &Pose::default(), options)?;
        let pairs: Vec<(Vec3, Vec3)> = (0..model.vertex_count().min(rest.positions.len()).min(placed.positions.len()))
            .filter(|v| model.influences_of(*v).first().is_some_and(|d| model.descends_from(d.0, self.head)))
            .map(|v| (rest.positions[v], Vec3::from(placed.positions[v])))
            .collect();
        if pairs.len() < 3 {
            return Err(format!("{}: too few head vertices to map the rest space", model.name));
        }
        let n = pairs.len() as f32;
        let (xm, ym) = pairs.iter().fold((Vec3::ZERO, Vec3::ZERO), |(a, b), (x, y)| (a + *x / n, b + *y / n));
        let (num, den) = pairs.iter().fold((0.0f32, 0.0f32), |(u, w), (x, y)| (u + (*x - xm).dot(*y - ym), w + (*x - xm).length_squared()));
        if den <= 0.0 {
            return Err(format!("{}: the head vertices do not span a volume", model.name));
        }
        let s = num / den;
        Ok(Mat4::from_translation(ym - xm * s) * Mat4::from_scale(Vec3::splat(s)))
    }

    /// The `Jaw` that makes the lower arch follow the face rig's lower-jaw rigid motion (frg-facesolve's
    /// `FaceRig::jaw_motion`, its `total`), so a jaw opened through expressions or a jaw edit opens the teeth. The
    /// motion is taken into the mouth frame through `rest_map`; its turn about the frame's x axis is `open`, and
    /// where it moves this placement's hinge gives `forward` and `side`. On MHR this adds to the ride on `c_jaw`
    /// (which only a skinned opening turns); on MPFB2 the lower arch turns about `hinge`. A turn about other axes
    /// and a vertical shift of the hinge are not carried.
    pub fn jaw_from(&self, rest_map: &Mat4, motion: &frg_facesolve::JawMotion) -> Jaw {
        let m = self.mouth.inverse() * *rest_map * motion.total * rest_map.inverse() * self.mouth;
        let y = m.transform_vector3(Vec3::Y);
        let open = y.z.atan2(y.y);
        let moved = m.transform_point3(self.hinge) - self.hinge;
        Jaw { open: open.to_degrees(), forward: moved.z, side: moved.x }
    }

    /// Moves the mouth frame straight back (world -z) until no vertex of `teeth` (crowns and cuffs, the lower arch
    /// at each skin's `Jaw`) lies in front of any of `skins` (evaluations of the same shape in the rest pose: the
    /// rest face and the expressions the app offers, since an expression can draw the skin under the nose back over
    /// the gums or the cheeks in over the lower arch), plus `SKIN_CLEARANCE_MM`, at most `SEAT_LIMIT_MM`; body
    /// triangles in `skip` (a `MouthOpening`'s band) do not count. Returns how far it moved, in millimetres.
    pub fn seat_inside(&mut self, skins: &[(&Evaluated, Jaw)], skip: &[u32], teeth: &Dentition) -> f32 {
        let upper: Vec<Vec3> = teeth.arch_mesh(true).positions.into_iter().map(Vec3::from).collect();
        let lower: Vec<Vec3> = teeth.arch_mesh(false).positions.into_iter().map(Vec3::from).collect();
        let skip: std::collections::BTreeSet<u32> = skip.iter().copied().collect();
        let tris: Vec<Vec<[u32; 3]>> = skins
            .iter()
            .map(|(s, _)| {
                let all = near_triangles(s, &upper.iter().chain(&lower).map(|p| self.mouth.transform_point3(*p)).collect::<Vec<_>>(), 0.03);
                all.into_iter().filter(|t| !skip.contains(&t[3])).map(|t| [t[0], t[1], t[2]]).collect()
            })
            .collect();
        let mut moved = 0.0f32;
        for _ in 0..4 {
            let mut worst = 0.0f32;
            for ((skin, jaw), near) in skins.iter().zip(&tris) {
                let (mu, ml) = (self.upper(&skin.joints), self.lower(&skin.joints, jaw));
                for w in upper.iter().map(|p| mu.transform_point3(*p)).chain(lower.iter().map(|p| ml.transform_point3(*p))) {
                    if let Some(front) = front_at(skin, near, w) {
                        worst = worst.max((w.z - front) * 1000.0 + SKIN_CLEARANCE_MM);
                    }
                }
            }
            if worst <= 1e-3 || moved >= SEAT_LIMIT_MM {
                break;
            }
            let step = worst.min(SEAT_LIMIT_MM - moved);
            self.mouth = Mat4::from_translation(Vec3::new(0.0, 0.0, -step * 0.001)) * self.mouth;
            self.hinge += self.mouth.inverse().transform_vector3(Vec3::new(0.0, 0.0, step * 0.001));
            moved += step;
        }
        moved
    }

    /// The lip frame's matrix for an evaluated body: it rides the head.
    pub fn lips_world(&self, joints: &[Mat4]) -> Mat4 {
        joints.get(self.head).map_or(Mat4::IDENTITY, |h| *h * self.head_rest.inverse()) * self.lip_frame
    }
}
