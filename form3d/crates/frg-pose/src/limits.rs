use std::collections::BTreeMap;

use glam::{EulerRot, Quat, Vec3};
use serde::Deserialize;

use crate::skeleton::Skeleton;

const MHR: &str = include_str!("../data/mhr.json");
const MPFB: &str = include_str!("../data/mpfb.json");
const BASE_MESH: &str = include_str!("../data/basemesh.json");

/// The base names of the form3d-basemeshes bodies that can be posed, as `frg_basemesh::Rigged::skeleton` carries
/// them: frg-rig's humanoid joint names, each body with its own rest pose.
pub const BASE_MESHES: [&str; 4] = ["body-female-realistic", "body-male-realistic", "body-female-stylized", "body-male-stylized"];

/// A local rotation from Euler degrees: x applied first, then y, then z (MHR's parameter order).
pub fn from_degrees(e: [f32; 3]) -> Quat {
    Quat::from_euler(EulerRot::ZYX, e[2].to_radians(), e[1].to_radians(), e[0].to_radians())
}

/// Euler degrees (x, y, z) of a local rotation, the inverse of `from_degrees`.
pub fn to_degrees(q: Quat) -> [f32; 3] {
    let (z, y, x) = q.normalize().to_euler(EulerRot::ZYX);
    [x.to_degrees(), y.to_degrees(), z.to_degrees()]
}

/// `to_degrees` on the Euler branch nearest `near`: of the two (x, y, z) solutions, (x, y, z) and
/// (x + 180, 180 - y, z + 180), each angle moved by whole turns toward `near`, the one closest to `near`.
pub fn to_degrees_near(q: Quat, near: [f32; 3]) -> [f32; 3] {
    let p = to_degrees(q);
    let unwrap = |a: f32, n: f32| a + ((n - a) / 360.0).round() * 360.0;
    let fit = |e: [f32; 3]| -> ([f32; 3], f32) {
        let u = [unwrap(e[0], near[0]), unwrap(e[1], near[1]), unwrap(e[2], near[2])];
        (u, (0..3).map(|k| (u[k] - near[k]).powi(2)).sum())
    };
    let a = fit(p);
    let b = fit([p[0] + 180.0, 180.0 - p[1], p[2] + 180.0]);
    if b.1 < a.1 - 1e-6 {
        b.0
    } else {
        a.0
    }
}

/// How a joint's range is read: as MHR's Euler channels in the joint's own frame, or as a twist about the bone
/// and two swings (exponential map) in an anatomical frame, which stays regular through large swings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Euler,
    Swing,
}

/// One joint's range in degrees per axis, in `frame` (a rotation in the joint's rest local frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub kind: Kind,
    pub frame: Quat,
    pub axes: [Option<[f32; 2]>; 3],
}

/// A joint whose twist follows another joint's, as MHR's procedural twist joints do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Follower {
    pub joint: usize,
    pub from: usize,
    pub axis: usize,
    pub share: f32,
}

/// The joint ranges and twist followers of a skeleton.
#[derive(Debug, Clone, Default)]
pub struct Limits {
    pub ranges: Vec<Option<Range>>,
    pub followers: Vec<Follower>,
}

#[derive(Deserialize)]
struct Table {
    limits: BTreeMap<String, BTreeMap<String, [f32; 2]>>,
    /// Rows one skeleton has instead, by its base name.
    #[serde(default)]
    only: BTreeMap<String, BTreeMap<String, BTreeMap<String, [f32; 2]>>>,
    #[serde(default)]
    twist: Vec<TwistRow>,
}

#[derive(Deserialize)]
struct TwistRow {
    joint: String,
    from: String,
    axis: String,
    share: f32,
}

