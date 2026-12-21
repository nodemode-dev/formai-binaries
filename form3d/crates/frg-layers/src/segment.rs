use frg_body::BodyModel;
use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const SEGMENTS: usize = 19;

/// A body segment: the skin a group of joints carries, with an axis from its proximal joint to its distal end.
/// Left is the body's left (+X).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Segment {
    #[default]
    Pelvis,
    Abdomen,
    Chest,
    Neck,
    Head,
    ClavicleL,
    ClavicleR,
    UpperArmL,
    UpperArmR,
    ForearmL,
    ForearmR,
    HandL,
    HandR,
    ThighL,
    ThighR,
    ShinL,
    ShinR,
    FootL,
    FootR,
}

impl Segment {
    pub const ALL: [Segment; SEGMENTS] = [
        Segment::Pelvis,
        Segment::Abdomen,
        Segment::Chest,
        Segment::Neck,
        Segment::Head,
        Segment::ClavicleL,
        Segment::ClavicleR,
        Segment::UpperArmL,
        Segment::UpperArmR,
        Segment::ForearmL,
        Segment::ForearmR,
        Segment::HandL,
        Segment::HandR,
        Segment::ThighL,
        Segment::ThighR,
        Segment::ShinL,
        Segment::ShinR,
        Segment::FootL,
        Segment::FootR,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Segment::Pelvis => "pelvis",
            Segment::Abdomen => "abdomen",
            Segment::Chest => "chest",
            Segment::Neck => "neck",
            Segment::Head => "head",
            Segment::ClavicleL => "clavicle_l",
            Segment::ClavicleR => "clavicle_r",
            Segment::UpperArmL => "upper_arm_l",
            Segment::UpperArmR => "upper_arm_r",
            Segment::ForearmL => "forearm_l",
            Segment::ForearmR => "forearm_r",
            Segment::HandL => "hand_l",
            Segment::HandR => "hand_r",
            Segment::ThighL => "thigh_l",
            Segment::ThighR => "thigh_r",
            Segment::ShinL => "shin_l",
            Segment::ShinR => "shin_r",
            Segment::FootL => "foot_l",
            Segment::FootR => "foot_r",
        }
    }

    pub fn parse(text: &str) -> Option<Segment> {
        Segment::ALL.into_iter().find(|s| s.name().eq_ignore_ascii_case(text))
    }

    /// The segment this one hangs from.
    pub fn parent(self) -> Option<Segment> {
        use Segment::*;
        match self {
            Pelvis => None,
            Abdomen | ThighL | ThighR => Some(Pelvis),
            Chest => Some(Abdomen),
            Neck | ClavicleL | ClavicleR => Some(Chest),
            Head => Some(Neck),
            UpperArmL => Some(ClavicleL),
            UpperArmR => Some(ClavicleR),
            ForearmL => Some(UpperArmL),
            ForearmR => Some(UpperArmR),
            HandL => Some(ForearmL),
            HandR => Some(ForearmR),
            ShinL => Some(ThighL),
            ShinR => Some(ThighR),
            FootL => Some(ShinL),
            FootR => Some(ShinR),
        }
    }

    /// The segment that starts where this one ends, if any.
    pub fn next(self) -> Option<Segment> {
        use Segment::*;
        match self {
            Pelvis => Some(Abdomen),
            Abdomen => Some(Chest),
            Chest => Some(Neck),
            Neck => Some(Head),
            ClavicleL => Some(UpperArmL),
            ClavicleR => Some(UpperArmR),
            UpperArmL => Some(ForearmL),
            UpperArmR => Some(ForearmR),
            ForearmL => Some(HandL),
            ForearmR => Some(HandR),
            ThighL => Some(ShinL),
            ThighR => Some(ShinR),
            ShinL => Some(FootL),
            ShinR => Some(FootR),
            Head | HandL | HandR | FootL | FootR => None,
        }
    }

    /// +1 on the body's left, -1 on its right, 0 on the midline.
    pub fn side(self) -> f32 {
        let n = self.name();
        if n.ends_with("_l") {
            1.0
        } else if n.ends_with("_r") {
            -1.0
        } else {
            0.0
        }
    }

    pub fn mirror(self) -> Segment {
        let n = self.name();
        let other = if let Some(stem) = n.strip_suffix("_l") {
            format!("{stem}_r")
        } else if let Some(stem) = n.strip_suffix("_r") {
            format!("{stem}_l")
        } else {
            return self;
        };
        Segment::parse(&other).unwrap_or(self)
    }

    fn root(self, model: &BodyModel) -> Option<usize> {
        let one = |role: &str| model.role(role).and_then(|r| r.first().copied());
        match self {
            Segment::Pelvis => one("pelvis"),
            Segment::Abdomen => one("spine"),
            Segment::Chest => model.role("spine").filter(|s| s.len() >= 2).map(|s| s[s.len() / 2]),
            Segment::Neck => one("neck"),
            Segment::Head => one("head"),
            Segment::ClavicleL => one("clavicle_l"),
            Segment::ClavicleR => one("clavicle_r"),
            Segment::UpperArmL => one("upperarm_l"),
            Segment::UpperArmR => one("upperarm_r"),
            Segment::ForearmL => one("lowerarm_l"),
            Segment::ForearmR => one("lowerarm_r"),
            Segment::HandL => one("hand_l"),
            Segment::HandR => one("hand_r"),
            Segment::ThighL => one("thigh_l"),
            Segment::ThighR => one("thigh_r"),
            Segment::ShinL => one("shin_l"),
            Segment::ShinR => one("shin_r"),
            Segment::FootL => one("foot_l"),
            Segment::FootR => one("foot_r"),
        }
    }
}

