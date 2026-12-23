use std::collections::BTreeMap;

use frg_body::{BodyModel, Options, Pose, Shape};
use frg_facesolve::{landmarks, Head};
use glam::{DMat3, DMat4, DQuat, DVec2, DVec3, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::eval::{Evaluated, Params};
use crate::geom::{boundary_loops, neck_plane, smoothstep};
use crate::pack::GnmModel;

const ANGLES: usize = 96;
const LEVELS: usize = 9;
/// The smallest and largest scale a GNM head may have on a body, as shares of the one that fits the body's face: a head
/// too large for its body is a child's proportion too.
pub const SCALE_RANGE: [f64; 2] = [0.85, 1.15];
/// How far the height of the body a head is used on, and the size of that body's own head, may be from the fitted
/// body's before the head must be fitted again.
const BODY_SLACK: [f64; 2] = [0.01, 0.03];
/// The markers a body's head is measured by: on the skull, where no pose or expression moves them against each other.
const SKULL: [&str; 5] = ["head_top", "ear_l", "ear_r", "nose_bridge", "forehead"];

/// How a GNM head joins a body: the cut plane's height above GNM's neck plane, the seam strip's width (GNM's cut
/// lies that far above the body's, on the body's own neck surface, so the strip between them is a true band), the
/// band above the seam over which
/// GNM's neck blends from the body's neck surface to its own shape and from the body's skinning to riding the
/// body's head joint, the head's scale (none fits it from the face markers; within `SCALE_RANGE` of that fit), the radius of the body region the cut
/// removes, and the markers the placement fits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AttachOptions {
    pub cut_m: f64,
    pub seam_m: f64,
    pub band_m: f64,
    pub scale: Option<f64>,
    pub remove_radius_m: f64,
    pub markers: Vec<String>,
}

