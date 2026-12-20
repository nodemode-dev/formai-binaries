use std::collections::HashMap;

use frg_core::{Clip, Document, Track};
use glam::{Quat, Vec3};

use crate::names::{canonical, detect};
use crate::target::Target;

pub const NAME: &str = "Range of motion";
const MOVE_SECONDS: f32 = 1.5;

type Item = (usize, Quat);

struct Rom<'a> {
    target: &'a Target,
    at: HashMap<String, usize>,
    hips_x: f32,
}

impl Rom<'_> {
    fn joint(&self, name: &str) -> Option<usize> {
        self.at.get(name).copied()
    }

    fn dir(&self, from: usize, to: &[&str]) -> Option<Vec3> {
        let child = to.iter().find_map(|n| self.joint(n))?;
        let d = self.target.joint_pos(child) - self.target.joint_pos(from);
        (d.length() > 1e-6).then(|| d.normalize())
    }

    fn side(&self, joint: usize, left: bool) -> f32 {
        let dx = self.target.joint_pos(joint).x - self.hips_x;
        if dx.abs() > 1e-4 {
            dx.signum()
        } else if left {
            1.0
        } else {
            -1.0
        }
    }
}

fn swing(d: Vec3, toward: Vec3, fallback: Vec3, degrees: f32) -> Quat {
    let mut axis = d.cross(toward);
    if axis.length() < 0.2 {
        axis = d.cross(fallback);
    }
    Quat::from_axis_angle(axis.normalize_or(Vec3::X), degrees.to_radians())
}

pub fn range_of_motion(doc: &Document) -> Result<Clip, String> {
    let target = Target::new(doc)?;
    let conv = detect(&target.names);
    let mut at = HashMap::new();
    for (j, name) in target.names.iter().enumerate() {
        if let Some(c) = canonical(name, conv) {
            at.entry(c).or_insert(j);
        }
    }
    let hips_x = at.get("hips").map_or(0.0, |j| target.joint_pos(*j).x);
    let rom = Rom { target: &target, at, hips_x };
    let mut moves: Vec<Vec<(usize, Quat)>> = Vec::new();

    let mut both = |f: &dyn Fn(&str, bool) -> Option<Item>| {
        let items: Vec<(usize, Quat)> = [("left", true), ("right", false)].iter().filter_map(|(side, left)| f(side, *left)).collect();
        if !items.is_empty() {
            moves.push(items);
        }
    };
    let up = Vec3::Y;
    let fwd = Vec3::Z;
    both(&|s, l| {
        let j = rom.joint(&format!("{s}UpperArm"))?;
        let d = rom.dir(j, &[&format!("{s}LowerArm"), &format!("{s}Hand")])?;
        let elevation = d.y.clamp(-1.0, 1.0).asin().to_degrees();
        let axis = fwd * rom.side(j, l);
        Some((j, Quat::from_axis_angle(axis, (60.0 - elevation).to_radians())))
    });
    both(&|s, _| {
        let j = rom.joint(&format!("{s}UpperArm"))?;
        let d = rom.dir(j, &[&format!("{s}LowerArm"), &format!("{s}Hand")])?;
        Some((j, swing(d, fwd, up, 100.0)))
    });
    both(&|s, _| {
        let j = rom.joint(&format!("{s}LowerArm"))?;
        let d = rom.dir(j, &[&format!("{s}Hand")])?;
        Some((j, swing(d, fwd, up, 140.0)))
    });
    both(&|s, _| {
        let j = rom.joint(&format!("{s}Hand"))?;
        let parent_dir = rom.dir(rom.joint(&format!("{s}LowerArm"))?, &[&format!("{s}Hand")])?;
        Some((j, swing(parent_dir, -up, fwd, 70.0)))
    });
    both(&|s, _| {
        let j = rom.joint(&format!("{s}UpperLeg"))?;
        let d = rom.dir(j, &[&format!("{s}LowerLeg")])?;
        Some((j, swing(d, fwd, up, 100.0)))
    });
    both(&|s, l| {
        let j = rom.joint(&format!("{s}UpperLeg"))?;
        let d = rom.dir(j, &[&format!("{s}LowerLeg")])?;
        let out = Vec3::X * rom.side(j, l);
        Some((j, swing(d, out, fwd, 45.0)))
    });
    both(&|s, _| {
        let j = rom.joint(&format!("{s}LowerLeg"))?;
        let d = rom.dir(j, &[&format!("{s}Foot")])?;
        Some((j, swing(d, -fwd, up, 130.0)))
    });
    if let Some(j) = rom.joint("spine") {
        if let Some(d) = rom.dir(j, &["chest", "upperChest", "neck"]) {
            moves.push(vec![(j, swing(d, fwd, Vec3::X, 30.0))]);
        }
    }
    if let Some(j) = rom.joint("neck").or_else(|| rom.joint("head")) {
        moves.push(vec![(j, Quat::from_axis_angle(up, 60f32.to_radians()))]);
        moves.push(vec![(j, Quat::from_axis_angle(up, (-60f32).to_radians()))]);
    }
    if moves.is_empty() {
        return Err("the skeleton has no recognisable humanoid joints for a range of motion clip".into());
    }

    let mut involved: Vec<usize> = moves.iter().flatten().map(|(j, _)| *j).collect();
    involved.sort_unstable();
    involved.dedup();
    let mut tracks: Vec<Track> = involved.iter().map(|j| Track { joint: target.names[*j].clone(), ..Track::default() }).collect();
    let keys = moves.len() * 2 + 1;
    for key in 0..keys {
        let mut desired: Vec<Option<Quat>> = vec![None; target.names.len()];
        if key % 2 == 1 {
            for (j, delta) in &moves[key / 2] {
                desired[*j] = Some(*delta * target.joint_world_q(*j));
            }
        }
        let solved = target.solve(&desired, None);
        let time = key as f32 * MOVE_SECONDS * 0.5;
        for (track, j) in tracks.iter_mut().zip(&involved) {
            let mut q = solved.rot[*j];
            if let Some(prev) = track.rotations.last() {
                if Quat::from_array(*prev).dot(q) < 0.0 {
                    q = -q;
                }
            }
            track.times.push(time);
            track.rotations.push(q.to_array());
        }
    }
    Ok(Clip { name: NAME.to_string(), source: "generated".to_string(), fps: 30.0, duration: (keys - 1) as f32 * MOVE_SECONDS * 0.5, tracks, ..Clip::default() })
}
