use std::collections::BTreeMap;

use glam::{Mat3, Mat4, Quat, Vec3};

const CREASE: f32 = 0.35;
const LEAST: f32 = 2e-5;
const FEW: [f32; 2] = [0.55, 1.0];
const MORE: [f32; 3] = [0.45, 0.75, 1.0];
const FAR: f32 = 100.0;
/// Past this the blend of a joint's two sides is so thin that a shape would have to overreach.
const MOST: f32 = 125.0;

/// A shape that gives a bent joint back the flesh that plain skinning takes from it: raised from nought at `from` to
/// whole at `whole`, and, when something follows it, back to nought at `to`.
#[derive(Debug, Clone)]
pub struct Bend {
    pub joint: usize,
    pub over: usize,
    pub axis: Vec3,
    pub toward: Vec3,
    pub much: f32,
    pub from: f32,
    pub whole: f32,
    pub to: Option<f32>,
}

/// Which joints are to keep their volume, and how each of them bends, found once for a skeleton at rest.
#[derive(Debug, Clone, Default)]
pub struct Bends {
    pub of: Vec<Bend>,
    under: Vec<Vec<bool>>,
    /// For each bend the same one of the joints beside it, such as the other thigh's: where two share a point, neither pushes it.
    beside: Vec<Vec<usize>>,
    joints: Vec<Vec3>,
}

/// For a joint the bone above it, the one it runs to, the way it bends and how far, in degrees.
const HINGES: [(&str, &str, &str, Way, f32); 14] = [
    ("LowerArm", "UpperArm", "Hand", Way::Front, 145.0), ("LowerLeg", "UpperLeg", "Foot", Way::Back, 150.0), ("Hand", "LowerArm", "MiddleProximal", Way::Palm, 80.0), ("Hand", "LowerArm", "MiddleProximal", Way::Knuckle, 70.0),
    ("Foot", "LowerLeg", "Toes", Way::Up, 40.0), ("Foot", "LowerLeg", "Toes", Way::Down, 50.0), ("Toes", "Foot", "", Way::Up, 60.0), ("UpperArm", "Shoulder", "LowerArm", Way::Up, 130.0),
    ("UpperArm", "Shoulder", "LowerArm", Way::Front, 110.0), ("UpperArm", "Shoulder", "LowerArm", Way::Back, 50.0), ("UpperArm", "Shoulder", "LowerArm", Way::Down, 50.0), ("UpperLeg", "hips", "LowerLeg", Way::Front, 125.0),
    ("UpperLeg", "hips", "LowerLeg", Way::Out, 70.0), ("UpperLeg", "hips", "LowerLeg", Way::Back, 40.0),
];
const FINGERS: [&str; 4] = ["Index", "Middle", "Ring", "Little"];
const LINKS: [(&str, &str, f32); 3] = [("Proximal", "Intermediate", 95.0), ("Intermediate", "Distal", 110.0), ("Distal", "", 80.0)];

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Front,
    Back,
    Up,
    Down,
    Out,
    Palm,
    Knuckle,
}

/// The shape of one `Bend` on one mesh.
pub type Moves = Vec<(u32, Vec3)>;

fn palm(at: &dyn Fn(&str) -> Option<Vec3>, side: &str) -> Option<Vec3> {
    let n = |s: &str| at(&format!("{side}{s}"));
    let wrist = n("Hand")?;
    let (mid, a, b) = (n("MiddleProximal")?, n("IndexProximal")?, n("LittleProximal").or_else(|| n("RingProximal"))?);
    let flat = (mid - wrist).cross(a - b).normalize_or_zero();
    let inward = Vec3::new(if side == "left" { -0.6 } else { 0.6 }, -0.75, 0.0);
    Some(if flat.dot(inward) < 0.0 { -flat } else { flat })
}

impl Bends {
    /// `human` names the joints by their VRM bones; `joints` are their places at rest.
    pub fn new(human: &BTreeMap<String, usize>, joints: &[Vec3], parents: &[Option<usize>]) -> Bends {
        let at = |n: &str| human.get(n).map(|j| joints[*j]);
        let mut of: Vec<Bend> = Vec::new();
        let mut add = |name: &str, over: &str, next: Option<Vec3>, toward: Vec3, most: f32, much: f32| {
            let (Some(j), Some(o)) = (human.get(name), human.get(over)) else { return };
            let along = next.map_or_else(|| joints[*j] - joints[*o], |n| n - joints[*j]).normalize_or_zero();
            let axis = along.cross(toward).normalize_or_zero();
            if axis == Vec3::ZERO {
                return;
            }
            let steps: &[f32] = if most > FAR { &MORE } else { &FEW };
            let at = |k: usize| most.min(MOST).to_radians() * steps[k];
            for k in 0..steps.len() {
                of.push(Bend { joint: *j, over: *o, axis, toward, much, from: if k == 0 { 0.0 } else { at(k - 1) }, whole: at(k), to: (k + 1 < steps.len()).then(|| at(k + 1)) });
            }
        };
        for side in ["left", "right"] {
            let out = Vec3::X * if side == "left" { 1.0 } else { -1.0 };
            let inner = palm(&at, side);
            for (name, over, next, way, most) in HINGES {
                let over = if over == "hips" { over.to_string() } else { format!("{side}{over}") };
                let own = format!("{side}{name}");
                let over = if human.contains_key(&over) { over } else { "upperChest".into() };
                let over = if human.contains_key(&over) { over } else { "chest".into() };
                let toward = match way {
                    Way::Front => Vec3::Z,
                    Way::Back => Vec3::NEG_Z,
                    Way::Up => Vec3::Y,
                    Way::Down => Vec3::NEG_Y,
                    Way::Out => out,
                    Way::Palm | Way::Knuckle => match inner {
                        Some(p) => if way == Way::Palm { p } else { -p },
                        None => continue,
                    },
                };
                add(&own, &over, at(&format!("{side}{next}")), toward, most, match name { "UpperArm" => 0.3, "UpperLeg" => 0.55, _ => 0.85 });
            }
            let Some(inner) = inner else { continue };
            for f in FINGERS {
                for (k, (link, next, most)) in LINKS.iter().enumerate() {
                    let over = if k == 0 { format!("{side}Hand") } else { format!("{side}{f}{}", LINKS[k - 1].0) };
                    add(&format!("{side}{f}{link}"), &over, at(&format!("{side}{f}{next}")), inner, *most, 0.85);
                }
            }
            for (link, over, next, most) in [("Proximal", "Metacarpal", "Distal", 60.0), ("Distal", "Proximal", "", 80.0)] {
                add(&format!("{side}Thumb{link}"), &format!("{side}Thumb{over}"), at(&format!("{side}Thumb{next}")), inner, most, 0.6);
            }
        }
        let under = of
            .iter()
            .map(|b| (0..joints.len()).map(|j| std::iter::successors(Some(j), |k| parents[*k]).take(joints.len() + 1).any(|k| k == b.joint)).collect())
            .collect();
        let same = |a: &Bend, b: &Bend| a.over == b.over && a.joint != b.joint && a.whole == b.whole && (a.toward.abs() - b.toward.abs()).length() < 0.3;
        let beside = of.iter().map(|a| (0..of.len()).filter(|k| same(a, &of[*k])).collect()).collect();
        Bends { of, under, beside, joints: joints.to_vec() }
    }

