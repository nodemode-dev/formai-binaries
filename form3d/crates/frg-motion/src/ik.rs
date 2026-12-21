use frg_pose::{Frame, Limb, Skeleton};
use glam::{Mat3, Quat, Vec3};

const CM: f32 = 100.0;
const SETTLED: f32 = 1e-4;
const BEND_HINGE: [f32; 2] = [3.0, 15.0];

/// A position goal for a joint, in the pose's own world (before any placement), with a weight from 0 (free) to
/// 1 (held).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effector {
    pub joint: usize,
    pub goal: Vec3,
    pub weight: f32,
}

/// Settings of the position-based full-body solve. Lengths are worked in centimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyIk {
    pub iterations: usize,
    /// How strongly each free joint is drawn back toward its pose each iteration (0 to 1).
    pub pull: f32,
    /// Share of a length correction a trunk joint (root, pelvis, spine) takes against 1 for a limb joint: lower
    /// keeps the trunk still.
    pub trunk: f32,
    /// Stop when no joint moved more than this many centimetres in an iteration.
    pub tolerance_cm: f32,
}

impl Default for BodyIk {
    fn default() -> Self {
        BodyIk { iterations: 32, pull: 0.04, trunk: 0.35, tolerance_cm: 0.005 }
    }
}

fn is_trunk(skel: &Skeleton, j: usize) -> bool {
    skel.parents[j].is_none() || skel.role("pelvis") == Some(j) || skel.role_all("spine").contains(&j)
}

/// The joints the full-body solve moves: the trunk, neck, head, clavicles and the four limbs, with every ancestor.
fn structure(skel: &Skeleton) -> Vec<bool> {
    let mut on = vec![false; skel.len()];
    let roles = ["pelvis", "spine", "neck", "head", "clavicle_l", "clavicle_r", "upperarm_l", "upperarm_r", "lowerarm_l", "lowerarm_r", "hand_l", "hand_r", "thigh_l", "thigh_r", "shin_l", "shin_r", "foot_l", "foot_r"];
    for r in roles {
        for &j in skel.role_all(r) {
            let mut k = Some(j);
            while let Some(x) = k {
                on[x] = true;
                k = skel.parents[x];
            }
        }
    }
    on
}

/// Best-fit rotation taking the `from` offsets to the `to` offsets: the first pair exactly in direction, the
/// second fixing the turn about it.
fn fit(from: &[Vec3], to: &[Vec3]) -> Quat {
    let (Some(a0), Some(b0)) = (from.first().and_then(|v| v.try_normalize()), to.first().and_then(|v| v.try_normalize())) else { return Quat::IDENTITY };
    let swing = Quat::from_rotation_arc(a0, b0);
    if from.len() < 2 || to.len() < 2 {
        return swing;
    }
    let a1 = swing * from[1];
    let p = (a1 - b0 * b0.dot(a1)).try_normalize();
    let q = (to[1] - b0 * b0.dot(to[1])).try_normalize();
    match (p, q) {
        (Some(p), Some(q)) => {
            let angle = p.cross(q).dot(b0).atan2(p.dot(q));
            (Quat::from_axis_angle(b0, angle) * swing).normalize()
        }
        _ => swing,
    }
}

fn subtree(skel: &Skeleton, j: usize) -> usize {
    let mut n = 0;
    let mut stack = vec![j];
    while let Some(x) = stack.pop() {
        n += 1;
        stack.extend(&skel.children[x]);
    }
    n
}

