use std::collections::BTreeMap;

use frg_pose::{Category, Frame, Limb, Limits, PoseSource, PoseTarget, Skeleton, SourcePose};
use glam::{Mat3, Quat, Vec3};

use crate::clip::{Clip, ClipPose, ClipSkeleton, RootMotion};
use crate::map::NameMap;
use crate::retarget::{retarget, Options};

/// A bend below the first angle takes its plane from the limb's own roll, above the second from the bend itself.
const BEND_DEGREES: [f32; 2] = [6.0, 18.0];
/// How far a foot may turn out against its knee before the hip takes the rest.
const SHIN_TURN_DEGREES: f32 = 18.0;
/// The share of a wrist's roll a forearm without twist joints of its own takes.
const FOREARM_SHARE: f32 = 0.5;
const SHARE_PASSES: usize = 6;
const STILL: f32 = 1e-5;

/// What retargeting one pose onto a skeleton gave: how far the joint limits turned each joint from the transferred
/// world rotation, the largest first (degrees, joint name), only those above one degree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BakedPose {
    pub id: String,
    pub limited: Vec<(f32, String)>,
}

fn side_slot(slot: &str, side: &str) -> String {
    format!("{slot}_{side}")
}

fn slot_joints(map: &NameMap, skel: &Skeleton, slot: &str) -> Vec<usize> {
    map.get(slot).unwrap_or(&[]).iter().filter_map(|n| skel.joint(n)).collect()
}

/// Where a chain's last bone ends: its end site where it has one, as `retarget` finds it.
fn tip(skel: &Skeleton, w: &[Frame], j: usize) -> Vec3 {
    let sites = skel.children[j].iter().copied().filter(|c| skel.children[*c].is_empty());
    match sites.max_by(|a, b| skel.rest[*a].t.length().total_cmp(&skel.rest[*b].t.length())).or_else(|| skel.next(j)) {
        Some(c) => w[c].p,
        None => w[j].p + skel.parents[j].map_or(Vec3::Y * 0.05, |p| w[j].p - w[p].p),
    }
}

fn along(points: &[Vec3], t: f32) -> Vec3 {
    let lens: Vec<f32> = points.windows(2).map(|p| p[0].distance(p[1])).collect();
    let mut left = t.clamp(0.0, 1.0) * lens.iter().sum::<f32>();
    for (k, l) in lens.iter().enumerate() {
        if left <= *l || k + 1 == lens.len() {
            return points[k].lerp(points[k + 1], if *l > 0.0 { (left / l).min(1.0) } else { 0.0 });
        }
        left -= l;
    }
    points[0]
}

/// The neutral skeleton at a target's own lengths. The trunk, neck, head, clavicles, hips and feet stand as the
/// target stands at rest (both are upright at rest, so nothing of the target's own posture is turned away); the
/// arms, fingers, thighs and shins point where the library's T-pose points them, since the target may rest in an
/// A-pose.
fn bind(source: &PoseSource, skel: &Skeleton, map: &NameMap) -> Result<ClipSkeleton, String> {
    let w = skel.world(&skel.rest_rotations(), Vec3::ZERO);
    let index = |name: &str| source.skeleton.iter().position(|j| j.name == name);
    let mut at: Vec<Vec3> = Vec::with_capacity(source.skeleton.len());
    for (i, j) in source.skeleton.iter().enumerate() {
        let parent = j.parent.as_deref().and_then(index);
        let from = match parent {
            Some(p) => *at.get(p).ok_or_else(|| format!("{} comes before its parent", j.name))?,
            None => Vec3::ZERO,
        };
        let dir = j.direction.map_or(Vec3::Y, Vec3::from).try_normalize().ok_or_else(|| format!("{} has no direction", j.name))?;
        let slot = j.slot.as_deref().or_else(|| parent.and_then(|p| source.skeleton[p].slot.as_deref())).ok_or_else(|| format!("{} is in no chain", j.name))?;
        let chain = slot_joints(map, skel, slot);
        let Some(&first) = chain.first() else {
            at.push(from + dir * 0.03);
            continue;
        };
        let last = *chain.last().unwrap_or(&first);
        let bare = slot.trim_end_matches("_l").trim_end_matches("_r");
        if j.slot.is_none() {
            let end = tip(skel, &w, last) - w[last].p;
            at.push(from + if matches!(bare, "head" | "toe") { end } else { dir * end.length() });
            continue;
        }
        let order = source.skeleton[..i].iter().filter(|x| x.slot.as_deref() == Some(slot)).count();
        let count = source.skeleton.iter().filter(|x| x.slot.as_deref() == Some(slot)).count();
        let place = |order: usize| {
            let mut points: Vec<Vec3> = chain.iter().map(|c| w[*c].p).collect();
            if chain.len() == count {
                return points[order];
            }
            points.push(tip(skel, &w, last));
            along(&points, order as f32 / count as f32)
        };
        at.push(match bare {
            "pelvis" | "spine" | "neck" | "head" | "clavicle" | "upperarm" | "thigh" => place(order),
            "toe" => {
                let foot = slot_joints(map, skel, &slot.replace("toe", "foot"));
                from + w[first].p - foot.first().map_or(w[first].p, |f| w[*f].p)
            }
            _ if order > 0 => from + dir * place(order).distance(place(order - 1)),
            _ => {
                let up = parent.and_then(|p| source.skeleton[p].slot.as_deref()).map(|s| slot_joints(map, skel, s)).and_then(|c| c.first().copied());
                from + dir * up.map_or(0.05, |u| w[u].p.distance(w[first].p))
            }
        });
    }
    let parents: Vec<Option<usize>> = source.skeleton.iter().map(|j| j.parent.as_deref().and_then(index)).collect();
    Ok(ClipSkeleton {
        names: source.skeleton.iter().map(|j| j.name.clone()).collect(),
        bind_t: parents.iter().enumerate().map(|(j, p)| p.map_or(at[j], |p| at[j] - at[p])).collect(),
        bind_r: vec![Quat::IDENTITY; parents.len()],
        parents,
    })
}