/// Which skin belongs to which segment, read from a body model's joint roles and skin weights. It depends on the
/// model only, not on the shape or the pose.
#[derive(Debug, Clone)]
pub struct Segments {
    roots: [Option<usize>; SEGMENTS],
    joint_segment: Vec<Option<Segment>>,
    member: Vec<[f32; SEGMENTS]>,
    toes: [Option<usize>; 2],
    crown: Vec<u32>,
}

/// A segment's axis in one configuration: proximal point, distal point, unit direction and length, and a frame
/// across it (`front` toward the body's front, `width` across, `outer` away from the midline on a sided segment).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub start: Vec3,
    pub end: Vec3,
    pub dir: Vec3,
    pub length: f32,
    pub front: Vec3,
    pub width: Vec3,
    pub outer: Vec3,
}

impl Axis {
    pub fn new(start: Vec3, end: Vec3, side: f32) -> Option<Axis> {
        let d = end - start;
        let length = d.length();
        if length.is_nan() || length <= 1e-6 {
            return None;
        }
        let dir = d / length;
        let front = [Vec3::Z, Vec3::NEG_Y, Vec3::X].into_iter().find_map(|f| (f - dir * f.dot(dir)).try_normalize())?;
        let width = dir.cross(front).normalize();
        let outer = if side != 0.0 && width.x * side < 0.0 { -width } else { width };
        Some(Axis { start, end, dir, length, front, width, outer })
    }

    /// Distance along the axis from `start`, and the part of `p - start` across it.
    pub fn split(&self, p: Vec3) -> (f32, Vec3) {
        let d = p - self.start;
        let t = d.dot(self.dir);
        (t, d - self.dir * t)
    }

    /// The closest points of two axes as parameters in 0..1 along each.
    pub fn closest(&self, other: &Axis) -> (f32, f32) {
        let (d1, d2) = (self.end - self.start, other.end - other.start);
        let r = self.start - other.start;
        let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
        let (c, b) = (d1.dot(r), d1.dot(d2));
        let den = a * e - b * b;
        let mut s = if den > 1e-12 { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.0 };
        let mut t = (b * s + f) / e.max(1e-12);
        if t < 0.0 {
            t = 0.0;
            s = (-c / a.max(1e-12)).clamp(0.0, 1.0);
        } else if t > 1.0 {
            t = 1.0;
            s = ((b - c) / a.max(1e-12)).clamp(0.0, 1.0);
        }
        (s, t)
    }

    pub fn at(&self, s: f32) -> Vec3 {
        self.start + (self.end - self.start) * s
    }
}

