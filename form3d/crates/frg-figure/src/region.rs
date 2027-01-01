use glam::Vec3;

use crate::{FigMesh, Figure, JointMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Region {
    Head,
    Neck,
    Torso,
    Arm,
    Hand,
    Leg,
    Foot,
}

pub(crate) const REGIONS: [Region; 7] = [Region::Head, Region::Neck, Region::Torso, Region::Arm, Region::Hand, Region::Leg, Region::Foot];

impl Region {
    pub fn word(self) -> &'static str {
        match self {
            Region::Head => "head",
            Region::Neck => "neck",
            Region::Torso => "chest and hips",
            Region::Arm => "arms",
            Region::Hand => "hands",
            Region::Leg => "legs",
            Region::Foot => "feet",
        }
    }

    fn of(name: &str) -> Region {
        match name {
            "head" | "jaw" | "leftEye" | "rightEye" => Region::Head,
            "neck" => Region::Neck,
            n if n.contains("Arm") => Region::Arm,
            n if n.contains("Hand") || ["Thumb", "Index", "Middle", "Ring", "Little"].iter().any(|f| n.contains(f)) => Region::Hand,
            n if n.contains("Leg") => Region::Leg,
            n if n.contains("Foot") || n.contains("Toes") => Region::Foot,
            _ => Region::Torso,
        }
    }
}

pub(crate) struct Frame {
    pub tall: f32,
    pub floor: f32,
    pub region: Vec<Region>,
    pub place: Vec<Vec3>,
    pub eyes: Option<[Vec3; 2]>,
    pub eye_joints: [Option<usize>; 2],
    pub mouth: Option<Vec3>,
    pub head: Vec3,
    pub names: Vec<(Vec3, &'static str)>,
}

fn spoken(name: &str) -> Option<&'static str> {
    Some(match name {
        "hips" => "hips",
        "spine" | "chest" => "waist",
        "upperChest" => "chest",
        "neck" => "neck",
        "head" => "head",
        "leftShoulder" => "left shoulder",
        "rightShoulder" => "right shoulder",
        "leftUpperArm" => "left upper arm",
        "rightUpperArm" => "right upper arm",
        "leftLowerArm" => "left elbow",
        "rightLowerArm" => "right elbow",
        "leftHand" => "left hand",
        "rightHand" => "right hand",
        "leftUpperLeg" => "left thigh",
        "rightUpperLeg" => "right thigh",
        "leftLowerLeg" => "left knee",
        "rightLowerLeg" => "right knee",
        "leftFoot" => "left foot",
        "rightFoot" => "right foot",
        "leftToes" => "left toes",
        "rightToes" => "right toes",
        "leftEye" => "left eye",
        "rightEye" => "right eye",
        _ => return None,
    })
}

impl Frame {
    pub fn of(figure: &Figure, joints: &JointMap) -> Frame {
        let world = figure.rest_world();
        let place: Vec<Vec3> = world.iter().map(|m| m.w_axis.truncate()).collect();
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in figure.meshes.iter().flat_map(|m| &m.positions) {
            lo = lo.min(p[1]);
            hi = hi.max(p[1]);
        }
        let at = |n: &str| joints.get(n).and_then(|j| place.get(j)).copied();
        if let (Some(f), Some(h)) = (at("leftFoot").or(at("rightFoot")), at("head")) {
            let guess = (h.y - f.y) / 0.83;
            if hi - lo < 0.8 * guess {
                lo = f.y - 0.05 * guess;
                hi = lo + guess;
            }
        }
        let tall = (hi - lo).max(1e-6);
        let mut region = vec![Region::Torso; figure.joints.len()];
        for (i, j) in figure.joints.iter().enumerate() {
            region[i] = match joints.name_of(i) {
                Some(n) => Region::of(n),
                None => j.parent.filter(|p| *p < i).map_or(Region::Torso, |p| region[p]),
            };
        }
        let head = at("head").unwrap_or(Vec3::new(0.0, lo + 0.86 * tall, 0.0));
        let eyes = at("leftEye").zip(at("rightEye")).map(|(a, b)| [a, b]);
        let mouth = at("jaw").zip(eyes).map(|(j, e)| {
            let drop = e[0].y - j.y;
            let y = if drop > 0.045 * tall { j.y + 0.01 * tall } else { j.y - 0.8 * drop };
            Vec3::new((e[0].x + e[1].x) * 0.5, y, e[0].z)
        });
        let names = joints.found.iter().filter_map(|m| Some((*place.get(m.joint)?, spoken(&m.name)?))).collect();
        Frame { tall, floor: lo, region, place, eyes, eye_joints: [joints.get("leftEye"), joints.get("rightEye")], mouth, head, names }
    }