impl Default for AttachOptions {
    fn default() -> Self {
        AttachOptions {
            cut_m: 0.065,
            seam_m: 0.002,
            band_m: 0.03,
            scale: None,
            remove_radius_m: 0.13,
            markers: [
                "nose_bridge", "nose_tip", "nose_base", "lip_upper", "mouth", "lip_lower", "chin", "eye_l", "eye_r", "brow_l", "brow_r", "mouth_l", "mouth_r", "jaw_l", "jaw_r", "ear_l",
                "ear_r", "forehead", "head_top",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

impl AttachOptions {
    fn check(&self) -> Result<(), String> {
        let good = |x: f64, zero: bool| x.is_finite() && (x > 0.0 || (zero && x == 0.0));
        if good(self.band_m, false) && good(self.seam_m, true) && good(self.remove_radius_m, false) && self.cut_m.is_finite() && self.scale.is_none_or(|s| good(s, false)) {
            return Ok(());
        }
        Err("a GNM head needs a band, a removal radius and a scale above zero, a seam of zero or more and a finite cut height".into())
    }
}

/// Where a vertex of a joined mesh comes from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Body(u32),
    BodyCut(u32, u32, f32),
    Gnm(u32),
    GnmCut(u32, u32, f32),
}

/// The part of a joined mesh a vertex belongs to.
pub const PART_BODY: u8 = 0;
pub const PART_SKIN: u8 = 1;

/// A body with a GNM head: welded positions and normals in metres, triangles, each vertex's part (`PART_BODY`, or 1
/// plus the GNM component index: 1 skin, 2 left eye, 3 right eye, 4 upper teeth and gums, 5 lower teeth and gums, 6
/// tongue) and where it comes from.
#[derive(Debug, Clone, Default)]
pub struct Joined {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub parts: Vec<u8>,
    pub sources: Vec<Source>,
    pub seam: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Binding {
    tri: u32,
    bary: [f64; 3],
    offset: f64,
}

/// A GNM head fitted onto a body's neck, for one body shape and one GNM identity: the similarity that places the
/// head on the body's face markers, the cut plane, the body triangles kept and clipped, GNM's kept and clipped
/// triangles, the radial blend of GNM's neck onto the body's over the band, the seam strip between the two cut
/// loops, and the binding of GNM's band to the body's skinned surface. `evaluate` joins a posed body and a GNM
/// evaluation (expression and eye rotations; neck and head rotations zero) so the head follows the body's head
/// joint and the band follows its neck.
#[derive(Debug, Clone)]
pub struct GnmHead {
    scale: f64,
    rotation: DQuat,
    translation: DVec3,
    plane: (DVec3, DVec3),
    marker_rms_m: f64,
    seam_gap_m: f64,
    head_range: [f64; 2],
    height_m: f64,
    skull: Vec<u32>,
    skull_m: f64,
    head_joint: usize,
    rest_head: DMat4,
    body_tris: Vec<[u32; 3]>,
    body_cut: Vec<(u32, u32, f64)>,
    gnm_tris: Vec<[u32; 3]>,
    gnm_cut: Vec<(u32, u32, f64)>,
    gnm_kept: Vec<u32>,
    warp: Vec<DVec3>,
    delta: Vec<DVec3>,
    weight: Vec<f64>,
    binding: Vec<Option<Binding>>,
    binding_tris: Vec<[u32; 3]>,
    strip: Vec<[u32; 3]>,
    body_loop: Vec<u32>,
    gnm_loop: Vec<u32>,
    parts: Vec<u8>,
    body_vertices: usize,
    still: [usize; 2],
}

/// The eigenvector of the largest eigenvalue of a symmetric 4 by 4 matrix, by cyclic Jacobi rotations.
fn top_eigenvector(mut a: [[f64; 4]; 4]) -> [f64; 4] {
    let mut v = [[0.0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..64 {
        let off: f64 = (0..4).flat_map(|i| (0..4).filter(move |j| *j != i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        if off < 1e-30 {
            break;
        }
        for p in 0..4 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (akp, akq) = (row[p], row[q]);
                    row[p] = c * akp - s * akq;
                    row[q] = s * akp + c * akq;
                }
                let (rp, rq) = (a[p], a[q]);
                for k in 0..4 {
                    a[p][k] = c * rp[k] - s * rq[k];
                    a[q][k] = s * rp[k] + c * rq[k];
                }
                for row in v.iter_mut() {
                    let (vp, vq) = (row[p], row[q]);
                    row[p] = c * vp - s * vq;
                    row[q] = s * vp + c * vq;
                }
            }
        }
    }
    let best = (0..4).max_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j])).unwrap_or(0);
    [v[0][best], v[1][best], v[2][best], v[3][best]]
}

/// The similarity that best maps `src` onto `dst` (least squares): Horn's closed form, the rotation as the
/// quaternion of the largest eigenvalue of his 4 by 4 matrix (by cyclic Jacobi rotations), the scale as the ratio
/// of the rotated cross term to the source spread unless it is fixed.
fn similarity(src: &[DVec3], dst: &[DVec3], fixed: Option<f64>) -> (f64, DQuat, DVec3, f64) {
    let n = src.len() as f64;
    let (cs, cd) = (src.iter().copied().sum::<DVec3>() / n, dst.iter().copied().sum::<DVec3>() / n);
    let mut s = [[0.0f64; 3]; 3];
    let mut var = 0.0;
    for (p, q) in src.iter().zip(dst) {
        let (a, b) = ((*p - cs).to_array(), (*q - cd).to_array());
        for (i, row) in s.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += a[i] * b[j];
            }
        }
        var += (*p - cs).length_squared();
    }
    let [[sxx, sxy, sxz], [syx, syy, syz], [szx, szy, szz]] = s;
    let m = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let v = top_eigenvector(m);
    let q = DQuat::from_xyzw(v[1], v[2], v[3], v[0]).normalize();
    let r = DMat3::from_quat(q);
    let mut num = 0.0;
    for (s, d) in src.iter().zip(dst) {
        num += (*d - cd).dot(r * (*s - cs));
    }
    let s = fixed.unwrap_or(num / var.max(1e-12));
    let t = cd - r * cs * s;
    let rms = (src.iter().zip(dst).map(|(a, b)| (r * *a * s + t - *b).length_squared()).sum::<f64>() / n).sqrt();
    (s, q, t, rms)
}

struct Frame {
    origin: DVec3,
    normal: DVec3,
    e1: DVec3,
    e2: DVec3,
}

impl Frame {
    fn local(&self, p: DVec3) -> (f64, DVec2) {
        let d = p - self.origin;
        (d.dot(self.normal), DVec2::new(d.dot(self.e1), d.dot(self.e2)))
    }

    fn world(&self, h: f64, q: DVec2) -> DVec3 {
        self.origin + self.normal * h + self.e1 * q.x + self.e2 * q.y
    }
}

fn ray_hit(segments: &[(DVec2, DVec2)], dir: DVec2) -> Option<f64> {
    let mut best: Option<f64> = None;
    for (a, b) in segments {
        let e = *b - *a;
        let den = dir.perp_dot(e);
        if den.abs() < 1e-14 {
            continue;
        }
        let t = a.perp_dot(e) / den;
        let u = a.perp_dot(dir) / den;
        if t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&u) && best.is_none_or(|x| t > x) {
            best = Some(t);
        }
    }
    best
}