/// Position-based full-body IK: the structural joints become points in centimetres held at their bone lengths
/// (and each branching block, the hips and the chest, at its shape) by plain iterative projection, while
/// effectors draw their joints to goals and every free joint is drawn back toward its pose; then each joint turns
/// so its children point where the points went, the root moves with its point, and effector joints keep their
/// world rotation. Returns the largest distance in metres left between a held effector and its goal.
pub fn solve_body(skel: &Skeleton, locals: &mut [Quat], root: &mut Vec3, effectors: &[Effector], settings: &BodyIk) -> f32 {
    let on = structure(skel);
    let fk = skel.world(locals, *root);
    let n = skel.len();
    let mut p: Vec<Vec3> = fk.iter().map(|f| f.p * CM).collect();
    let home = p.clone();
    let mut share: Vec<f32> = (0..n).map(|j| if is_trunk(skel, j) { settings.trunk } else { 1.0 }).collect();
    let mut pinned = vec![false; n];
    for e in effectors {
        if e.weight >= 0.999 && e.joint < n {
            share[e.joint] = 0.0;
            pinned[e.joint] = true;
        }
    }
    let mut links: Vec<(usize, usize, f32)> = Vec::new();
    for j in 0..n {
        if !on[j] {
            continue;
        }
        if let Some(q) = skel.parents[j].filter(|q| on[*q]) {
            links.push((q, j, (p[j] - p[q]).length()));
        }
        let kids: Vec<usize> = skel.children[j].iter().copied().filter(|c| on[*c]).collect();
        if kids.len() >= 2 {
            let mut group = kids.clone();
            group.push(j);
            if let Some(q) = skel.parents[j].filter(|q| on[*q]) {
                group.push(q);
            }
            for a in 0..group.len() {
                for b in a + 1..group.len() {
                    let (x, y) = (group[a], group[b]);
                    if skel.parents[y] != Some(x) && skel.parents[x] != Some(y) {
                        links.push((x, y, (p[y] - p[x]).length()));
                    }
                }
            }
        }
    }
    for _ in 0..settings.iterations {
        let before = p.clone();
        for e in effectors {
            if e.joint < n {
                let g = e.goal * CM;
                let d = (g - p[e.joint]) * e.weight.clamp(0.0, 1.0);
                p[e.joint] += d;
            }
        }
        for &(a, b, len) in &links {
            let w = share[a] + share[b];
            if w <= 0.0 {
                continue;
            }
            let d = p[b] - p[a];
            let l = d.length();
            if l < 1e-6 {
                continue;
            }
            let c = d * ((l - len) / (l * w));
            p[a] += c * share[a];
            p[b] -= c * share[b];
        }
        for j in 0..n {
            if on[j] && !pinned[j] {
                let d = (home[j] - p[j]) * settings.pull;
                p[j] += d;
            }
        }
        let moved = p.iter().zip(&before).map(|(a, b)| (*a - *b).length()).fold(0.0f32, f32::max);
        if moved < settings.tolerance_cm {
            break;
        }
    }
    let mut world: Vec<Quat> = fk.iter().map(|f| f.r).collect();
    for j in 0..n {
        let parent_turn = skel.parents[j].map_or(Quat::IDENTITY, |q| (world[q] * fk[q].r.inverse()).normalize());
        if !on[j] {
            world[j] = (parent_turn * fk[j].r).normalize();
            continue;
        }
        let held = effectors.iter().any(|e| e.joint == j && e.weight > 0.0);
        let mut kids: Vec<usize> = skel.children[j].iter().copied().filter(|c| on[*c]).collect();
        world[j] = if held {
            fk[j].r
        } else if kids.is_empty() {
            (parent_turn * fk[j].r).normalize()
        } else {
            kids.sort_by_key(|c| std::cmp::Reverse(subtree(skel, *c)));
            let from: Vec<Vec3> = kids.iter().take(2).map(|c| home[*c] - home[j]).collect();
            let to: Vec<Vec3> = kids.iter().take(2).map(|c| p[*c] - p[j]).collect();
            (fit(&from, &to) * fk[j].r).normalize()
        };
    }
    for j in 0..n {
        if on[j] {
            let up = skel.parents[j].map_or(Quat::IDENTITY, |q| world[q]);
            locals[j] = (up.inverse() * world[j]).normalize();
        }
    }
    if let Some(r) = skel.roots().into_iter().find(|r| on[*r]) {
        *root += (p[r] - home[r]) / CM;
    }
    let after = skel.world(locals, *root);
    effectors.iter().filter(|e| e.weight >= 0.999 && e.joint < n).map(|e| (after[e.joint].p - e.goal).length()).fold(0.0, f32::max)
}

