use frg_pose::{Ground, Limb, Limits, Skeleton, Solved};
use glam::{Quat, Vec3};

use crate::clip::{Clip, ClipPose, ClipSkeleton};
use crate::ik::{self, Aim, BodyIk, Effector};
use crate::map::{next_slot, NameMap, SLOTS};

/// Foot contact detection on the source clip. Heights are above each point's own height in the bind and speeds
/// are horizontal, both in source leg lengths (pelvis height above the ankles in the bind).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contacts {
    pub height: f32,
    pub speed: f32,
    pub min_frames: usize,
    pub gap_frames: usize,
    /// Frames over which a plant's hold fades in and out at each end of a contact.
    pub blend_frames: usize,
}

impl Default for Contacts {
    fn default() -> Self {
        Contacts { height: 0.05, speed: 0.4, min_frames: 4, gap_frames: 2, blend_frames: 4 }
    }
}

/// Retargeting settings: contact detection, the full-body IK and the stance pass (either can be turned off), and an
/// optional point the head looks at (in the target's world, metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub contacts: Contacts,
    pub body_ik: Option<BodyIk>,
    pub stance: bool,
    pub look_at: Option<Vec3>,
}

impl Default for Options {
    fn default() -> Self {
        Options { contacts: Contacts::default(), body_ik: Some(BodyIk::default()), stance: true, look_at: None }
    }
}

/// What a retarget measured: the root scale and the two pelvis heights it came from, the source contact spans
/// per foot (left, right; first and last frame), the largest ankle miss after the stance pass, the largest
/// horizontal drift of a planted ankle within one contact, the frames on which the root was lowered so a leg would
/// not stretch, and the slots transferred.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub scale: f32,
    pub source_height: f32,
    pub target_height: f32,
    pub contacts: [Vec<(usize, usize)>; 2],
    pub miss: f32,
    pub drift: f32,
    pub lowered_frames: usize,
    pub slots: Vec<String>,
}

/// A retargeted clip on the target skeleton (bind = the target's rest, scale baked into the translations) and its
/// report.
#[derive(Debug, Clone)]
pub struct Retargeted {
    pub clip: Clip,
    pub report: Report,
}

#[derive(Debug, Clone, Copy)]
enum End {
    Joint(usize),
    Leaf(usize),
}

struct Topo {
    parents: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    /// Each joint's own bone continued, in its own frame (for a leaf with no child).
    leaf: Vec<Vec3>,
}

impl Topo {
    fn new(parents: &[Option<usize>], offset: &[Vec3], rest: &[Quat]) -> Topo {
        let mut children = vec![Vec::new(); parents.len()];
        for (j, p) in parents.iter().enumerate() {
            if let Some(p) = p {
                children[*p].push(j);
            }
        }
        let leaf = (0..parents.len()).map(|j| rest[j].inverse() * offset[j]).collect();
        Topo { parents: parents.to_vec(), children, leaf }
    }

    fn size(&self, j: usize) -> usize {
        let mut n = 0;
        let mut stack = vec![j];
        while let Some(x) = stack.pop() {
            n += 1;
            stack.extend(&self.children[x]);
        }
        n
    }

    fn descends(&self, j: usize, from: usize) -> bool {
        let mut k = Some(j);
        while let Some(x) = k {
            if x == from {
                return true;
            }
            k = self.parents[x];
        }
        false
    }

    fn end_child(&self, j: usize, offsets: &[Vec3]) -> End {
        let kids = &self.children[j];
        if kids.len() == 1 {
            return End::Joint(kids[0]);
        }
        if let Some(c) = kids.iter().copied().filter(|c| self.children[*c].is_empty()).max_by(|a, b| offsets[*a].length().total_cmp(&offsets[*b].length())) {
            return End::Joint(c);
        }
        match kids.iter().copied().max_by_key(|c| self.size(*c)) {
            Some(c) => End::Joint(c),
            None => End::Leaf(j),
        }
    }

    fn end_pos(&self, end: End, p: &[Vec3], r: &[Quat], scale: f32) -> Vec3 {
        match end {
            End::Joint(c) => p[c],
            End::Leaf(j) => p[j] + r[j] * (self.leaf[j] * scale),
        }
    }
}

