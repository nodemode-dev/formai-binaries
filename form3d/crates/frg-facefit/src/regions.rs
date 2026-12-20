use frg_face::FaceState;
use glam::Vec3;

use crate::geom::TriGrid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Centre,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Brow,
    Eye,
    EyeCheek,
    CheekPuff,
    Nose,
    Jaw,
    Mouth,
    Tongue,
}

impl Region {
    pub fn label(self) -> &'static str {
        match self {
            Region::Brow => "brow",
            Region::Eye | Region::EyeCheek => "eyes",
            Region::CheekPuff => "cheek",
            Region::Nose => "nose",
            Region::Jaw => "jaw",
            Region::Mouth => "mouth",
            Region::Tongue => "tongue",
        }
    }
}

pub fn side_of(name: &str) -> Side {
    if name.ends_with("Left") {
        Side::Left
    } else if name.ends_with("Right") {
        Side::Right
    } else {
        Side::Centre
    }
}

pub fn region_of(name: &str) -> Region {
    if name.starts_with("brow") {
        Region::Brow
    } else if name.starts_with("eyeSquint") || name.starts_with("cheekSquint") || name.starts_with("cheekRaiser") {
        Region::EyeCheek
    } else if name.starts_with("eye") || name.starts_with("pupil") {
        Region::Eye
    } else if name.starts_with("cheekPuff") {
        Region::CheekPuff
    } else if name.starts_with("nose") {
        Region::Nose
    } else if name.starts_with("jaw") {
        Region::Jaw
    } else if name.starts_with("tongue") {
        Region::Tongue
    } else {
        Region::Mouth
    }
}

pub struct Frame {
    pub origin: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub fwd: Vec3,
    pub iod: f32,
}

pub fn landmark(s: &FaceState, name: &str) -> Option<Vec3> {
    s.landmarks.get(name).map(|l| Vec3::from(l.p))
}

fn eye_centre(s: &FaceState, side: &str) -> Option<Vec3> {
    landmark(s, &format!("eye_{side}_center")).or_else(|| {
        let a = landmark(s, &format!("eye_{side}_inner"))?;
        let b = landmark(s, &format!("eye_{side}_outer"))?;
        Some((a + b) * 0.5)
    })
}

pub fn mouth_point(s: &FaceState) -> Option<Vec3> {
    landmark(s, "mouth_center").or_else(|| {
        let a = landmark(s, "lip_upper_mid")?;
        let b = landmark(s, "lip_lower_mid")?;
        Some((a + b) * 0.5)
    })
}

impl Frame {
    pub fn from_landmarks(s: &FaceState) -> Option<Frame> {
        let l = eye_centre(s, "l")?;
        let r = eye_centre(s, "r")?;
        let mouth = mouth_point(s).or_else(|| landmark(s, "chin"))?;
        let iod = (l - r).length();
        if iod < 1e-6 {
            return None;
        }
        let right = (l - r) / iod;
        let mid = (l + r) * 0.5;
        let up = (mid - mouth).try_normalize()?;
        let up = (up - right * up.dot(right)).try_normalize()?;
        let fwd = right.cross(up).normalize();
        Some(Frame { origin: mid, right, up, fwd, iod })
    }

    pub fn local(&self, p: Vec3) -> Vec3 {
        let d = (p - self.origin) / self.iod;
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.fwd))
    }

    pub fn reflect_point(&self, p: Vec3) -> Vec3 {
        p - self.right * (2.0 * (p - self.origin).dot(self.right))
    }

    pub fn reflect_vec(&self, d: Vec3) -> Vec3 {
        d - self.right * (2.0 * d.dot(self.right))
    }
}

fn sm(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn band(lo: f32, hi: f32, ramp: f32, x: f32) -> f32 {
    sm(lo - ramp, lo, x) * (1.0 - sm(hi, hi + ramp, x))
}

fn ellipse(a: f32, b: f32, ca: f32, cb: f32, ra: f32, rb: f32) -> f32 {
    let e = (((a - ca) / ra).powi(2) + ((b - cb) / rb).powi(2)).sqrt();
    1.0 - sm(0.75, 1.5, e)
}

fn side_gate(side: Side, a: f32) -> f32 {
    match side {
        Side::Centre => 1.0,
        Side::Left => sm(-0.15, 0.15, a),
        Side::Right => sm(-0.15, 0.15, -a),
    }
}

pub fn weight(region: Region, side: Side, f: &Frame, p: Vec3) -> f32 {
    let q = f.local(p);
    let (a, b) = (q.x, q.y);
    let w = match region {
        Region::Brow => sm(-0.2, 0.25, b) * (1.0 - sm(1.3, 1.9, a.abs())),
        Region::Eye => {
            let c = if side == Side::Right { -0.5 } else { 0.5 };
            if side == Side::Centre {
                ellipse(a.abs(), b, 0.5, 0.0, 0.7, 0.6)
            } else {
                ellipse(a, b, c, 0.0, 0.7, 0.6)
            }
        }
        Region::EyeCheek => {
            let c = if side == Side::Right { -0.5 } else { 0.5 };
            let eye = if side == Side::Centre { ellipse(a.abs(), b, 0.5, 0.0, 0.8, 0.7) } else { ellipse(a, b, c, 0.0, 0.8, 0.7) };
            let cheek = band(-1.1, 0.2, 0.3, b) * band(0.15, 1.7, 0.3, a.abs());
            eye.max(cheek)
        }
        Region::CheekPuff => band(-1.9, -0.35, 0.3, b) * band(0.2, 1.8, 0.3, a.abs()),
        Region::Nose => band(-1.25, 0.0, 0.3, b) * (1.0 - sm(0.7, 1.2, a.abs())),
        Region::Jaw => (1.0 - sm(-0.8, -0.35, b)) * (1.0 - sm(2.0, 2.8, a.abs())),
        Region::Mouth => band(-2.4, -0.5, 0.35, b) * (1.0 - sm(1.5, 2.1, a.abs())),
        Region::Tongue => 0.0,
    };
    w * side_gate(side, a)
}

pub fn masks_for(name: &str, f: &Frame, pos: &[Vec3]) -> Vec<f32> {
    let (region, side) = (region_of(name), side_of(name));
    pos.iter().map(|p| weight(region, side, f, *p)).collect()
}

pub fn mirror_map(f: &Frame, pos: &[Vec3], tris: &[[u32; 3]], tolerance: f32) -> Vec<u32> {
    let grid = TriGrid::new(pos, tris);
    pos.iter()
        .enumerate()
        .map(|(i, p)| {
            let q = f.reflect_point(*p);
            match grid.closest(pos, tris, q, tolerance, &|_, _| true) {
                Some(hit) => {
                    let t = tris[hit.tri as usize];
                    let k = (0..3).max_by(|a, b| hit.bary[*a].total_cmp(&hit.bary[*b])).unwrap_or(0);
                    t[k]
                }
                None => i as u32,
            }
        })
        .collect()
}

pub fn symmetrize(f: &Frame, mirror: &[u32], d: &mut [Vec3]) {
    let src = d.to_vec();
    for i in 0..d.len() {
        let m = mirror[i] as usize;
        d[i] = (src[i] + f.reflect_vec(src[m])) * 0.5;
    }
}

pub fn mirrored(f: &Frame, mirror: &[u32], d: &[Vec3]) -> Vec<Vec3> {
    (0..d.len()).map(|i| f.reflect_vec(d[mirror[i] as usize])).collect()
}