fn slice(points: &[(f64, DVec2)], tris: &[[u32; 3]], h: f64) -> Vec<(DVec2, DVec2)> {
    let mut out = Vec::new();
    for t in tris {
        let mut hits = Vec::with_capacity(2);
        for e in 0..3 {
            let (a, b) = (points[t[e] as usize], points[t[(e + 1) % 3] as usize]);
            if (a.0 - h) * (b.0 - h) < 0.0 {
                let s = (h - a.0) / (b.0 - a.0);
                hits.push(a.1.lerp(b.1, s));
            }
        }
        if hits.len() == 2 {
            out.push((hits[0], hits[1]));
        }
    }
    out
}

fn radii(points: &[(f64, DVec2)], tris: &[[u32; 3]], band: f64) -> Vec<Vec<Option<f64>>> {
    (0..LEVELS)
        .map(|l| {
            let h = band * (l as f64 + 0.02) / (LEVELS - 1) as f64;
            let segs = slice(points, tris, h);
            (0..ANGLES).map(|a| ray_hit(&segs, DVec2::from_angle(std::f64::consts::TAU * a as f64 / ANGLES as f64))).collect()
        })
        .collect()
}

fn lookup(grid: &[Vec<Option<f64>>], h: f64, angle: f64, band: f64) -> Option<f64> {
    let lf = (h / band * (LEVELS - 1) as f64).clamp(0.0, (LEVELS - 1) as f64);
    let af = angle.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * ANGLES as f64;
    let (l0, a0) = (lf.floor() as usize, af.floor() as usize % ANGLES);
    let (l1, a1) = ((l0 + 1).min(LEVELS - 1), (a0 + 1) % ANGLES);
    let (tl, ta) = (lf - lf.floor(), af - af.floor());
    let v = [grid[l0][a0], grid[l0][a1], grid[l1][a0], grid[l1][a1]];
    let w = [(1.0 - tl) * (1.0 - ta), (1.0 - tl) * ta, tl * (1.0 - ta), tl * ta];
    let (mut s, mut ws) = (0.0, 0.0);
    for (x, k) in v.iter().zip(w) {
        if let Some(x) = x {
            s += x * k;
            ws += k;
        }
    }
    (ws > 1e-9).then(|| s / ws)
}

struct Cut {
    tris: Vec<[u32; 3]>,
    cut: Vec<(u32, u32, f64)>,
    boundary: Vec<u32>,
}

fn clip(count: usize, tris: &[[u32; 3]], above: &dyn Fn(u32) -> f64, removable: &dyn Fn(&[u32; 3]) -> bool, keep_above: bool) -> Cut {
    let side = |v: u32| if keep_above { above(v) > 0.0 } else { above(v) <= 0.0 };
    let mut cut: Vec<(u32, u32, f64)> = Vec::new();
    let mut at: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    let mut out = Vec::new();
    let mut new_vertex = |a: u32, b: u32, cut: &mut Vec<(u32, u32, f64)>| -> u32 {
        let key = (a.min(b), a.max(b));
        *at.entry(key).or_insert_with(|| {
            let (da, db) = (above(key.0), above(key.1));
            cut.push((key.0, key.1, da / (da - db)));
            (count + cut.len() - 1) as u32
        })
    };
    for t in tris {
        let inside = t.iter().filter(|v| side(**v)).count();
        if inside == 3 || !removable(t) {
            out.push(*t);
            continue;
        }
        if inside == 0 {
            continue;
        }
        let k = (0..3).find(|e| if inside == 1 { side(t[*e]) } else { !side(t[*e]) }).unwrap_or(0);
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let (ab, ac) = (new_vertex(a, b, &mut cut), new_vertex(a, c, &mut cut));
        if inside == 1 {
            out.push([a, ab, ac]);
        } else {
            out.push([ab, b, c]);
            out.push([ab, c, ac]);
        }
    }
    let is_cut = |v: u32| v as usize >= count;
    let loops = boundary_loops(&out);
    let boundary = loops.into_iter().filter(|l| l.iter().filter(|v| is_cut(**v)).count() * 2 > l.len()).max_by_key(|l| l.len()).unwrap_or_default();
    Cut { tris: out, cut, boundary }
}