/// One slot as both skeletons hold it: joints, the end of the last segment, and each segment's middle as a fraction
/// of the chain's length.
struct Pair {
    name: &'static str,
    src: Vec<usize>,
    src_end: End,
    src_mid: Vec<f32>,
    tgt: Vec<usize>,
    tgt_end: End,
    tgt_mid: Vec<f32>,
}

fn resolve(map: &NameMap, slot: &str, names: &[String]) -> Result<Option<Vec<usize>>, String> {
    let Some(joints) = map.get(slot) else { return Ok(None) };
    let mut out = Vec::with_capacity(joints.len());
    for j in joints {
        out.push(names.iter().position(|n| n == j).ok_or_else(|| format!("the {} name map's {slot} names {j}, which the skeleton does not have", map.skeleton))?);
    }
    Ok(Some(out))
}

fn ends(topo: &Topo, map: &NameMap, slot: &str, joints: &[usize], names: &[String], offsets: &[Vec3]) -> End {
    let last = *joints.last().unwrap_or(&0);
    if let Some(next) = next_slot(slot) {
        if let Ok(Some(n)) = resolve(map, next, names) {
            if let Some(first) = n.first().filter(|f| topo.descends(**f, last) && **f != last) {
                return End::Joint(*first);
            }
        }
    }
    topo.end_child(last, offsets)
}

fn mids(joints: &[usize], end: End, topo: &Topo, p: &[Vec3], r: &[Quat], scale: f32) -> Vec<f32> {
    let mut pts: Vec<Vec3> = joints.iter().map(|j| p[*j]).collect();
    pts.push(topo.end_pos(end, p, r, scale));
    let lens: Vec<f32> = pts.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let total: f32 = lens.iter().sum::<f32>().max(1e-9);
    let mut at = 0.0;
    lens.iter()
        .map(|l| {
            let m = (at + l * 0.5) / total;
            at += l;
            m
        })
        .collect()
}

fn segment(joints: &[usize], k: usize, end: End, topo: &Topo, p: &[Vec3], r: &[Quat], scale: f32) -> Vec3 {
    let a = p[joints[k]];
    let b = if k + 1 < joints.len() { p[joints[k + 1]] } else { topo.end_pos(end, p, r, scale) };
    b - a
}

fn bracket(mids: &[f32], m: f32) -> (usize, usize, f32) {
    if mids.len() < 2 || m <= mids[0] {
        return (0, 0, 0.0);
    }
    for i in 0..mids.len() - 1 {
        if m <= mids[i + 1] {
            let s = (m - mids[i]) / (mids[i + 1] - mids[i]).max(1e-9);
            return (i, i + 1, s);
        }
    }
    let l = mids.len() - 1;
    (l, l, 0.0)
}

fn rotate_world(skel: &Skeleton, locals: &mut [Quat], j: usize, d: Quat) {
    let up = skel.parents[j].map_or(Quat::IDENTITY, |p| skel.world_rotations(locals)[p]);
    locals[j] = (up.inverse() * d * up * locals[j]).normalize();
}

fn twist_about(a: Vec3, v_from: Vec3, v_to: Vec3) -> Option<Quat> {
    let a = a.try_normalize()?;
    let p = (v_from - a * a.dot(v_from)).try_normalize()?;
    let q = (v_to - a * a.dot(v_to)).try_normalize()?;
    Some(Quat::from_axis_angle(a, p.cross(q).dot(a).atan2(p.dot(q))))
}

fn first(pairs: &[Pair], slot: &str) -> Option<(usize, usize)> {
    pairs.iter().find(|p| p.name == slot).map(|p| (p.src[0], p.tgt[0]))
}