fn source_map(source: &PoseSource) -> NameMap {
    let mut slots: Vec<(String, Vec<String>)> = Vec::new();
    for j in &source.skeleton {
        let Some(slot) = &j.slot else { continue };
        match slots.iter_mut().find(|(s, _)| s == slot) {
            Some((_, names)) => names.push(j.name.clone()),
            None => slots.push((slot.clone(), vec![j.name.clone()])),
        }
    }
    NameMap { skeleton: source.library.clone(), slots }
}

fn clip_of(pose: &SourcePose, skeleton: &ClipSkeleton) -> Result<Clip, String> {
    let mut world: Vec<Quat> = Vec::with_capacity(skeleton.len());
    let mut locals = Vec::with_capacity(skeleton.len());
    for (j, name) in skeleton.names.iter().enumerate() {
        let up = skeleton.parents[j].map_or(Quat::IDENTITY, |p| world[p]);
        let r = pose.joints.get(name).map_or(up, |q| Quat::from_array(*q).normalize());
        locals.push((up.inverse() * r).normalize());
        world.push(r);
    }
    let frame = ClipPose { rotations: locals, translations: skeleton.bind_t.clone() };
    Clip::from_poses(&pose.id, 30.0, RootMotion::InPlace, false, skeleton.clone(), &[frame], 0.0)
}

fn frame_of(x: Vec3, n: Vec3) -> Option<Quat> {
    let x = x.try_normalize()?;
    let n = (n - x * x.dot(n)).try_normalize()?;
    Some(Quat::from_mat3(&Mat3::from_cols(x, n, x.cross(n))).normalize())
}

fn twist(q: Quat, axis: Vec3) -> f32 {
    let q = if q.w < 0.0 { -q } else { q };
    2.0 * axis.dot(Vec3::new(q.x, q.y, q.z)).atan2(q.w)
}

fn locals_of(skel: &Skeleton, world: &[Quat]) -> Vec<Quat> {
    (0..skel.len()).map(|j| skel.parents[j].map_or(world[j], |p| (world[p].inverse() * world[j]).normalize())).collect()
}