fn closest_on_triangle(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> [f64; 3] {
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
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    [1.0 - v - w, v, w]
}

fn v3(p: [f32; 3]) -> DVec3 {
    Vec3::from(p).as_dvec3()
}

fn vertex_normals(positions: &[DVec3], tris: &[[u32; 3]]) -> Vec<DVec3> {
    let mut acc = vec![DVec3::ZERO; positions.len()];
    for t in tris {
        let (a, b, c) = (positions[t[0] as usize], positions[t[1] as usize], positions[t[2] as usize]);
        let n = (b - a).cross(c - a);
        for v in t {
            acc[*v as usize] += n;
        }
    }
    acc.into_iter().map(|n| n.normalize_or(DVec3::Y)).collect()
}

/// The root mean square distance of some of a body's vertices from their middle.
fn spread(body: &frg_body::Evaluated, of: &[u32]) -> f64 {
    let points: Vec<DVec3> = of.iter().filter_map(|v| body.positions.get(*v as usize)).map(|p| v3(*p)).collect();
    let n = points.len().max(1) as f64;
    let middle = points.iter().copied().sum::<DVec3>() / n;
    (points.iter().map(|p| p.distance_squared(middle)).sum::<f64>() / n).sqrt()
}

impl GnmHead {
    /// Fits a GNM head with `params` (its identity and the expression it is fitted at; rotations are ignored) onto a
    /// body of `model` with `shape` at its rest pose under `options` (height pin and grounding as the app evaluates).
    /// The head is sized for that body: fit again when the body's height or shape changes, or the identity.
    pub fn fit(model: &BodyModel, shape: &Shape, options: &Options, gnm: &GnmModel, params: &Params, opts: &AttachOptions) -> Result<GnmHead, String> {
        opts.check()?;
        let still = [gnm.joint("neck").ok_or("GNM has no neck joint")?, gnm.joint("head").ok_or("GNM has no head joint")?];
        let rest = model.evaluate(shape, &Pose::default(), options)?;
        let head_joint = *model.role("head").and_then(|r| r.first()).ok_or_else(|| format!("{} has no head joint", model.name))?;
        let body_marks = landmarks(model, &Head::new(model)?)?;
        let skull: Vec<u32> = SKULL.iter().filter_map(|n| body_marks.iter().find(|m| m.name == *n)).map(|m| m.vertex).collect();
        let gp = Params { rotations: Vec::new(), translation: [0.0; 3], ..params.clone() };
        let ge = gnm.evaluate(&gp)?;
        let gnm_marks = gnm.markers()?;
        let plain = gnm.evaluate(&Params { identity: params.identity.clone(), ..Params::default() })?;
        let pairs = |names: &[String], ge: &Evaluated| -> Result<(Vec<DVec3>, Vec<DVec3>), String> {
            let (mut src, mut dst) = (Vec::new(), Vec::new());
            for name in names {
                let (Some(b), Some(g)) = (body_marks.iter().find(|m| &m.name == name), gnm_marks.iter().find(|m| &m.name == name)) else { continue };
                src.push(v3(ge.positions[g.vertex as usize]));
                dst.push(v3(rest.positions[b.vertex as usize]));
            }
            if src.len() < 6 {
                return Err(format!("only {} face markers are shared by {} and GNM", src.len(), model.name));
            }
            Ok((src, dst))
        };
        let (src, dst) = pairs(&opts.markers, &ge)?;
        let (scale, rotation, translation, marker_rms_m) = similarity(&src, &dst, opts.scale);
        let (all_src, all_dst) = pairs(&AttachOptions::default().markers, &plain)?;
        let fitted = similarity(&all_src, &all_dst, None).0;
        if !(fitted * SCALE_RANGE[0]..=fitted * SCALE_RANGE[1]).contains(&scale) {
            return Err(format!("a head scale of {scale:.3} is outside {:.3} to {:.3}, the sizes an adult head has on this body", fitted * SCALE_RANGE[0], fitted * SCALE_RANGE[1]));
        }
        let place = |p: DVec3| rotation * p * scale + translation;
        let (gc, gn) = neck_plane(gnm, &ge.positions)?;
        let origin_g = gc + gn * opts.cut_m;
        let normal = (rotation * gn).normalize();
        let plane_point = place(origin_g);
        let body: Vec<DVec3> = rest.positions.iter().map(|p| v3(*p)).collect();
        let body_tris: Vec<[u32; 3]> = rest.indices.as_chunks::<3>().0.to_vec();
        let above_b = |v: u32| (body[v as usize] - plane_point).dot(normal);
        let near_axis = |p: DVec3| {
            let d = p - plane_point;
            (d - normal * d.dot(normal)).length() < opts.remove_radius_m
        };
        let removable = |t: &[u32; 3]| t.iter().all(|v| near_axis(body[*v as usize]));
        let bc = clip(body.len(), &body_tris, &above_b, &removable, false);
        if bc.boundary.len() < 8 {
            return Err(format!("the cut plane does not cross {}'s neck in one loop", model.name));
        }
        let point_b = |v: u32| -> DVec3 {
            if (v as usize) < body.len() {
                body[v as usize]
            } else {
                let (a, b, t) = bc.cut[v as usize - body.len()];
                body[a as usize].lerp(body[b as usize], t)
            }
        };
        let loop_pts: Vec<DVec3> = bc.boundary.iter().map(|v| point_b(*v)).collect();
        let centre = loop_pts.iter().copied().sum::<DVec3>() / loop_pts.len() as f64;
        let forward = (DVec3::Z - normal * DVec3::Z.dot(normal)).normalize_or(DVec3::X);
        let frame = Frame { origin: centre - normal * (centre - plane_point).dot(normal), normal, e1: forward, e2: normal.cross(forward) };
        let gv: Vec<DVec3> = ge.positions.iter().map(|p| place(v3(*p))).collect();
        let skin_mask = gnm.group_mask(&["skin"])?;
        let all_g = gnm.triangles();
        let above_g = |v: u32| (gv[v as usize] - plane_point).dot(normal) - opts.seam_m;
        let skin_tri = |t: &[u32; 3]| t.iter().all(|v| skin_mask[*v as usize]);
        let gc_cut = clip(gv.len(), &all_g, &above_g, &skin_tri, true);
        if gc_cut.boundary.len() < 8 {
            return Err("the cut plane does not cross GNM's neck in one loop".into());
        }
        let point_g = |v: u32| -> DVec3 {
            if (v as usize) < gv.len() {
                gv[v as usize]
            } else {
                let (a, b, t) = gc_cut.cut[v as usize - gv.len()];
                gv[a as usize].lerp(gv[b as usize], t)
            }
        };
        let neck_b: Vec<[u32; 3]> = body_tris.iter().copied().filter(|t| t.iter().all(|v| near_axis(body[*v as usize]) && above_b(*v).abs() < opts.band_m + 0.03)).collect();
        let bl: Vec<(f64, DVec2)> = body.iter().map(|p| frame.local(*p)).collect();
        let span = opts.seam_m + opts.band_m;
        let body_grid = radii(&bl, &neck_b, span);
        let gl: Vec<(f64, DVec2)> = gv.iter().map(|p| frame.local(*p)).collect();
        let skin_tris: Vec<[u32; 3]> = all_g.iter().copied().filter(|t| skin_tri(t)).collect();
        let gnm_grid = radii(&gl, &skin_tris, span);
        let gnm_count = gv.len() + gc_cut.cut.len();
        let mut warp: Vec<DVec3> = (0..gnm_count as u32).map(point_g).collect();
        let mut weight = vec![1.0f64; gnm_count];
        for (v, w) in warp.iter_mut().enumerate() {
            if !(v >= gv.len() || skin_mask[v]) {
                continue;
            }
            let (h, q) = frame.local(*w);
            if h > span {
                continue;
            }
            let h = h.max(0.0);
            let angle = q.y.atan2(q.x);
            let r = q.length();
            let f = match (lookup(&body_grid, h, angle, span), lookup(&gnm_grid, h, angle, span)) {
                (Some(b), Some(g)) if g > 1e-6 => b / g,
                _ => 1.0,
            };
            let s = smoothstep((h - opts.seam_m) / opts.band_m);
            weight[v] = s;
            let r2 = r * (1.0 + (f - 1.0) * (1.0 - s));
            *w = frame.world(h, DVec2::from_angle(angle) * r2);
        }
        let body_loop2: Vec<DVec2> = bc.boundary.iter().map(|v| frame.local(point_b(*v)).1).collect();
        let body_segments = slice(&bl, &neck_b, opts.seam_m);
        let mut seam_gap: f64 = 0.0;
        for v in &gc_cut.boundary {
            let (_, q) = frame.local(warp[*v as usize]);
            let dir = q.normalize_or(DVec2::X);
            if let Some(r) = ray_hit(&body_segments, dir) {
                seam_gap = seam_gap.max((r - q.length()).abs());
                warp[*v as usize] = frame.world(opts.seam_m, dir * r);
            }
            weight[*v as usize] = 0.0;
        }
        let mut binding = vec![None; gnm_count];
        for (v, w) in warp.iter().enumerate() {
            if weight[v] >= 1.0 {
                continue;
            }
            let mut best: Option<(f64, Binding)> = None;
            for (k, t) in neck_b.iter().enumerate() {
                let (a, b, c) = (body[t[0] as usize], body[t[1] as usize], body[t[2] as usize]);
                if (a - *w).length_squared() > 0.0036 {
                    continue;
                }
                let bary = closest_on_triangle(*w, a, b, c);
                let p = a * bary[0] + b * bary[1] + c * bary[2];
                let d = (p - *w).length_squared();
                if best.is_none_or(|x| d < x.0) {
                    let n = (b - a).cross(c - a).normalize_or(DVec3::Y);
                    best = Some((d, Binding { tri: k as u32, bary, offset: (*w - p).dot(n) }));
                }
            }
            binding[v] = best.map(|b| b.1);
        }
        let delta: Vec<DVec3> = warp.iter().enumerate().map(|(v, w)| *w - point_g(v as u32)).collect();
        let mut kept = vec![false; gnm_count];
        for t in &gc_cut.tris {
            for v in t {
                kept[*v as usize] = true;
            }
        }
        let gnm_kept: Vec<u32> = (0..gnm_count as u32).filter(|v| kept[*v as usize]).collect();
        let comps = gnm.vertex_components();
        let parts: Vec<u8> = (0..gnm_count).map(|v| if v >= gv.len() { PART_SKIN } else { comps[v].map_or(PART_SKIN, |c| 1 + c as u8) }).collect();
        let mut head = GnmHead {
            scale,
            rotation,
            translation,
            plane: (plane_point, normal),
            marker_rms_m,
            seam_gap_m: seam_gap,
            head_range: SCALE_RANGE.map(|s| fitted * s * plain.head_m),
            height_m: f64::from(rest.height_m),
            skull_m: spread(&rest, &skull),
            skull,
            head_joint,
            rest_head: rest.joints[head_joint].as_dmat4(),
            body_tris: bc.tris,
            body_cut: bc.cut,
            gnm_tris: gc_cut.tris,
            gnm_cut: gc_cut.cut,
            gnm_kept,
            warp,
            delta,
            weight,
            binding,
            binding_tris: neck_b,
            strip: Vec::new(),
            body_loop: bc.boundary,
            gnm_loop: gc_cut.boundary,
            parts,
            body_vertices: body.len(),
            still,
        };
        head.strip = head.zip(&frame, &body_loop2);
        Ok(head)
    }

    fn zip(&self, frame: &Frame, body2: &[DVec2]) -> Vec<[u32; 3]> {
        let angle = |q: DVec2| q.y.atan2(q.x).rem_euclid(std::f64::consts::TAU);
        let order = |pts: &[(u32, f64)]| -> Vec<(u32, f64)> {
            let mut v = pts.to_vec();
            let forward = v.windows(2).filter(|w| (w[1].1 - w[0].1).rem_euclid(std::f64::consts::TAU) < std::f64::consts::PI).count() * 2 >= v.len();
            if !forward {
                v.reverse();
            }
            let start = v.iter().enumerate().min_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map_or(0, |x| x.0);
            v.rotate_left(start);
            v
        };
        let base = self.body_vertices as u32 + self.body_cut.len() as u32;
        let b: Vec<(u32, f64)> = order(&self.body_loop.iter().zip(body2).map(|(v, q)| (*v, angle(*q))).collect::<Vec<_>>());
        let g: Vec<(u32, f64)> = order(&self.gnm_loop.iter().map(|v| (base + *v, angle(frame.local(self.warp[*v as usize]).1))).collect::<Vec<_>>());
        let unwrap = |pts: &[(u32, f64)]| -> Vec<f64> {
            let mut out = Vec::with_capacity(pts.len() + 1);
            let mut last = pts[0].1;
            let mut acc = pts[0].1;
            for p in pts {
                let mut d = p.1 - last;
                while d < -std::f64::consts::PI {
                    d += std::f64::consts::TAU;
                }
                while d > std::f64::consts::PI {
                    d -= std::f64::consts::TAU;
                }
                acc += d;
                last = p.1;
                out.push(acc);
            }
            out.push(pts[0].1 + std::f64::consts::TAU);
            out
        };
        let (ab, ag) = (unwrap(&b), unwrap(&g));
        let (nb, ng) = (b.len(), g.len());
        let (mut i, mut j) = (0usize, 0usize);
        let mut out = Vec::with_capacity(nb + ng);
        while i < nb || j < ng {
            let take_b = j >= ng || (i < nb && ab[i + 1] <= ag[j + 1]);
            if take_b {
                out.push([b[i].0, b[(i + 1) % nb].0, g[j % ng].0]);
                i += 1;
            } else {
                out.push([b[i % nb].0, g[(j + 1) % ng].0, g[j % ng].0]);
                j += 1;
            }
        }
        let directed: std::collections::BTreeSet<(u32, u32)> = (0..self.body_loop.len()).map(|k| (self.body_loop[k], self.body_loop[(k + 1) % self.body_loop.len()])).collect();
        let same = out.iter().any(|t| (0..3).any(|e| directed.contains(&(t[e], t[(e + 1) % 3]))));
        if same {
            for t in out.iter_mut() {
                t.swap(1, 2);
            }
        }
        out
    }

    /// The triangles of the joined mesh (body kept and clipped, GNM kept and clipped, the seam strip), compacted.
    fn layout(&self) -> (Vec<u32>, Vec<i64>) {
        let total = self.body_vertices + self.body_cut.len() + self.warp.len();
        let mut used = vec![false; total];
        let base = (self.body_vertices + self.body_cut.len()) as u32;
        for t in self.body_tris.iter().chain(&self.strip) {
            for v in t {
                used[*v as usize] = true;
            }
        }
        for v in &self.gnm_kept {
            used[(base + *v) as usize] = true;
        }
        let mut map = vec![-1i64; total];
        let mut order = Vec::new();
        for (v, u) in used.iter().enumerate() {
            if *u {
                map[v] = order.len() as i64;
                order.push(v as u32);
            }
        }
        (order, map)
    }

    /// Joins a posed body (an evaluation of the same model, shape and height, any pose) and a GNM evaluation of the
    /// fitted identity (any expression and eye rotations; neck and head rotations zero) into one mesh: the head rides
    /// the body's head joint, the band follows the body's skinned neck surface and the seam loops meet exactly. A
    /// sculpted layer comes in through `GnmModel::evaluate_with`; an evaluation changed since is refused. So is a body
    /// of another height or head size than the fitted one's, and a head whose identity or layer makes it larger or
    /// smaller than `SCALE_RANGE` allows: a head too large for its body is a child's proportion.
    pub fn evaluate(&self, body: &frg_body::Evaluated, gnm: &Evaluated) -> Result<Joined, String> {
        if body.positions.len() != self.body_vertices || body.normals.len() != self.body_vertices {
            return Err("the body evaluation is not of the fitted model".into());
        }
        for j in self.still {
            let (Some(m), Some(at)) = (gnm.transforms.get(j), gnm.joints.get(j)) else { return Err("the GNM evaluation is not of the fitted model".into()) };
            if !m.abs_diff_eq(Mat4::from_translation(Vec3::from(*at)), 1e-5) {
                return Err("evaluate GNM with its neck and head rotations and its translation at zero: the body's head joint carries the head".into());
            }
        }
        let follow = body.joints.get(self.head_joint).ok_or("the body evaluation has no head joint")?.as_dmat4() * self.rest_head.inverse();
        let bp: Vec<DVec3> = body.positions.iter().map(|p| v3(*p)).collect();
        let bn: Vec<DVec3> = body.normals.iter().map(|p| v3(*p)).collect();
        let place = |p: DVec3| self.rotation * p * self.scale + self.translation;
        let gv: Vec<DVec3> = gnm.positions.iter().map(|p| v3(*p)).collect();
        if gv.len() + self.gnm_cut.len() != self.warp.len() {
            return Err("the GNM evaluation is not of the fitted model".into());
        }
        gnm.check_seal()?;
        let near = |now: f64, then: f64, share: f64| (now - then).abs() <= then * share;
        if !near(f64::from(body.height_m), self.height_m, BODY_SLACK[0]) || !near(spread(body, &self.skull), self.skull_m, BODY_SLACK[1]) {
            return Err(format!("this head was fitted to a body {:.3} m tall and this one is {:.3} m, or its own head has another size: call GnmHead::fit again for this body", self.height_m, body.height_m));
        }
        let size = gnm.head_m * self.scale;
        if !(self.head_range[0]..=self.head_range[1]).contains(&size) {
            return Err(format!("a head {size:.3} m high is outside {:.3} to {:.3} m, the sizes an adult head has on this body: fit again for another identity, and bring a sculpted layer that resizes the head back", self.head_range[0], self.head_range[1]));
        }
        let gnm_point = |v: usize| -> DVec3 {
            if v < gv.len() {
                gv[v]
            } else {
                let (a, b, t) = self.gnm_cut[v - gv.len()];
                gv[a as usize].lerp(gv[b as usize], t)
            }
        };
        let (order, map) = self.layout();
        let base = self.body_vertices + self.body_cut.len();
        let mut positions = Vec::with_capacity(order.len());
        let mut parts = Vec::with_capacity(order.len());
        let mut sources = Vec::with_capacity(order.len());
        let mut surface_n: Vec<Option<(DVec3, f64)>> = Vec::with_capacity(order.len());
        for v in &order {
            let v = *v as usize;
            if v < self.body_vertices {
                positions.push(bp[v]);
                parts.push(PART_BODY);
                sources.push(Source::Body(v as u32));
                surface_n.push(Some((bn[v], 0.0)));
            } else if v < base {
                let (a, b, t) = self.body_cut[v - self.body_vertices];
                positions.push(bp[a as usize].lerp(bp[b as usize], t));
                parts.push(PART_BODY);
                sources.push(Source::BodyCut(a, b, t as f32));
                surface_n.push(Some((bn[a as usize].lerp(bn[b as usize], t).normalize_or(DVec3::Y), 0.0)));
            } else {
                let g = v - base;
                let now = place(gnm_point(g));
                let rigid = follow.transform_point3(now + self.delta[g]);
                let p = match self.binding[g] {
                    Some(bd) if self.weight[g] < 1.0 => {
                        let t = self.binding_tris[bd.tri as usize];
                        let s = bp[t[0] as usize] * bd.bary[0] + bp[t[1] as usize] * bd.bary[1] + bp[t[2] as usize] * bd.bary[2];
                        let n = (bn[t[0] as usize] * bd.bary[0] + bn[t[1] as usize] * bd.bary[1] + bn[t[2] as usize] * bd.bary[2]).normalize_or(DVec3::Y);
                        surface_n.push(Some((n, self.weight[g])));
                        let surface = s + n * bd.offset;
                        surface.lerp(rigid, self.weight[g])
                    }
                    _ => {
                        surface_n.push(None);
                        rigid
                    }
                };
                positions.push(p);
                parts.push(self.parts[g]);
                sources.push(if g < gv.len() { Source::Gnm(g as u32) } else {
                    let (a, b, t) = self.gnm_cut[g - gv.len()];
                    Source::GnmCut(a, b, t as f32)
                });
            }
        }
        let remap = |t: &[u32; 3], off: usize| -> [u32; 3] { t.map(|v| map[v as usize + off] as u32) };
        let mut tris: Vec<[u32; 3]> = self.body_tris.iter().map(|t| remap(t, 0)).collect();
        tris.extend(self.gnm_tris.iter().map(|t| remap(t, base)));
        tris.extend(self.strip.iter().map(|t| remap(t, 0)));
        let mut normals = vertex_normals(&positions, &tris);
        for (n, s) in normals.iter_mut().zip(&surface_n) {
            if let Some((bound, w)) = s {
                *n = bound.lerp(*n, *w).normalize_or(*bound);
            }
        }
        let seam = self.body_loop.iter().map(|v| map[*v as usize] as u32).chain(self.gnm_loop.iter().map(|v| map[*v as usize + base] as u32)).collect();
        Ok(Joined {
            positions: positions.iter().map(|p| p.as_vec3().to_array()).collect(),
            normals: normals.iter().map(|n| n.as_vec3().to_array()).collect(),
            indices: tris.iter().flatten().copied().collect(),
            parts,
            sources,
            seam,
        })
    }

    /// The head's scale on the body (GNM's own size is 1).
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The cut plane on the rest body: a point and the normal toward the head.
    pub fn plane(&self) -> (DVec3, DVec3) {
        self.plane
    }

    /// How far the placed face markers lie from the body's, root mean square, in metres.
    pub fn marker_rms_m(&self) -> f64 {
        self.marker_rms_m
    }

    /// The largest distance between GNM's cut loop and the body's neck before the loop was laid on it, in metres.
    pub fn seam_gap_m(&self) -> f64 {
        self.seam_gap_m
    }

    /// The transform that places GNM's model space on the rest body (metres).
    pub fn placement(&self) -> Mat4 {
        (DMat4::from_translation(self.translation) * DMat4::from_quat(self.rotation) * DMat4::from_scale(DVec3::splat(self.scale))).as_mat4()
    }
}