/// The secondary direction a slot's first joint is turned about its bone to match: the hips' left, the palm's
/// normal, the foot's up toward the knee.
fn secondary(pairs: &[Pair], slot: &str, p: &[Vec3], target: bool, dir: Vec3) -> Option<Vec3> {
    let pick = |s: &str| first(pairs, s).map(|(a, b)| if target { p[b] } else { p[a] });
    match slot {
        "pelvis" => Some(pick("thigh_l")? - pick("thigh_r")?),
        "hand_l" | "hand_r" => {
            let side = &slot[4..];
            let across = pick(&format!("index{side}"))? - pick(&format!("pinky{side}"))?;
            Some(across.cross(dir))
        }
        "foot_l" | "foot_r" => {
            let side = &slot[4..];
            Some(pick(&format!("shin{side}"))? - pick(&format!("foot{side}"))?)
        }
        _ => None,
    }
}

fn cumulative_scale(skel: &Skeleton) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::with_capacity(skel.len());
    for j in 0..skel.len() {
        let up = skel.parents[j].map_or(1.0, |p| out[p]);
        out.push(up * skel.rest[j].s);
    }
    out
}

/// The clip skeleton of a pose skeleton: its names and parents, and its rest as the bind, with the rest scales
/// folded into the translations.
pub fn clip_skeleton(skel: &Skeleton) -> ClipSkeleton {
    let cs = cumulative_scale(skel);
    ClipSkeleton {
        names: skel.names.clone(),
        parents: skel.parents.clone(),
        bind_t: (0..skel.len()).map(|j| skel.rest[j].t * skel.parents[j].map_or(1.0, |p| cs[p])).collect(),
        bind_r: skel.rest_rotations(),
    }
}

/// A sampled pose of a clip made on `skel` (by `retarget` or `idle`) as a frg-pose solve, ready for
/// `frg_pose::evaluate`: the local rotations, and the root's move from its rest translation.
pub fn solved(skel: &Skeleton, pose: &ClipPose) -> Solved {
    let root_joint = skel.roots().first().copied().unwrap_or(0);
    let root = pose.translations.get(root_joint).map_or(Vec3::ZERO, |t| *t - skel.rest[root_joint].t);
    let locals = pose.rotations.clone();
    let world = skel.world(&locals, root);
    Solved { stance_locals: locals.clone(), locals, root, placement: Vec3::ZERO, ground: Ground::Feet, world }
}

fn spans(flags: &[bool], gap: usize, min: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        if !flags[i] {
            i += 1;
            continue;
        }
        let a = i;
        while i < flags.len() && flags[i] {
            i += 1;
        }
        let b = i - 1;
        match out.last_mut() {
            Some(last) if a - last.1 - 1 <= gap => last.1 = b,
            _ => out.push((a, b)),
        }
    }
    out.retain(|(a, b)| b - a + 1 >= min);
    out
}

/// Retargets a clip onto a pose skeleton. Each frame: the clip's local rotations become rotations relative to the
/// clip's own bind (calibration), carried in the world frame onto the target posed in the clip's bind posture,
/// slot by slot through the two name maps, chains of different joint counts matched by cumulative length
/// fraction; the root's travel is scaled by the ratio of the two pelvis heights; then the full-body IK draws the
/// planted ankles to their holds and the stance pass puts them there exactly in the knee plane without stretching.
/// Both heads count as upright in their own binds, looking straight ahead of their eyes (or hips, where no eyes are
/// mapped), and the eyes and jaw as at rest in them, so no joint under a head is taken for its direction. MHR's twist
/// joints follow through frg-pose's limits. The result is a clip on the target skeleton.
pub fn retarget(clip: &Clip, source_map: &NameMap, target: &Skeleton, target_map: &NameMap, options: &Options) -> Result<Retargeted, String> {
    retarget_with(clip, source_map, target, target_map, options, false)
}

/// `retarget` for a held pose or a pose preview: both ankles are planted at the target's rest ankle positions on
/// every frame, whatever the source's feet do (contact detection is not used), and the stance pass keeps the legs
/// from stretching by lowering the body. Needs `options.stance` or `options.body_ik` to act.
pub fn retarget_planted(clip: &Clip, source_map: &NameMap, target: &Skeleton, target_map: &NameMap, options: &Options) -> Result<Retargeted, String> {
    retarget_with(clip, source_map, target, target_map, options, true)
}

