use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::proportions::SECTION_PCT;
use crate::segment::Segment;
use crate::util::{bell, finite, lobe, range, smoothstep, window};

fn hundred() -> f32 {
    100.0
}

/// Width and depth of one arm segment in percent, 100 leaving it as it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Section {
    #[serde(default = "hundred")]
    pub width_pct: f32,
    #[serde(default = "hundred")]
    pub depth_pct: f32,
}

impl Default for Section {
    fn default() -> Self {
        Section { width_pct: 100.0, depth_pct: 100.0 }
    }
}

/// One arm's sections: the upper arm and the forearm.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ArmSide {
    #[serde(default)]
    pub upper_arm: Section,
    #[serde(default)]
    pub forearm: Section,
}

/// The arm section layer: independent width and depth per arm segment, scaled about the segment's own axis and
/// eased to half at the elbow and the ends so neighbouring segments meet smoothly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ArmSection {
    #[serde(default)]
    pub left: ArmSide,
    #[serde(default)]
    pub right: ArmSide,
}

impl ArmSection {
    pub fn symmetric(side: ArmSide) -> ArmSection {
        ArmSection { left: side, right: side }
    }

    fn parts(&self) -> [(Segment, Section); 4] {
        [
            (Segment::UpperArmL, self.left.upper_arm),
            (Segment::ForearmL, self.left.forearm),
            (Segment::UpperArmR, self.right.upper_arm),
            (Segment::ForearmR, self.right.forearm),
        ]
    }

    pub fn is_identity(&self) -> bool {
        self.parts().iter().all(|(_, s)| s.width_pct == 100.0 && s.depth_pct == 100.0)
    }

    pub fn check(&self) -> Result<(), String> {
        finite("arm section", &self.parts().iter().flat_map(|(_, s)| [s.width_pct, s.depth_pct]).collect::<Vec<_>>())
    }

    pub(crate) fn apply(&self, body: &mut Body) {
        if self.is_identity() {
            return;
        }
        for (seg, s) in self.parts() {
            let Some(axis) = body.axis(seg) else { continue };
            let kw = range(s.width_pct, SECTION_PCT[0], SECTION_PCT[1], 100.0) / 100.0 - 1.0;
            let kd = range(s.depth_pct, SECTION_PCT[0], SECTION_PCT[1], 100.0) / 100.0 - 1.0;
            if kw == 0.0 && kd == 0.0 {
                continue;
            }
            for v in 0..body.positions.len() {
                let m = body.member(v, seg);
                if m <= 0.0 {
                    continue;
                }
                let (t, across) = axis.split(body.positions[v]);
                let tau = t / axis.length;
                let ease = 0.5 + 0.5 * smoothstep(0.0, 0.15, tau) * (1.0 - smoothstep(0.85, 1.0, tau));
                let d = axis.width * (across.dot(axis.width) * kw) + axis.front * (across.dot(axis.front) * kd);
                body.positions[v] += d * (ease * m);
            }
        }
        body.moved();
    }
}

/// One shin's relief in millimetres: the tibial crest down the front, and the calf at the back (its peak at
/// `calf_height` of the shin's length below the knee, `calf_balance` from the inner head at -1 to the outer at 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shin {
    #[serde(default)]
    pub crest_mm: f32,
    #[serde(default)]
    pub calf_mm: f32,
    #[serde(default = "calf_height")]
    pub calf_height: f32,
    #[serde(default)]
    pub calf_balance: f32,
}

fn calf_height() -> f32 {
    0.3
}

impl Default for Shin {
    fn default() -> Self {
        Shin { crest_mm: 0.0, calf_mm: 0.0, calf_height: calf_height(), calf_balance: 0.0 }
    }
}

/// The shin relief layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ShinRelief {
    #[serde(default)]
    pub left: Shin,
    #[serde(default)]
    pub right: Shin,
}

pub const CREST_MM: [f32; 2] = [-10.0, 15.0];
pub const CALF_MM: [f32; 2] = [-30.0, 40.0];
const CREST_TURN: f32 = 0.35;
const CALF_HEADS: f32 = 0.6;

impl ShinRelief {
    pub fn symmetric(side: Shin) -> ShinRelief {
        ShinRelief { left: side, right: side }
    }

    pub fn is_identity(&self) -> bool {
        [self.left, self.right].iter().all(|s| s.crest_mm == 0.0 && s.calf_mm == 0.0)
    }

    pub fn check(&self) -> Result<(), String> {
        finite("shin relief", &[self.left, self.right].iter().flat_map(|s| [s.crest_mm, s.calf_mm, s.calf_height, s.calf_balance]).collect::<Vec<_>>())
    }