/// What the stance pass did on one frame: how far the root was lowered so no leg had to stretch, and the largest
/// ankle miss left.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stance {
    pub lowered: f32,
    pub miss: f32,
}

/// The stance pass: each planted ankle is solved to its goal by two-link IK that carries the knee's bend plane, with
/// the foot's world angle held, so the ankle stays in the knee plane. A goal beyond a leg's reach is never met by
/// stretching: the root is lowered first until every planted leg reaches (at 0.999 of its length).
pub fn stance(skel: &Skeleton, locals: &mut [Quat], root: &mut Vec3, goals: &[(Limb, Vec3)]) -> Stance {
    if goals.is_empty() {
        return Stance::default();
    }
    let w = skel.world(locals, *root);
    let mut lower = 0.0f32;
    for (limb, g) in goals {
        let Some([a, b, c]) = skel.chain(*limb) else { continue };
        let reach = ((w[b].p - w[a].p).length() + (w[c].p - w[b].p).length()) * 0.999;
        let hip = w[a].p;
        let flat = Vec3::new(g.x - hip.x, 0.0, g.z - hip.z).length();
        let need = if flat < reach { hip.y - g.y - (reach * reach - flat * flat).sqrt() } else { hip.y - g.y };
        lower = lower.max(need);
    }
    root.y -= lower;
    let mut miss = 0.0f32;
    for (limb, g) in goals {
        let Some([_, _, c]) = skel.chain(*limb) else { continue };
        let at = skel.world(locals, *root)[c].p;
        if (at - *g).length() <= SETTLED {
            miss = miss.max((at - *g).length());
            continue;
        }
        if let Some(m) = leg(skel, locals, *root, *limb, *g) {
            miss = miss.max(m);
        }
    }
    Stance { lowered: lower, miss }
}

fn set_world(skel: &Skeleton, locals: &mut [Quat], j: usize, target: Quat) {
    let up = skel.parents[j].map_or(Quat::IDENTITY, |p| skel.world_rotations(locals)[p]);
    locals[j] = (up.inverse() * target).normalize();
}

/// Two-link IK for a planted leg by the law of cosines. The bend plane's normal is the leg's own bend where the knee
/// is bent more than 15 degrees, the knee hinge where it is bent less than 3, and a smoothstep blend between, so a
/// bent knee keeps its plane and a nearly straight one, whose own plane is noise, bends about its hinge with no
/// switch. The thigh turns by the rotation that carries (thigh, plane normal) onto the new pair, the shin by the
/// shortest arc, and the foot keeps its world rotation. Returns the miss.
fn leg(skel: &Skeleton, locals: &mut [Quat], root: Vec3, limb: Limb, goal: Vec3) -> Option<f32> {
    let [a, b, c] = skel.chain(limb)?;
    let w = skel.world(locals, root);
    let (pa, pb, pc) = (w[a].p, w[b].p, w[c].p);
    let (l1, l2) = ((pb - pa).length(), (pc - pb).length());
    if l1 <= 1e-6 || l2 <= 1e-6 {
        return None;
    }
    let hinge = skel.hinge(limb, &w).unwrap_or_else(|| (pc - pa).cross(limb.pole()).normalize_or_zero());
    let bend = (pb - pa).cross(pc - pb) / (l1 * l2);
    let (lo, hi) = (BEND_HINGE[0].to_radians().sin(), BEND_HINGE[1].to_radians().sin());
    let t = ((bend.length() - lo) / (hi - lo)).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let n = bend.normalize_or_zero() * t + hinge * (1.0 - t);
    let d = (goal - pa).length().clamp((l1 - l2).abs() + 1e-6, (l1 + l2) * 0.9999);
    let u2 = (goal - pa).try_normalize()?;
    let k2 = (u2.cross(n) - u2 * u2.dot(u2.cross(n))).try_normalize()?;
    let cos = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let nb = pa + (u2 * cos + k2 * sin) * l1;
    let foot = w[c].r;
    let frame = |x: Vec3, y: Vec3| -> Option<Mat3> {
        let x = x.try_normalize()?;
        let y = (y - x * x.dot(y)).try_normalize()?;
        Some(Mat3::from_cols(x, y, x.cross(y)))
    };
    let (Some(f0), Some(f1)) = (frame(pb - pa, n), frame(nb - pa, n - u2 * u2.dot(n))) else { return None };
    let turn = Quat::from_mat3(&(f1 * f0.transpose())).normalize();
    set_world(skel, locals, a, (turn * w[a].r).normalize());
    let w = skel.world(locals, root);
    if let (Some(from), Some(to)) = ((w[c].p - w[b].p).try_normalize(), (pa + u2 * d - w[b].p).try_normalize()) {
        set_world(skel, locals, b, (Quat::from_rotation_arc(from, to) * w[b].r).normalize());
    }
    set_world(skel, locals, c, foot);
    Some((skel.world(locals, root)[c].p - goal).length())
}