fn axis_index(a: &str) -> Option<usize> {
    match a {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}

fn axes_of(row: &BTreeMap<String, [f32; 2]>) -> [Option<[f32; 2]>; 3] {
    let mut out = [None; 3];
    for (k, v) in row {
        if let Some(i) = axis_index(k) {
            out[i] = Some([v[0].min(v[1]), v[0].max(v[1])]);
        }
    }
    out
}

/// The anatomical frame of a joint in its rest local frame: x along the bone; for an elbow or knee y along the
/// hinge (so flexion is a positive y swing), otherwise z toward the body's front (or up for a bone that points
/// mostly forward); the third axis completes a right-handed frame. The head's bone carries on the neck's, whatever
/// eyes or jaw hang from it, and a centre joint's lies in the body's mid-plane, so its range is the same to both sides.
fn anatomical(skel: &Skeleton, j: usize) -> Quat {
    let w = skel.world(&skel.rest_rotations(), Vec3::ZERO);
    let mut bone = match skel.next(j).filter(|_| skel.role("head") != Some(j)) {
        Some(c) => w[c].p - w[j].p,
        None => skel.parents[j].map_or(Vec3::Y, |p| w[j].p - w[p].p),
    };
    if skel.mirror[j] == j && skel.mirror.iter().enumerate().any(|(k, m)| k != *m) {
        bone.x = 0.0;
    }
    let x = bone.try_normalize().unwrap_or(Vec3::Y);
    let hinge = crate::skeleton::Limb::ALL.into_iter().find(|l| skel.chain(*l).is_some_and(|c| c[1] == j)).and_then(|l| skel.hinge(l, &w)).and_then(|h| (h - x * x.dot(h)).try_normalize());
    let (y, z) = match hinge {
        Some(y) => (y, x.cross(y)),
        None => {
            let hint = if x.dot(Vec3::Z).abs() > 0.8 { Vec3::Y } else { Vec3::Z };
            let z = (hint - x * x.dot(hint)).normalize();
            (z.cross(x), z)
        }
    };
    let world = Quat::from_mat3(&glam::Mat3::from_cols(x, y, z)).normalize();
    (w[j].r.inverse() * world).normalize()
}

impl Limits {
    /// The built-in limits for a skeleton: MHR's own per-parameter ranges and twist shares on an `mhr` skeleton,
    /// form3d's own ranges on an `mpfb` one or a base mesh's (the right side mirrored from the left), none otherwise.
    pub fn builtin(skel: &Skeleton) -> Limits {
        match skel.base.as_str() {
            "mhr" => Limits::from_table(skel, MHR, Kind::Euler).unwrap_or_default(),
            "mpfb" => Limits::from_table(skel, MPFB, Kind::Swing).unwrap_or_default(),
            base if BASE_MESHES.contains(&base) => Limits::from_table(skel, BASE_MESH, Kind::Swing).unwrap_or_default(),
            _ => Limits { ranges: vec![None; skel.len()], followers: Vec::new() },
        }
    }

    /// Limits from a JSON table (`limits`: joint name to axis ranges in degrees; `only`: rows one base has instead, by
    /// base name; `twist`: followers). Euler tables
    /// are read in each joint's own frame; swing tables in its anatomical frame, and a joint with no row takes its
    /// mirror pair's row reflected.
    pub fn from_table(skel: &Skeleton, json: &str, kind: Kind) -> Result<Limits, String> {
        let mut table: Table = serde_json::from_str(json).map_err(|e| format!("limit table: {e}"))?;
        table.limits.extend(table.only.remove(&skel.base).unwrap_or_default());
        let mut ranges = vec![None; skel.len()];
        for (j, slot) in ranges.iter_mut().enumerate() {
            let frame = if kind == Kind::Swing { anatomical(skel, j) } else { Quat::IDENTITY };
            if let Some(row) = table.limits.get(&skel.names[j]) {
                *slot = Some(Range { kind, frame, axes: axes_of(row) });
            } else if kind == Kind::Swing {
                let m = skel.mirror[j];
                if let Some(row) = table.limits.get(&skel.names[m]).filter(|_| m != j) {
                    let a = axes_of(row);
                    let flip = |r: Option<[f32; 2]>| r.map(|r| [-r[1], -r[0]]);
                    *slot = Some(Range { kind, frame, axes: [flip(a[0]), a[1], flip(a[2])] });
                }
            }
        }
        let mut followers = Vec::new();
        for t in &table.twist {
            let (Some(joint), Some(from), Some(axis)) = (skel.joint(&t.joint), skel.joint(&t.from), axis_index(&t.axis)) else { continue };
            followers.push(Follower { joint, from, axis, share: t.share });
        }
        Ok(Limits { ranges, followers })
    }

    /// The coordinates of a rotation relative to rest (in the joint's rest local frame) under a range's reading.
    pub fn coordinates(range: &Range, delta: Quat) -> [f32; 3] {
        let q = (range.frame.inverse() * delta * range.frame).normalize();
        match range.kind {
            Kind::Euler => to_degrees(q),
            Kind::Swing => {
                let q = if q.w < 0.0 { -q } else { q };
                let raw = Quat::from_xyzw(q.x, 0.0, 0.0, q.w);
                let twist = if raw.length_squared() > 1e-12 { raw.normalize() } else { Quat::IDENTITY };
                let swing = (q * twist.inverse()).normalize();
                let t: f32 = 2.0 * twist.x.atan2(twist.w);
                let s = swing.to_scaled_axis();
                [t.to_degrees(), s.y.to_degrees(), s.z.to_degrees()]
            }
        }
    }

    /// The rotation relative to rest with the given coordinates, the inverse of `coordinates`.
    pub fn rotation(range: &Range, c: [f32; 3]) -> Quat {
        let q = match range.kind {
            Kind::Euler => from_degrees(c),
            Kind::Swing => {
                let swing = Quat::from_scaled_axis(Vec3::new(0.0, c[1].to_radians(), c[2].to_radians()));
                (swing * Quat::from_rotation_x(c[0].to_radians())).normalize()
            }
        };
        (range.frame * q * range.frame.inverse()).normalize()
    }

    /// Clamps a rotation relative to rest into a joint's range, each axis widened to include `keep` (the same
    /// joint's rotation before the user's edits), so a stance that goes past a limit is not snapped back.
    pub fn clamp(&self, j: usize, delta: Quat, keep: Quat) -> Quat {
        let Some(range) = self.ranges.get(j).copied().flatten() else { return delta };
        let c = Limits::coordinates(&range, delta);
        let k = Limits::coordinates(&range, keep);
        let mut out = c;
        let mut changed = false;
        for a in 0..3 {
            if let Some([lo, hi]) = range.axes[a] {
                let (lo, hi) = (lo.min(k[a]), hi.max(k[a]));
                let v = c[a].clamp(lo, hi);
                if v != c[a] {
                    changed = true;
                }
                out[a] = v;
            }
        }
        if changed {
            Limits::rotation(&range, out)
        } else {
            delta
        }
    }

    /// Sets each follower's local rotation to its rest rotation turned about its axis by its share of the driving
    /// joint's Euler angle on that axis.
    pub fn follow(&self, skel: &Skeleton, locals: &mut [Quat]) {
        for f in &self.followers {
            let delta = (skel.rest[f.from].r.inverse() * locals[f.from]).normalize();
            let angle = to_degrees(delta)[f.axis] * f.share;
            let mut e = [0.0; 3];
            e[f.axis] = angle;
            locals[f.joint] = (skel.rest[f.joint].r * from_degrees(e)).normalize();
        }
    }
}