    pub fn mouth_from(&mut self, figure: &Figure, teeth: impl Iterator<Item = usize>) {
        let boxes: Vec<([f32; 3], [f32; 3])> = teeth.filter_map(|i| figure.meshes[i].centre_and_size()).filter(|b| b.1[0] < 0.08 * self.tall).collect();
        if !boxes.is_empty() {
            let n = boxes.len() as f32;
            self.mouth = Some(boxes.iter().map(|(c, s)| Vec3::new(c[0], c[1], c[2] + s[2] * 0.5)).sum::<Vec3>() / n);
        }
    }

    pub fn high(&self, y: f32) -> f32 {
        (y - self.floor) / self.tall
    }

    pub fn shares(&self, m: &FigMesh) -> [f32; 7] {
        let mut out = [0.0f32; 7];
        let step = (m.positions.len() / 20_000).max(1);
        if m.skinned() {
            for v in (0..m.positions.len()).step_by(step) {
                for (j, w) in m.influences(v) {
                    if let Some(r) = self.region.get(j) {
                        out[*r as usize] += w;
                    }
                }
            }
        } else {
            for p in m.positions.iter().step_by(step) {
                let (h, x) = (self.high(p[1]), p[0].abs() / self.tall);
                let r = if h > 0.865 {
                    Region::Head
                } else if h > 0.83 && x < 0.06 {
                    Region::Neck
                } else if x > 0.36 || (x > 0.2 && h < 0.52) {
                    Region::Hand
                } else if x > 0.125 {
                    Region::Arm
                } else if h < 0.055 {
                    Region::Foot
                } else if h < 0.48 {
                    Region::Leg
                } else {
                    Region::Torso
                };
                out[r as usize] += 1.0;
            }
        }
        let sum: f32 = out.iter().sum();
        if sum > 0.0 {
            out.iter_mut().for_each(|v| *v /= sum);
        }
        out
    }

    pub fn near(&self, p: Vec3) -> String {
        let mut face: Vec<(f32, &str)> = Vec::new();
        if let Some(m) = self.mouth {
            face.push(((p - m).length(), "the mouth"));
        }
        if let Some(e) = self.eyes {
            face.push(((p - e[0]).length(), "the left eye"));
            face.push(((p - e[1]).length(), "the right eye"));
        }
        if let Some((_, name)) = face.iter().filter(|f| f.0 < 0.03 * self.tall).min_by(|a, b| a.0.total_cmp(&b.0)) {
            return name.to_string();
        }
        if p.y > self.head.y && self.place.is_empty() {
            return "the head".into();
        }
        if p.y > self.head.y + 0.02 * self.tall && (p.x - self.head.x).abs() > 0.04 * self.tall && (p.y - self.head.y) < 0.09 * self.tall {
            return format!("the {} ear", if p.x > self.head.x { "left" } else { "right" });
        }
        match self.names.iter().min_by(|a, b| (a.0 - p).length_squared().total_cmp(&(b.0 - p).length_squared())) {
            Some((_, n)) => format!("the {n}"),
            None => match self.high(p.y) {
                h if h > 0.87 => "the head".into(),
                h if h > 0.5 => "the upper body".into(),
                h if h > 0.06 => "the legs".into(),
                _ => "the feet".into(),
            },
        }
    }
}