/// Turns a limb's two bones about their own lengths so its middle joint bends about its own hinge, keeping both
/// directions and the end joint's world rotation, and returns the roll left between the lower bone and the end.
fn seat_hinge(skel: &Skeleton, world: &mut [Quat], limb: Limb) -> Option<f32> {
    let k = Limb::ALL.iter().position(|l| *l == limb)?;
    let ([a, b, c], hinge) = (skel.chain(limb)?, skel.hinges[k]?);
    let p: Vec<Vec3> = skel.world(&locals_of(skel, world), Vec3::ZERO).iter().map(|f| f.p).collect();
    let (upper, lower) = ((p[b] - p[a]).try_normalize()?, (p[c] - p[b]).try_normalize()?);
    let rest = skel.rest_rotations();
    let own = (world[b] * hinge).normalize();
    let bend = upper.cross(lower);
    let angle = upper.angle_between(lower).to_degrees();
    let s = ((angle - BEND_DEGREES[0]) / (BEND_DEGREES[1] - BEND_DEGREES[0])).clamp(0.0, 1.0);
    let s = s * s * (3.0 - 2.0 * s);
    let normal = own.lerp(bend.normalize_or(own), s).try_normalize()?;
    let (ua, ub) = ((skel.rest[b].t).try_normalize()?, (chain_offset(skel, b, c)?).try_normalize()?);
    let (ha, hb) = (rest[b] * hinge, hinge);
    let fresh_a = frame_of(upper, normal)? * frame_of(ua, ha)?.inverse();
    let fresh_b = frame_of(lower, normal)? * frame_of(ub, hb)?.inverse();
    carry(skel, world, a, fresh_a, &[b, c]);
    carry(skel, world, b, fresh_b, &[c]);
    let rest_w = skel.world_rotations(&rest);
    let straight = world[b] * rest_w[b].inverse() * rest_w[c];
    Some(twist(world[c] * straight.inverse(), lower))
}

/// The offset from joint `b` to its descendant `c` in `b`'s frame at rest.
fn chain_offset(skel: &Skeleton, b: usize, c: usize) -> Option<Vec3> {
    let w = skel.world(&skel.rest_rotations(), Vec3::ZERO);
    Some(w[b].r.inverse() * (w[c].p - w[b].p))
}

/// Sets a joint's world rotation, carrying every joint under it but those under `held` along.
fn carry(skel: &Skeleton, world: &mut [Quat], joint: usize, to: Quat, held: &[usize]) {
    let turn = to * world[joint].inverse();
    for (j, r) in world.iter_mut().enumerate().skip(joint) {
        let mut at = Some(j);
        while let Some(x) = at {
            if held.contains(&x) {
                break;
            }
            if x == joint {
                *r = (turn * *r).normalize();
                break;
            }
            at = skel.parents[x];
        }
    }
}

fn turn_out(skel: &Skeleton, world: &mut [Quat], limb: Limb, roll: f32) -> Option<()> {
    let excess = roll - roll.clamp(-SHIN_TURN_DEGREES.to_radians(), SHIN_TURN_DEGREES.to_radians());
    if excess.abs() < 1e-4 {
        return Some(());
    }
    let [a, b, c] = skel.chain(limb)?;
    let p: Vec<Vec3> = skel.world(&locals_of(skel, world), Vec3::ZERO).iter().map(|f| f.p).collect();
    let turn = Quat::from_axis_angle((p[c] - p[a]).try_normalize()?, excess);
    let (ra, rb) = (turn * world[a], turn * world[b]);
    carry(skel, world, a, ra, &[b, c]);
    carry(skel, world, b, rb, &[c]);
    Some(())
}

/// Each joint `on` lists, parents first, takes the local rotation nearest its wanted world rotation that its limits
/// allow, so a later joint makes up for what an earlier one could not turn; the others keep theirs.
fn limited(skel: &Skeleton, limits: &Limits, world: &[Quat], on: &[usize]) -> (Vec<Quat>, Vec<(f32, String)>) {
    let mut done: Vec<Quat> = Vec::with_capacity(skel.len());
    let mut locals = Vec::with_capacity(skel.len());
    let mut lost = Vec::new();
    for j in 0..skel.len() {
        let up = skel.parents[j].map_or(Quat::IDENTITY, |p| done[p]);
        let want = (up.inverse() * world[j]).normalize();
        let rest = skel.rest[j].r;
        let local = if !on.contains(&j) { want } else { (rest * limits.clamp(j, (rest.inverse() * want).normalize(), Quat::IDENTITY)).normalize() };
        done.push((up * local).normalize());
        locals.push(local);
        let off = done[j].angle_between(world[j]).to_degrees();
        if off > 1.0 {
            lost.push((off, skel.names[j].clone()));
        }
    }
    lost.sort_by(|a, b| b.0.total_cmp(&a.0));
    (locals, lost)
}