/// An aim goal: turn a joint so its `forward` axis (in the joint's own frame, with `up` its own up) points at
/// `target`, yaw and pitch taken in the body's facing frame (the facing direction made horizontal, and world up).
/// A goal within `snap_degrees` of straight up or down is taken as exactly plus or minus 90 degrees of pitch with
/// no yaw and no roll, so the joint never flips as the goal passes overhead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    pub joint: usize,
    pub forward: Vec3,
    pub up: Vec3,
    pub target: Vec3,
    pub snap_degrees: f32,
}

/// The yaw and pitch in radians of a direction in a facing frame, with the near-vertical snap: (yaw, pitch, snapped).
pub fn yaw_pitch(dir: Vec3, facing: Vec3, snap_degrees: f32) -> (f32, f32, bool) {
    let f = Vec3::new(facing.x, 0.0, facing.z).try_normalize().unwrap_or(Vec3::Z);
    let left = Vec3::Y.cross(f);
    let d = dir.try_normalize().unwrap_or(f);
    if d.y.abs() >= snap_degrees.to_radians().cos() {
        return (0.0, std::f32::consts::FRAC_PI_2.copysign(d.y), true);
    }
    (d.dot(left).atan2(d.dot(f)), d.y.clamp(-1.0, 1.0).asin(), false)
}

/// Turns the aim joint to its goal. Its world rotation is built from yaw and pitch on the facing frame and the
/// joint's own forward and up axes, never read back as Euler angles. Returns whether the snap applied.
pub fn aim(skel: &Skeleton, locals: &mut [Quat], root: Vec3, goal: &Aim, facing: Vec3) -> bool {
    let w: Vec<Frame> = skel.world(locals, root);
    let j = goal.joint;
    if j >= w.len() {
        return false;
    }
    let (yaw, pitch, snapped) = yaw_pitch(goal.target - w[j].p, facing, goal.snap_degrees);
    let f = Vec3::new(facing.x, 0.0, facing.z).try_normalize().unwrap_or(Vec3::Z);
    let left = Vec3::Y.cross(f);
    let turn = Quat::from_axis_angle(Vec3::Y, yaw) * Quat::from_axis_angle(left, -pitch);
    let (fw, uw) = (turn * f, turn * Vec3::Y);
    let (Some(fl), Some(ul)) = (goal.forward.try_normalize(), goal.up.try_normalize()) else { return false };
    let Some(ul) = (ul - fl * fl.dot(ul)).try_normalize() else { return false };
    let local = Mat3::from_cols(fl, ul, fl.cross(ul));
    let world = Mat3::from_cols(fw, uw, fw.cross(uw));
    let r = Quat::from_mat3(&(world * local.transpose())).normalize();
    let up = skel.parents[j].map_or(Quat::IDENTITY, |q| w[q].r);
    locals[j] = (up.inverse() * r).normalize();
    snapped
}