impl Segments {
    pub fn new(model: &BodyModel) -> Segments {
        let joints = model.joints.len();
        let mut roots = [None; SEGMENTS];
        for s in Segment::ALL {
            roots[s.index()] = s.root(model).filter(|j| *j < joints);
        }
        let mut joint_segment = vec![None; joints];
        for (j, slot) in joint_segment.iter_mut().enumerate() {
            let mut at = Some(j);
            while let Some(k) = at {
                if let Some(s) = Segment::ALL.into_iter().find(|s| roots[s.index()] == Some(k)) {
                    *slot = Some(s);
                    break;
                }
                at = model.parents.get(k).copied().flatten();
            }
        }
        let member = (0..model.vertex_count())
            .map(|v| {
                let mut m = [0.0f32; SEGMENTS];
                for (j, w) in model.influences_of(v) {
                    if let Some(s) = joint_segment.get(j).copied().flatten() {
                        m[s.index()] += w;
                    }
                }
                m
            })
            .collect();
        let toe = |role: &str| model.role(role).and_then(|r| r.first().copied());
        Segments { roots, joint_segment, member, toes: [toe("toe_l"), toe("toe_r")], crown: model.crown().to_vec() }
    }

    pub fn vertex_count(&self) -> usize {
        self.member.len()
    }

    /// How much of a vertex's skin weight the segment's joints hold, 0..1.
    pub fn membership(&self, vertex: usize, segment: Segment) -> f32 {
        self.member.get(vertex).map_or(0.0, |m| m[segment.index()])
    }

    pub(crate) fn members(&self, vertex: usize) -> &[f32; SEGMENTS] {
        &self.member[vertex]
    }

    pub fn joint_segment(&self, joint: usize) -> Option<Segment> {
        self.joint_segment.get(joint).copied().flatten()
    }

    pub fn root(&self, segment: Segment) -> Option<usize> {
        self.roots[segment.index()]
    }

    /// Every segment's axis for joint positions and mesh positions in one configuration. Hands, feet and the head
    /// end where their own skin ends along the direction from the joint (toward the toe joint for a foot, the
    /// crown for the head).
    pub fn axes(&self, joints: &[Vec3], positions: &[Vec3]) -> [Option<Axis>; SEGMENTS] {
        let mut out = [None; SEGMENTS];
        let at = |s: Segment| self.root(s).and_then(|j| joints.get(j).copied());
        for s in Segment::ALL {
            let Some(start) = (if s == Segment::Pelvis {
                match (at(Segment::ThighL), at(Segment::ThighR)) {
                    (Some(a), Some(b)) => Some((a + b) * 0.5),
                    _ => at(s),
                }
            } else {
                at(s)
            }) else {
                continue;
            };
            let end = match s {
                Segment::Pelvis => at(Segment::Abdomen).or_else(|| at(Segment::Chest)).or_else(|| at(Segment::Neck)),
                Segment::Abdomen => at(Segment::Chest).or_else(|| at(Segment::Neck)),
                Segment::Head | Segment::HandL | Segment::HandR | Segment::FootL | Segment::FootR => self.reach(s, start, joints, positions),
                _ => s.next().and_then(at),
            };
            if let Some(end) = end {
                out[s.index()] = Axis::new(start, end, s.side());
            }
        }
        out
    }

    fn reach(&self, s: Segment, start: Vec3, joints: &[Vec3], positions: &[Vec3]) -> Option<Vec3> {
        let strong: Vec<Vec3> = (0..self.member.len().min(positions.len())).filter(|v| self.member[*v][s.index()] >= 0.5).map(|v| positions[v]).collect();
        let toward = match s {
            Segment::FootL => self.toes[0].and_then(|j| joints.get(j).copied()),
            Segment::FootR => self.toes[1].and_then(|j| joints.get(j).copied()),
            Segment::Head => self.crown.iter().filter_map(|i| positions.get(*i as usize)).copied().max_by(|a, b| a.y.total_cmp(&b.y)),
            _ => None,
        };
        let centroid = if strong.is_empty() { None } else { Some(strong.iter().copied().sum::<Vec3>() / strong.len() as f32) };
        let dir = toward.or(centroid).and_then(|p| (p - start).try_normalize())?;
        let far = strong.iter().map(|p| (*p - start).dot(dir)).fold(0.0f32, f32::max);
        (far > 1e-6).then(|| start + dir * far)
    }
}
