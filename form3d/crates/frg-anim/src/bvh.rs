use glam::{Quat, Vec3};

use crate::motion::{Motion, SrcJoint};

#[derive(Clone, Copy, PartialEq)]
enum Channel {
    Pos(usize),
    Rot(usize),
}

struct Block {
    channels: Vec<Channel>,
}

impl Block {
    fn positions(&self) -> impl Iterator<Item = usize> + '_ {
        (0..3).filter(|a| self.channels.contains(&Channel::Pos(*a)))
    }
}

fn axis_quat(axis: usize, degrees: f32) -> Quat {
    let a = degrees.to_radians();
    match axis {
        0 => Quat::from_rotation_x(a),
        1 => Quat::from_rotation_y(a),
        _ => Quat::from_rotation_z(a),
    }
}

fn axis_of(name: &str) -> Option<Channel> {
    let lower = name.to_ascii_lowercase();
    let axis = match lower.chars().next()? {
        'x' => 0,
        'y' => 1,
        'z' => 2,
        _ => return None,
    };
    match &lower[1..] {
        "position" => Some(Channel::Pos(axis)),
        "rotation" => Some(Channel::Rot(axis)),
        _ => None,
    }
}

pub fn parse(text: &str, name: &str, source: &str) -> Result<Motion, String> {
    let mut tokens = text.split_whitespace().peekable();
    if tokens.next().map(str::to_ascii_uppercase).as_deref() != Some("HIERARCHY") {
        return Err("not a BVH file (no HIERARCHY)".into());
    }
    let mut joints: Vec<SrcJoint> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut stack: Vec<Option<usize>> = Vec::new();
    let mut pending: Option<usize> = None;
    loop {
        let Some(tok) = tokens.next() else { return Err("the BVH hierarchy ends too early".into()) };
        match tok.to_ascii_uppercase().as_str() {
            "ROOT" | "JOINT" => {
                let joint_name = tokens.next().ok_or("a BVH joint has no name")?.to_string();
                let parent = stack.last().copied().flatten();
                joints.push(SrcJoint { name: joint_name, parent, rest_t: [0.0; 3], rest_q: [0.0, 0.0, 0.0, 1.0], rest_s: [1.0; 3] });
                blocks.push(Block { channels: Vec::new() });
                pending = Some(joints.len() - 1);
            }
            "END" => {
                tokens.next();
                pending = None;
            }
            "{" => stack.push(pending.take()),
            "}" => {
                stack.pop();
                if stack.is_empty() {
                    if tokens.peek().is_some_and(|t| t.eq_ignore_ascii_case("MOTION")) {
                        break;
                    }
                    if tokens.peek().is_none() {
                        return Err("the BVH file has no MOTION section".into());
                    }
                }
            }
            "OFFSET" => {
                let mut v = [0.0f32; 3];
                for slot in &mut v {
                    *slot = tokens.next().and_then(|t| t.parse().ok()).ok_or("bad BVH OFFSET")?;
                }
                if let Some(Some(j)) = stack.last() {
                    joints[*j].rest_t = v;
                }
            }
            "CHANNELS" => {
                let count: usize = tokens.next().and_then(|t| t.parse().ok()).ok_or("bad BVH CHANNELS")?;
                let owner = stack.last().copied().flatten().ok_or("BVH CHANNELS outside a joint")?;
                for _ in 0..count {
                    let c = tokens.next().ok_or("bad BVH CHANNELS")?;
                    blocks[owner].channels.push(axis_of(c).ok_or_else(|| format!("unknown BVH channel {c}"))?);
                }
            }
            other => return Err(format!("unexpected BVH token {other}")),
        }
    }
    if joints.is_empty() {
        return Err("the BVH file has no joints".into());
    }
    tokens.next();
    let mut frames = 0usize;
    let mut frame_time = 0.0f32;
    for _ in 0..2 {
        let key = tokens.next().ok_or("the BVH MOTION header is incomplete")?.to_ascii_lowercase();
        if key == "frames:" {
            frames = tokens.next().and_then(|t| t.parse().ok()).ok_or("bad BVH frame count")?;
        } else if key == "frame" {
            tokens.next();
            frame_time = tokens.next().and_then(|t| t.parse().ok()).ok_or("bad BVH frame time")?;
        } else {
            return Err("the BVH MOTION header is incomplete".into());
        }
    }
    if frames == 0 || frame_time <= 0.0 {
        return Err("the BVH file has no frames".into());
    }
    let total: usize = blocks.iter().map(|b| b.channels.len()).sum();
    let mut motion = Motion::new(name, source, 1.0 / frame_time, joints, frames);
    for (j, b) in blocks.iter().enumerate() {
        if b.channels.iter().any(|c| matches!(c, Channel::Rot(_))) {
            motion.rotations[j] = Vec::with_capacity(frames);
        }
        if b.channels.iter().any(|c| matches!(c, Channel::Pos(_))) {
            motion.translations[j] = Vec::with_capacity(frames);
        }
    }
    let mut row = vec![0.0f32; total];
    for f in 0..frames {
        for slot in &mut row {
            *slot = tokens.next().and_then(|t| t.parse().ok()).ok_or_else(|| format!("the BVH data ends inside frame {f}"))?;
        }
        let mut at = 0;
        for (j, b) in blocks.iter().enumerate() {
            let mut q = Quat::IDENTITY;
            let mut t = motion.joints[j].rest_t;
            for c in &b.channels {
                let v = row[at];
                at += 1;
                match c {
                    Channel::Pos(a) => t[*a] += v,
                    Channel::Rot(a) => q *= axis_quat(*a, v),
                }
            }
            if b.channels.iter().any(|c| matches!(c, Channel::Rot(_))) {
                motion.rotations[j].push(q.normalize().to_array());
            }
            if b.channels.iter().any(|c| matches!(c, Channel::Pos(_))) {
                motion.translations[j].push(t);
            }
        }
    }
    if repeats_offsets(&motion, &blocks) {
        for (j, b) in blocks.iter().enumerate() {
            let rest = motion.joints[j].rest_t;
            for a in b.positions() {
                motion.translations[j].iter_mut().for_each(|t| t[a] -= rest[a]);
            }
        }
    }
    Ok(motion)
}

fn repeats_offsets(motion: &Motion, blocks: &[Block]) -> bool {
    let mut lean = 0.0f32;
    for (j, b) in blocks.iter().enumerate().filter(|(j, _)| !motion.translations[*j].is_empty()) {
        let rest = motion.joints[j].rest_t;
        let mut offset = Vec3::ZERO;
        b.positions().for_each(|a| offset[a] = rest[a]);
        let nearest = |to: Vec3| motion.translations[j].iter().map(|t| (Vec3::from(*t) - Vec3::from(rest)).distance(to)).fold(f32::INFINITY, f32::min);
        lean += nearest(Vec3::ZERO) - nearest(offset);
    }
    lean > 0.0
}