    /// The shapes of a skinned mesh, one for each bend, as moves of its points at rest. Skin and clothes each have
    /// their own, from the same joints, so the one stays over the other.
    pub fn shapes(&self, points: &[[f32; 3]], held: &dyn Fn(usize, &mut dyn FnMut(usize, f32))) -> Vec<Moves> {
        let mut out: Vec<Moves> = vec![Vec::new(); self.of.len()];
        let mut by: Vec<Vec<usize>> = vec![Vec::new(); self.joints.len()];
        for (k, under) in self.under.iter().enumerate() {
            under.iter().enumerate().filter(|(_, u)| **u).for_each(|(j, _)| by[j].push(k));
        }
        let mut shares = vec![0.0f32; self.of.len()];
        let mut touched: Vec<usize> = Vec::new();
        for (v, p) in points.iter().enumerate() {
            held(v, &mut |j, w| {
                for k in by.get(j).into_iter().flatten() {
                    if shares[*k] == 0.0 {
                        touched.push(*k);
                    }
                    shares[*k] += w;
                }
            });
            let alone: Vec<f32> = touched.iter().map(|k| 1.0 - (self.beside[*k].iter().map(|b| shares[*b]).fold(0.0, f32::max) / shares[*k].max(1e-6)).min(1.0)).collect();
            for (k, alone) in touched.drain(..).zip(alone) {
                let m = std::mem::take(&mut shares[k]);
                if m > 0.004 && m < 0.996 {
                    let b = &self.of[k];
                    let from = Vec3::from(*p) - self.joints[b.joint];
                    let side = (0.5 - from.normalize_or_zero().dot(b.toward)).clamp(0.0, 1.0);
                    let d = kept(from, b.axis, b.whole, m) * (alone * b.much * (CREASE + (1.0 - CREASE) * side));
                    if d.length_squared() > LEAST * LEAST {
                        out[k].push((v as u32, d));
                    }
                }
            }
        }
        out
    }

    /// How far each shape is raised when the joints stand as `turn` says: each joint's matrix times its inverse at rest.
    pub fn raised(&self, turn: &[Mat4]) -> Vec<f32> {
        let mut last: Option<(usize, usize, Vec3)> = None;
        self.of
            .iter()
            .map(|b| {
                let spun = match last {
                    Some((j, o, s)) if j == b.joint && o == b.over => s,
                    _ => {
                        let q = |j: usize| turn.get(j).map_or(Quat::IDENTITY, |m| m.to_scale_rotation_translation().1.normalize());
                        let d = (q(b.over).inverse() * q(b.joint)).normalize();
                        let s = (if d.w < 0.0 { -d } else { d }).to_scaled_axis();
                        last = Some((b.joint, b.over, s));
                        s
                    }
                };
                let angle = spun.dot(b.axis);
                let up = ((angle - b.from) / (b.whole - b.from)).clamp(0.0, 1.0);
                match b.to {
                    Some(to) if angle > b.whole => ((to - angle) / (to - b.whole)).clamp(0.0, 1.0),
                    _ => up,
                }
            })
            .collect()
    }
}

/// What a point that is held by `m` of a joint turned by `angle` about `axis` lacks: the way from where plain skinning
/// puts it towards where it would be on an arc about the joint, seen from its place at rest. Both are worked out from
/// the same place at rest, side by side.
fn kept(p: Vec3, axis: Vec3, angle: f32, m: f32) -> Vec3 {
    let turned = Mat3::from_axis_angle(axis, angle);
    let plain = Mat3::IDENTITY * (1.0 - m) + turned * m;
    let (s, c) = (angle * 0.5).sin_cos();
    let arc = 2.0 * (m * s).atan2(1.0 - m + m * c);
    let want = Mat3::from_axis_angle(axis, arc) * p - plain * p;
    if plain.determinant().abs() < 0.02 {
        return Vec3::ZERO;
    }
    plain.inverse() * want
}