    pub(crate) fn apply(&self, body: &mut Body) {
        if self.is_identity() {
            return;
        }
        for (seg, s) in [(Segment::ShinL, self.left), (Segment::ShinR, self.right)] {
            let Some(axis) = body.axis(seg) else { continue };
            let crest = range(s.crest_mm, CREST_MM[0], CREST_MM[1], 0.0) * body.mm;
            let calf = range(s.calf_mm, CALF_MM[0], CALF_MM[1], 0.0) * body.mm;
            if crest == 0.0 && calf == 0.0 {
                continue;
            }
            let height = range(s.calf_height, 0.1, 0.7, calf_height());
            let balance = range(s.calf_balance, -1.0, 1.0, 0.0);
            let crest_dir = (axis.front * CREST_TURN.cos() - axis.outer * CREST_TURN.sin()).normalize();
            let inner_head = -axis.front * CALF_HEADS.cos() - axis.outer * CALF_HEADS.sin();
            let outer_head = -axis.front * CALF_HEADS.cos() + axis.outer * CALF_HEADS.sin();
            for v in 0..body.positions.len() {
                let m = body.member(v, seg);
                if m <= 0.0 {
                    continue;
                }
                let (t, across) = axis.split(body.positions[v]);
                let Some(out) = across.try_normalize() else { continue };
                let tau = t / axis.length;
                let ridge = crest * window(tau, 0.15, 0.85, 0.1) * lobe(out.dot(crest_dir), 16);
                let heads = (1.0 - balance) * 0.5 * lobe(out.dot(inner_head), 6) + (1.0 + balance) * 0.5 * lobe(out.dot(outer_head), 6);
                let belly = calf * bell((tau - height) / 0.3) * heads.min(1.0);
                body.positions[v] += out * ((ridge + belly) * m);
            }
        }
        body.moved();
    }
}

/// The back surface layer in millimetres, each positive value making its feature more pronounced: the groove
/// over the spine, the shoulder blades, the hollow of the lower back, and the erector ridges beside the spine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct BackSurface {
    #[serde(default)]
    pub spine_groove_mm: f32,
    #[serde(default)]
    pub scapula_mm: f32,
    #[serde(default)]
    pub lumbar_mm: f32,
    #[serde(default)]
    pub erector_mm: f32,
}

pub const GROOVE_MM: [f32; 2] = [-10.0, 20.0];
pub const SCAPULA_MM: [f32; 2] = [-15.0, 25.0];
pub const LUMBAR_MM: [f32; 2] = [-30.0, 40.0];
pub const ERECTOR_MM: [f32; 2] = [-10.0, 20.0];

impl BackSurface {
    pub fn is_identity(&self) -> bool {
        self.spine_groove_mm == 0.0 && self.scapula_mm == 0.0 && self.lumbar_mm == 0.0 && self.erector_mm == 0.0
    }

    pub fn check(&self) -> Result<(), String> {
        finite("back surface", &[self.spine_groove_mm, self.scapula_mm, self.lumbar_mm, self.erector_mm])
    }

    pub(crate) fn apply(&self, body: &mut Body) {
        if self.is_identity() {
            return;
        }
        let (Some(pelvis), Some(chest), Some(neck), Some(hw)) =
            (body.axis(Segment::Pelvis), body.axis(Segment::Chest), body.axis(Segment::Neck), body.half_span(Segment::UpperArmL, Segment::UpperArmR))
        else {
            return;
        };
        let groove = range(self.spine_groove_mm, GROOVE_MM[0], GROOVE_MM[1], 0.0) * body.mm;
        let scapula = range(self.scapula_mm, SCAPULA_MM[0], SCAPULA_MM[1], 0.0) * body.mm;
        let lumbar = range(self.lumbar_mm, LUMBAR_MM[0], LUMBAR_MM[1], 0.0) * body.mm;
        let erector = range(self.erector_mm, ERECTOR_MM[0], ERECTOR_MM[1], 0.0) * body.mm;
        let cx = body.midline();
        let (y0, yc, yn) = (pelvis.start.y, chest.start.y, neck.start.y);
        let torso = [Segment::Pelvis, Segment::Abdomen, Segment::Chest, Segment::ClavicleL, Segment::ClavicleR];
        let lumbar_y = body.axis(Segment::Abdomen).map_or(y0 + (yc - y0) * 0.6, |a| (a.start.y + a.end.y) * 0.5);
        let lumbar_half = ((yc - y0) * 0.45).max(1e-6);
        let blade_y = yc + (yn - yc) * 0.5;
        let (blade_x, blade_rx, blade_ry) = (hw * 0.45, hw * 0.32, ((yn - yc) * 0.38).max(1e-6));
        for v in 0..body.positions.len() {
            let m: f32 = torso.iter().map(|s| body.member(v, *s)).sum::<f32>().min(1.0);
            if m <= 0.0 {
                continue;
            }
            let n = body.normals[v];
            let back = smoothstep(0.0, 0.45, -n.z);
            if back <= 0.0 {
                continue;
            }
            let p = body.positions[v];
            let (x, y) = (p.x - cx, p.y);
            let span = window(y, y0, yn, (yn - y0) * 0.08);
            let mut out = 0.0;
            out -= groove * (-(x / (hw * 0.16)).powi(2)).exp() * span;
            out += erector * (-((x.abs() - hw * 0.2) / (hw * 0.08)).powi(2)).exp() * window(y, y0, yc + (yn - yc) * 0.3, (yn - y0) * 0.1);
            out -= lumbar * bell((y - lumbar_y) / lumbar_half) * (-(x / (hw * 0.6)).powi(2)).exp();
            let (bx, by) = ((x.abs() - blade_x) / blade_rx, (y - blade_y) / blade_ry);
            out += scapula * bell((bx * bx + by * by).sqrt());
            body.positions[v] += n * (out * back * m);
        }
        body.moved();
    }
}