fn retarget_with(clip: &Clip, source_map: &NameMap, target: &Skeleton, target_map: &NameMap, options: &Options, planted: bool) -> Result<Retargeted, String> {
    clip.check()?;
    let sk = &clip.skeleton;
    let (bind_r, bind_p) = sk.bind_world();
    let src_topo = Topo::new(&sk.parents, &sk.bind_t, &sk.bind_r);
    let cs = cumulative_scale(target);
    let tgt_offsets: Vec<Vec3> = (0..target.len()).map(|j| target.rest[j].t * target.parents[j].map_or(1.0, |p| cs[p])).collect();
    let tgt_topo = Topo::new(&target.parents, &tgt_offsets, &target.rest_rotations());
    let rest = target.world(&target.rest_rotations(), Vec3::ZERO);
    let (rest_r, rest_p): (Vec<Quat>, Vec<Vec3>) = (rest.iter().map(|f| f.r).collect(), rest.iter().map(|f| f.p).collect());

    let mut pairs: Vec<Pair> = Vec::new();
    for slot in SLOTS {
        let (Some(src), Some(tgt)) = (resolve(source_map, slot, &sk.names)?, resolve(target_map, slot, &target.names)?) else { continue };
        let src_end = ends(&src_topo, source_map, slot, &src, &sk.names, &sk.bind_t);
        let tgt_end = ends(&tgt_topo, target_map, slot, &tgt, &target.names, &tgt_offsets);
        let src_mid = mids(&src, src_end, &src_topo, &bind_p, &bind_r, 1.0);
        let tgt_mid = mids(&tgt, tgt_end, &tgt_topo, &rest_p, &rest_r, 1.0);
        pairs.push(Pair { name: slot, src, src_end, src_mid, tgt, tgt_end, tgt_mid });
    }
    for need in ["pelvis", "thigh_l", "shin_l", "foot_l", "thigh_r", "shin_r", "foot_r"] {
        if !pairs.iter().any(|p| p.name == need) {
            return Err(format!("both name maps need the slot {need}"));
        }
    }

    let mut owner: Vec<Option<(usize, usize)>> = vec![None; target.len()];
    for (s, pair) in pairs.iter().enumerate() {
        for (k, j) in pair.tgt.iter().enumerate() {
            owner[*j] = Some((s, k));
        }
    }
    let src_dir = |pair: &Pair, m: f32, p: &[Vec3], r: &[Quat]| -> Vec3 {
        let (a, b, s) = bracket(&pair.src_mid, m);
        let da = segment(&pair.src, a, pair.src_end, &src_topo, p, r, 1.0).normalize_or_zero();
        let db = segment(&pair.src, b, pair.src_end, &src_topo, p, r, 1.0).normalize_or_zero();
        da.lerp(db, s).normalize_or_zero()
    };

    let left = |map: &NameMap, names: &[String], p: &[Vec3]| {
        let at = |slot: &str| resolve(map, slot, names).ok().flatten().map(|j| p[j[0]]);
        at("eye_l").zip(at("eye_r")).or_else(|| at("thigh_l").zip(at("thigh_r"))).map(|(l, r)| l - r)
    };
    let facing = left(target_map, &target.names, &rest_p).zip(left(source_map, &sk.names, &bind_p)).and_then(|(t, s)| twist_about(Vec3::Y, t, s)).unwrap_or(Quat::IDENTITY);
    let mut cal = target.rest_rotations();
    for (j, own) in owner.iter().enumerate() {
        let Some((s, k)) = *own else { continue };
        let pair = &pairs[s];
        match pair.name {
            "head" => {
                let up = target.parents[j].map_or(Quat::IDENTITY, |p| target.world_rotations(&cal)[p]);
                cal[j] = (up.inverse() * facing * rest_r[j]).normalize();
                continue;
            }
            "jaw" | "eye_l" | "eye_r" => continue,
            _ => {}
        }
        let w = target.world(&cal, Vec3::ZERO);
        let (wp, wr): (Vec<Vec3>, Vec<Quat>) = (w.iter().map(|f| f.p).collect(), w.iter().map(|f| f.r).collect());
        let have = segment(&pair.tgt, k, pair.tgt_end, &tgt_topo, &wp, &wr, 1.0);
        if have.length() < 1e-5 {
            continue;
        }
        let want = src_dir(pair, pair.tgt_mid[k], &bind_p, &bind_r);
        if let (Some(h), Some(wv)) = (have.try_normalize(), want.try_normalize()) {
            rotate_world(target, &mut cal, j, Quat::from_rotation_arc(h, wv));
        }
        if k == 0 {
            let w = target.world(&cal, Vec3::ZERO);
            let (wp, wr): (Vec<Vec3>, Vec<Quat>) = (w.iter().map(|f| f.p).collect(), w.iter().map(|f| f.r).collect());
            let axis = segment(&pair.tgt, 0, pair.tgt_end, &tgt_topo, &wp, &wr, 1.0);
            let sdir = segment(&pair.src, 0, pair.src_end, &src_topo, &bind_p, &bind_r, 1.0);
            if let (Some(vt), Some(vs)) = (secondary(&pairs, pair.name, &wp, true, axis), secondary(&pairs, pair.name, &bind_p, false, sdir)) {
                if let Some(t) = twist_about(axis, vt, vs) {
                    rotate_world(target, &mut cal, j, t);
                }
            }
        }
    }
    let cw = target.world(&cal, Vec3::ZERO);
    let cal_r: Vec<Quat> = cw.iter().map(|f| f.r).collect();

    let pelvis_pair = pairs.iter().find(|p| p.name == "pelvis").ok_or("no pelvis")?;
    let (sp, tp) = (pelvis_pair.src[0], pelvis_pair.tgt[0]);
    let feet: Vec<(usize, usize)> = ["foot_l", "foot_r"].iter().filter_map(|s| first(&pairs, s)).collect();
    let src_ankle = feet.iter().map(|f| bind_p[f.0].y).sum::<f32>() / feet.len() as f32;
    let tgt_ankle = feet.iter().map(|f| cw[f.1].p.y).sum::<f32>() / feet.len() as f32;
    let source_height = bind_p[sp].y - src_ankle;
    let target_height = cw[tp].p.y - tgt_ankle;
    if source_height <= 1e-4 || target_height <= 1e-4 {
        return Err("a pelvis does not stand above its ankles in the bind".into());
    }
    if cw[tp].p.y.is_nan() || cw[tp].p.y <= 1e-4 {
        return Err("the target's pelvis is not above the ground (y = 0) at rest; a frg-pose skeleton stands on the floor".into());
    }
    let scale = target_height / source_height;
    let tgt_clear = (target.clearance[0] + target.clearance[1]) * 0.5;

    let twist_split: Vec<(usize, usize, Vec3)> = ["l", "r"]
        .iter()
        .filter_map(|side| {
            let slot = format!("twist_{side}");
            if source_map.get(&slot).is_some() {
                return None;
            }
            let tw = *resolve(target_map, &slot, &target.names).ok()??.first()?;
            let low = first(&pairs, &format!("lowerarm_{side}"))?.1;
            let hand = first(&pairs, &format!("hand_{side}"))?.1;
            let axis = (cal_r[low].inverse() * (cw[hand].p - cw[low].p)).try_normalize()?;
            Some((low, tw, axis))
        })
        .collect();
    let limits = Limits::builtin(target);

    let n = clip.frames;
    let mut out_locals: Vec<Vec<Quat>> = Vec::with_capacity(n);
    let mut out_root: Vec<Vec3> = Vec::with_capacity(n);
    let mut src_feet: [Vec<(Vec3, Vec3)>; 2] = [Vec::with_capacity(n), Vec::with_capacity(n)];
    let toes: Vec<Option<(usize, End)>> = ["toe_l", "toe_r"].iter().map(|s| pairs.iter().find(|p| p.name == *s).map(|p| (p.src[0], p.src_end))).collect();
    for f in 0..n {
        let pose = clip.frame(f);
        let (wr, wp) = sk.world(&pose.rotations, &pose.translations);
        let delta = |j: usize| (wr[j] * bind_r[j].inverse()).normalize();
        let mut world: Vec<Quat> = Vec::with_capacity(target.len());
        let mut locals = cal.clone();
        for j in 0..target.len() {
            let up = target.parents[j].map(|p| world[p]);
            let w = match owner[j] {
                Some((s, k)) => {
                    let pair = &pairs[s];
                    let (a, b, t) = bracket(&pair.src_mid, pair.tgt_mid[k]);
                    let d = delta(pair.src[a]).slerp(delta(pair.src[b]), t).normalize();
                    (d * cal_r[j]).normalize()
                }
                None => up.map_or(cal[j], |u| (u * cal[j]).normalize()),
            };
            locals[j] = up.map_or(w, |u| (u.inverse() * w).normalize());
            world.push(w);
        }
        for (low, tw, axis) in &twist_split {
            let d = (cal[*low].inverse() * locals[*low]).normalize();
            let v = *axis * axis.dot(Vec3::new(d.x, d.y, d.z));
            let raw = Quat::from_xyzw(v.x, v.y, v.z, d.w);
            if raw.length_squared() < 1e-12 {
                continue;
            }
            let twist = raw.normalize();
            let swing = (d * twist.inverse()).normalize();
            locals[*low] = (cal[*low] * swing).normalize();
            locals[*tw] = (twist * cal[*tw]).normalize();
        }
        let src_pelvis = wp[sp];
        if !(src_pelvis.y - src_ankle).is_finite() || src_pelvis.y - src_ankle <= 0.0 {
            return Err(format!("frame {f}: the source pelvis is not above the ground (its bind ankle height); the clip cannot be placed"));
        }
        let want =Vec3::new(src_pelvis.x * scale, tgt_clear + (src_pelvis.y - src_ankle) * scale, src_pelvis.z * scale);
        let fk = target.world(&locals, Vec3::ZERO);
        out_root.push(want - fk[tp].p);
        out_locals.push(locals);
        for (k, (sfoot, _)) in feet.iter().enumerate() {
            let toe = toes[k].map_or(wp[*sfoot], |(t, _)| wp[t]);
            src_feet[k].push((wp[*sfoot], toe));
        }
    }

    let c = options.contacts;
    let fps = clip.fps;
    let mut contacts: [Vec<(usize, usize)>; 2] = [Vec::new(), Vec::new()];
    for k in 0..feet.len().min(2) {
        let toe_bind = toes[k].map_or(bind_p[feet[k].0].y, |(t, _)| bind_p[t].y);
        let flags: Vec<bool> = (0..n)
            .map(|f| {
                let (a, t) = src_feet[k][f];
                let (ha, ht) = (a.y - bind_p[feet[k].0].y, t.y - toe_bind);
                let low = if ha <= ht { 0 } else { 1 };
                let at = |g: usize| if low == 0 { src_feet[k][g].0 } else { src_feet[k][g].1 };
                let (g0, g1) = (f.saturating_sub(1), (f + 1).min(n - 1));
                let v = if g1 > g0 { (at(g1) - at(g0)) * Vec3::new(1.0, 0.0, 1.0) * (fps / (g1 - g0) as f32) } else { Vec3::ZERO };
                ha.min(ht) < c.height * source_height && v.length() < c.speed * source_height
            })
            .collect();
        contacts[k] = if planted { vec![(0, n - 1)] } else { spans(&flags, c.gap_frames, c.min_frames) };
    }

    let mut report = Report { scale, source_height, target_height, contacts: contacts.clone(), slots: pairs.iter().map(|p| p.name.to_string()).collect(), ..Report::default() };
    let limbs = [Limb::LegLeft, Limb::LegRight];
    let mut goals: Vec<Vec<(Limb, Vec3, f32)>> = vec![Vec::new(); n];
    for k in 0..feet.len().min(2) {
        let ankle = feet[k].1;
        for &(a, b) in &contacts[k] {
            let mut lock = Vec3::ZERO;
            let mut drops = Vec::with_capacity(b - a + 1);
            for (f, locals) in out_locals.iter().enumerate().take(b + 1).skip(a) {
                let w = target.world(locals, out_root[f]);
                lock += w[ankle].p;
                let low = target.sole_low(k, &w).map_or(w[ankle].p.y - target.clearance[k], |p| p.y);
                drops.push((w[ankle].p, w[ankle].p.y - low));
            }
            lock /= (b - a + 1) as f32;
            if planted {
                lock = rest_p[ankle];
            }
            let blend = c.blend_frames.min((b - a) / 2) as f32;
            for (i, (fk, drop)) in drops.into_iter().enumerate() {
                let f = a + i;
                let rise = if a == 0 { 1.0 } else { (i + 1) as f32 / (blend + 1.0) };
                let fall = if b + 1 == n { 1.0 } else { (b - f + 1) as f32 / (blend + 1.0) };
                let wgt = rise.min(fall).min(1.0);
                let hold = Vec3::new(lock.x, drop, lock.z);
                goals[f].push((limbs[k], fk.lerp(hold, wgt), wgt));
            }
        }
    }

    let mut poses: Vec<ClipPose> = Vec::with_capacity(n);
    let head = target.role("head");
    let skel_out = clip_skeleton(target);
    let roots = target.roots();
    for f in 0..n {
        let mut locals = out_locals[f].clone();
        let mut root = out_root[f];
        if let Some(settings) = options.body_ik.as_ref().filter(|_| !goals[f].is_empty()) {
            let eff: Vec<Effector> = goals[f]
                .iter()
                .filter_map(|(limb, g, w)| target.chain(*limb).map(|ch| Effector { joint: ch[2], goal: *g, weight: *w }))
                .collect();
            ik::solve_body(target, &mut locals, &mut root, &eff, settings);
        }
        if options.stance {
            let st: Vec<(Limb, Vec3)> = goals[f].iter().map(|(l, g, _)| (*l, *g)).collect();
            let s = ik::stance(target, &mut locals, &mut root, &st);
            if s.lowered > 1e-5 {
                report.lowered_frames += 1;
            }
            report.miss = report.miss.max(s.miss);
            let w = target.world(&locals, root);
            let mut lift: Vec<(Limb, Vec3)> = Vec::new();
            for (k, limb) in limbs.iter().enumerate() {
                if goals[f].iter().any(|(l, _, wgt)| l == limb && *wgt >= 0.999) {
                    continue;
                }
                if let (Some(low), Some(ch)) = (target.sole_low(k, &w), target.chain(*limb)) {
                    if low.y < 0.0 {
                        lift.push((*limb, w[ch[2]].p - Vec3::new(0.0, low.y, 0.0)));
                    }
                }
            }
            if !lift.is_empty() {
                let s = ik::stance(target, &mut locals, &mut root, &lift);
                if s.lowered > 1e-5 {
                    report.lowered_frames += 1;
                }
            }
        }
        if let (Some(look), Some(h)) = (options.look_at, head) {
            let facing = (target.world_rotations(&locals)[tp] * cal_r[tp].inverse()) * Vec3::Z;
            let goal = Aim { joint: h, forward: cal_r[h].inverse() * Vec3::Z, up: cal_r[h].inverse() * Vec3::Y, target: look, snap_degrees: 3.0 };
            ik::aim(target, &mut locals, root, &goal, facing);
        }
        limits.follow(target, &mut locals);
        let mut translations = skel_out.bind_t.clone();
        for r in &roots {
            translations[*r] += root;
        }
        poses.push(ClipPose { rotations: locals, translations });
    }
    for k in 0..feet.len().min(2) {
        let ankle = feet[k].1;
        for &(a, b) in &contacts[k] {
            let inner = c.blend_frames.min((b - a) / 2);
            let (lo, hi) = (a + inner, b.saturating_sub(inner));
            if hi <= lo {
                continue;
            }
            let pts: Vec<Vec3> = (lo..=hi)
                .map(|f| {
                    let s = solved(target, &poses[f]);
                    s.world[ankle].p
                })
                .collect();
            let first = pts[0];
            let d = pts.iter().map(|p| Vec3::new(p.x - first.x, 0.0, p.z - first.z).length()).fold(0.0f32, f32::max);
            report.drift = report.drift.max(d);
        }
    }
    let out = Clip::from_poses(&clip.name, clip.fps, clip.root_motion, clip.looping, skel_out, &poses, 2e-5)?;
    Ok(Retargeted { clip: out, report })
}