/// Retargets every full and hand pose of a neutral library onto a skeleton through its name map, for
/// `PoseLibrary::add_target`. The transfer is `retarget`'s (world-frame turns from a bind made at the skeleton's own
/// lengths, chains matched by length fraction), then the elbows and knees are seated on their own hinges, a foot
/// turned out further than a shin can turn hands the rest to the hip, a forearm without twist joints takes half of
/// the wrist's roll, and each joint is brought within its limits, parents first, the neck turning on for a head and
/// a thumb's base for a thumb their own limits stop short. The limits are `Limits::builtin`'s: MHR, MPFB2 and the
/// base meshes have them, any other skeleton has none and its joints turn as far as the library's do. The poses are
/// rotations only; `PoseLibrary::full` puts the feet on the floor of the body it is applied to.
pub fn bake_poses(source: &PoseSource, skel: &Skeleton, map: &NameMap) -> Result<(PoseTarget, Vec<BakedPose>), String> {
    let skeleton = bind(source, skel, map)?;
    let names = source_map(source);
    let limits = Limits::builtin(skel);
    let options = Options { body_ik: None, stance: false, ..Options::default() };
    let rest = skel.rest_rotations();
    let mut target = PoseTarget::new();
    let mut report = Vec::new();
    let mut fingers: Vec<usize> = ["thumb", "index", "middle", "ring", "pinky"].iter().flat_map(|f| ["l", "r"].map(|s| slot_joints(map, skel, &side_slot(f, s)))).flatten().collect();
    let first = |slot: &str| slot_joints(map, skel, slot).first().copied();
    let mut shared: Vec<(usize, usize)> = first("head").zip(first("neck")).into_iter().collect();
    for s in ["l", "r"] {
        let (Some(thumb), Some(hand)) = (first(&side_slot("thumb", s)), first(&side_slot("hand", s))) else { continue };
        if let Some(base) = skel.parents[thumb].filter(|p| *p != hand) {
            shared.push((thumb, base));
            fingers.push(base);
        }
    }
    for pose in source.poses.iter().filter(|p| matches!(p.category, Category::Full | Category::Hands)) {
        let made = retarget(&clip_of(pose, &skeleton)?, &names, skel, map, &options)?;
        let mut world = skel.world_rotations(&made.clip.frame(0).rotations);
        if pose.category == Category::Full {
            for limb in [Limb::LegLeft, Limb::LegRight] {
                if let Some(roll) = seat_hinge(skel, &mut world, limb) {
                    turn_out(skel, &mut world, limb, roll);
                }
            }
            for limb in [Limb::ArmLeft, Limb::ArmRight] {
                let Some(roll) = seat_hinge(skel, &mut world, limb) else { continue };
                let Some([_, b, c]) = skel.chain(limb) else { continue };
                let p: Vec<Vec3> = skel.world(&locals_of(skel, &world), Vec3::ZERO).iter().map(|f| f.p).collect();
                let Some(axis) = (p[c] - p[b]).try_normalize() else { continue };
                let side = if limb.side() > 0.0 { "l" } else { "r" };
                match slot_joints(map, skel, &side_slot("twist", side)).first().copied().filter(|t| skel.parents[*t] == Some(b)) {
                    Some(t) => {
                        let to = Quat::from_axis_angle(axis, roll) * world[b] * rest[t];
                        carry(skel, &mut world, t, to, &[c]);
                    }
                    None => {
                        let to = Quat::from_axis_angle(axis, roll * FOREARM_SHARE) * world[b];
                        carry(skel, &mut world, b, to, &[c]);
                    }
                }
            }
        }
        let on: Vec<usize> = (0..skel.len()).filter(|j| pose.category == Category::Full || (fingers.contains(j) && (skel.side_of(*j) > 0.0) == (pose.side == "left"))).collect();
        let (mut locals, mut lost) = limited(skel, &limits, &world, &on);
        for _ in 0..SHARE_PASSES {
            let done = skel.world_rotations(&locals);
            for (j, up) in &shared {
                if on.contains(j) {
                    let miss = (world[*j] * done[*j].inverse()).normalize();
                    world[*up] = (miss * world[*up]).normalize();
                }
            }
            (locals, lost) = limited(skel, &limits, &world, &on);
        }
        lost.retain(|(_, n)| !shared.iter().any(|(_, up)| skel.names[*up] == *n));
        limits.follow(skel, &mut locals);
        let mut rows = BTreeMap::new();
        for j in on.into_iter().filter(|j| !limits.followers.iter().any(|f| f.joint == *j)) {
            let q = (rest[j].inverse() * locals[j]).normalize();
            let q = if q.w < 0.0 { -q } else { q };
            if q.angle_between(Quat::IDENTITY) > STILL {
                rows.insert(skel.names[j].clone(), q.to_array());
            }
        }
        target.insert(pose.id.clone(), rows);
        report.push(BakedPose { id: pose.id.clone(), limited: lost });
    }
    Ok((target, report))
}