/// One foot's profile: the inner arch raised in millimetres (negative flattens it), the instep raised, and the
/// width at the heel and at the ball in percent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Foot {
    #[serde(default)]
    pub arch_mm: f32,
    #[serde(default)]
    pub instep_mm: f32,
    #[serde(default = "hundred")]
    pub heel_width_pct: f32,
    #[serde(default = "hundred")]
    pub ball_width_pct: f32,
}

impl Default for Foot {
    fn default() -> Self {
        Foot { arch_mm: 0.0, instep_mm: 0.0, heel_width_pct: 100.0, ball_width_pct: 100.0 }
    }
}

/// The foot profile layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FootProfile {
    #[serde(default)]
    pub left: Foot,
    #[serde(default)]
    pub right: Foot,
}

pub const ARCH_MM: [f32; 2] = [-15.0, 20.0];
pub const INSTEP_MM: [f32; 2] = [-10.0, 15.0];
pub const FOOT_PCT: [f32; 2] = [70.0, 140.0];

impl FootProfile {
    pub fn symmetric(side: Foot) -> FootProfile {
        FootProfile { left: side, right: side }
    }

    pub fn is_identity(&self) -> bool {
        [self.left, self.right].iter().all(|f| f.arch_mm == 0.0 && f.instep_mm == 0.0 && f.heel_width_pct == 100.0 && f.ball_width_pct == 100.0)
    }

    pub fn check(&self) -> Result<(), String> {
        finite("foot profile", &[self.left, self.right].iter().flat_map(|f| [f.arch_mm, f.instep_mm, f.heel_width_pct, f.ball_width_pct]).collect::<Vec<_>>())
    }

    pub(crate) fn apply(&self, body: &mut Body) {
        if self.is_identity() {
            return;
        }
        for (seg, f) in [(Segment::FootL, self.left), (Segment::FootR, self.right)] {
            let Some(axis) = body.axis(seg) else { continue };
            let Some(forward) = Vec3::new(axis.dir.x, 0.0, axis.dir.z).try_normalize() else { continue };
            let side = seg.side();
            let mut lateral = Vec3::Y.cross(forward).normalize();
            if lateral.x * side < 0.0 {
                lateral = -lateral;
            }
            let members: Vec<usize> = (0..body.positions.len()).filter(|v| body.member(*v, seg) > 0.0).collect();
            if members.is_empty() {
                continue;
            }
            let strong = || members.iter().filter(|v| body.member(**v, seg) >= 0.5).map(|v| body.positions[*v]);
            let sole = strong().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let heel = strong().map(|p| (p - axis.start).dot(forward)).fold(f32::INFINITY, f32::min);
            let tip = strong().map(|p| (p - axis.start).dot(forward)).fold(f32::NEG_INFINITY, f32::max);
            let ankle = (axis.start.y - sole).max(1e-6);
            if tip.partial_cmp(&heel) != Some(std::cmp::Ordering::Greater) {
                continue;
            }
            let arch = range(f.arch_mm, ARCH_MM[0], ARCH_MM[1], 0.0) * body.mm;
            let instep = range(f.instep_mm, INSTEP_MM[0], INSTEP_MM[1], 0.0) * body.mm;
            let kh = range(f.heel_width_pct, FOOT_PCT[0], FOOT_PCT[1], 100.0) / 100.0;
            let kb = range(f.ball_width_pct, FOOT_PCT[0], FOOT_PCT[1], 100.0) / 100.0;
            let half = strong().map(|p| (p - axis.start).dot(lateral).abs()).fold(0.0f32, f32::max).max(1e-6);
            for v in members {
                let m = body.member(v, seg);
                let p = body.positions[v];
                let s = ((p - axis.start).dot(forward) - heel) / (tip - heel);
                let lat = (p - axis.start).dot(lateral);
                let h = p.y - sole;
                let medial = smoothstep(-0.2, 0.6, -lat / half);
                let low = 1.0 - smoothstep(0.0, ankle * 0.35, h);
                let lift = arch * bell((s - 0.45) / 0.28) * medial * low;
                let top = smoothstep(0.3, 0.7, body.normals[v].y) * smoothstep(ankle * 0.3, ankle * 0.6, h);
                let rise = instep * bell((s - 0.55) / 0.3) * top;
                let k = kh + (kb - kh) * smoothstep(0.25, 0.7, s);
                let below = 1.0 - smoothstep(ankle * 0.6, ankle, h);
                let widen = lateral * (lat * (k - 1.0) * below);
                body.positions[v] += (Vec3::Y * lift + body.normals[v] * rise + widen) * m;
            }
        }
        body.moved();
    }
}
