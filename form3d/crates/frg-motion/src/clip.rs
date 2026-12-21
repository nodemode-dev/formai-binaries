use glam::{Quat, Vec3};

use crate::codec::{Reader, Writer};

pub const MAGIC: &[u8; 8] = b"F3CLIP\0\0";
pub const FORMAT: u32 = 1;

/// How a clip's root moves: kept on the spot, over the ground plane only, or in full (vertical travel too). A
/// clip's own root height always plays; this says what its horizontal travel means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RootMotion {
    #[default]
    InPlace,
    Ground,
    Full,
}

impl RootMotion {
    pub fn code(self) -> u8 {
        match self {
            RootMotion::InPlace => 0,
            RootMotion::Ground => 1,
            RootMotion::Full => 2,
        }
    }

    pub fn from_code(c: u8) -> Option<RootMotion> {
        match c {
            0 => Some(RootMotion::InPlace),
            1 => Some(RootMotion::Ground),
            2 => Some(RootMotion::Full),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RootMotion::InPlace => "in_place",
            RootMotion::Ground => "ground",
            RootMotion::Full => "full",
        }
    }
}

/// A clip's skeleton: names, parents (parents first), and the bind every frame is relative to, as local
/// translations in metres and local rotations. Y up, Z forward, X to the body's left, floor at y = 0.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipSkeleton {
    pub names: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub bind_t: Vec<Vec3>,
    pub bind_r: Vec<Quat>,
}

impl ClipSkeleton {
    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// World rotations and positions for local rotations and translations.
    pub fn world(&self, rotations: &[Quat], translations: &[Vec3]) -> (Vec<Quat>, Vec<Vec3>) {
        let n = self.len();
        let mut r: Vec<Quat> = Vec::with_capacity(n);
        let mut p: Vec<Vec3> = Vec::with_capacity(n);
        for j in 0..n {
            let (lr, lt) = (rotations[j], translations[j]);
            match self.parents[j] {
                None => {
                    r.push(lr);
                    p.push(lt);
                }
                Some(q) => {
                    r.push((r[q] * lr).normalize());
                    p.push(p[q] + r[q] * lt);
                }
            }
        }
        (r, p)
    }

    /// The bind's world rotations and positions.
    pub fn bind_world(&self) -> (Vec<Quat>, Vec<Vec3>) {
        self.world(&self.bind_r, &self.bind_t)
    }

    fn check(&self) -> Result<(), String> {
        let n = self.names.len();
        if n == 0 || self.parents.len() != n || self.bind_t.len() != n || self.bind_r.len() != n {
            return Err("a clip skeleton needs a parent and a bind transform per joint".into());
        }
        for (j, p) in self.parents.iter().enumerate() {
            if p.is_some_and(|p| p >= j) {
                return Err(format!("joint {} comes before its parent", self.names[j]));
            }
        }
        Ok(())
    }
}

/// A joint's rotation over the clip: one value, or one per frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Track {
    Constant(Quat),
    Frames(Vec<Quat>),
}

/// A joint's translation over the clip, one per frame, in metres.
#[derive(Debug, Clone, PartialEq)]
pub struct Moves {
    pub joint: usize,
    pub frames: Vec<Vec3>,
}

/// A skeletal clip: a frame rate, a skeleton with its bind, per-frame local rotations for the joints that have a
/// track (the others hold their bind rotation), and per-frame local translations for the root and any other joint
/// that moves (the others hold their bind translation). `looping` says the last frame runs on into the first.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub name: String,
    pub fps: f32,
    pub frames: usize,
    pub root_motion: RootMotion,
    pub looping: bool,
    pub skeleton: ClipSkeleton,
    pub rotations: Vec<(usize, Track)>,
    pub translations: Vec<Moves>,
}

/// One sampled pose of a clip: every joint's local rotation and translation.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipPose {
    pub rotations: Vec<Quat>,
    pub translations: Vec<Vec3>,
}

/// How a clip is played when sampled: wrapped round its length (with its root travel carried on cycle after
/// cycle), and with its horizontal root travel removed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Playback {
    pub wrap: bool,
    pub in_place: bool,
}

fn mix(a: Quat, b: Quat, s: f32) -> Quat {
    if s <= 0.0 {
        a
    } else if s >= 1.0 {
        b
    } else {
        a.slerp(b, s).normalize()
    }
}

impl Clip {
    /// Seconds from the first frame to the last, or to the first again for a looping clip.
    pub fn duration(&self) -> f32 {
        if self.frames == 0 || self.fps <= 0.0 {
            return 0.0;
        }
        let spans = if self.looping { self.frames } else { self.frames - 1 };
        spans as f32 / self.fps
    }

    /// The root joint, which carries the clip's travel.
    pub fn root(&self) -> usize {
        self.skeleton.parents.iter().position(|p| p.is_none()).unwrap_or(0)
    }

    /// Checks the counts and indices.
    pub fn check(&self) -> Result<(), String> {
        self.skeleton.check()?;
        if self.frames == 0 || !(self.fps > 0.0 && self.fps.is_finite()) {
            return Err("a clip needs at least one frame and a frame rate".into());
        }
        let n = self.skeleton.len();
        let mut seen = vec![false; n];
        for (j, t) in &self.rotations {
            if *j >= n || std::mem::replace(&mut seen[*j], true) {
                return Err(format!("rotation track for joint {j} is outside the skeleton or repeated"));
            }
            if let Track::Frames(f) = t {
                if f.len() != self.frames {
                    return Err(format!("rotation track for {} has {} frames, the clip {}", self.skeleton.names[*j], f.len(), self.frames));
                }
            }
        }
        let mut seen = vec![false; n];
        for m in &self.translations {
            if m.joint >= n || std::mem::replace(&mut seen[m.joint], true) || m.frames.len() != self.frames {
                return Err(format!("translation track for joint {} does not fit the clip", m.joint));
            }
        }
        Ok(())
    }

    /// The pose at a frame index (clamped).
    pub fn frame(&self, i: usize) -> ClipPose {
        let i = i.min(self.frames.saturating_sub(1));
        let mut rotations = self.skeleton.bind_r.clone();
        let mut translations = self.skeleton.bind_t.clone();
        for (j, t) in &self.rotations {
            rotations[*j] = match t {
                Track::Constant(q) => *q,
                Track::Frames(f) => f[i],
            };
        }
        for m in &self.translations {
            translations[m.joint] = m.frames[i];
        }
        ClipPose { rotations, translations }
    }

    /// The root's horizontal travel over one pass of the clip, from its first frame to the frame after its last
    /// (for a looping clip, which ends where it began, that is from the first frame to the last plus one step);
    /// zero for an in-place clip.
    pub fn travel(&self) -> Vec3 {
        if self.root_motion == RootMotion::InPlace {
            return Vec3::ZERO;
        }
        let root = self.root();
        let Some(m) = self.translations.iter().find(|m| m.joint == root) else { return Vec3::ZERO };
        let (Some(first), Some(last)) = (m.frames.first(), m.frames.last()) else { return Vec3::ZERO };
        let mut d = *last - *first;
        if self.looping && m.frames.len() > 1 {
            d += m.frames[m.frames.len() - 1] - m.frames[m.frames.len() - 2];
        }
        Vec3::new(d.x, 0.0, d.z)
    }

    /// The pose at a time in seconds, interpolated between frames (rotations by slerp, translations linearly).
    /// Outside the clip the time is clamped, or with `wrap` taken round its length, the root's horizontal travel
    /// carried on by one `travel` per cycle; `in_place` removes the root's horizontal travel from the first frame.
    pub fn sample(&self, time: f32, play: Playback) -> ClipPose {
        let n = self.frames;
        let length = self.duration();
        let (t, cycles) = if play.wrap && length > 0.0 {
            let c = (time / length).floor();
            (time - c * length, c)
        } else {
            (time.clamp(0.0, length), 0.0)
        };
        let f = (t * self.fps).max(0.0);
        let i0 = (f.floor() as usize).min(n - 1);
        let wraps = self.looping && i0 == n - 1;
        let i1 = if wraps { 0 } else { (i0 + 1).min(n - 1) };
        let s = f - i0 as f32;
        let a = self.frame(i0);
        let b = self.frame(i1);
        let mut rotations = Vec::with_capacity(a.rotations.len());
        for (qa, qb) in a.rotations.iter().zip(&b.rotations) {
            rotations.push(mix(*qa, *qb, s));
        }
        let root = self.root();
        let mut translations = Vec::with_capacity(a.translations.len());
        for (j, (ta, tb)) in a.translations.iter().zip(&b.translations).enumerate() {
            let mut tb = *tb;
            if wraps && j == root {
                tb += self.travel();
            }
            translations.push(ta.lerp(tb, s));
        }
        if cycles != 0.0 {
            translations[root] += self.travel() * cycles;
        }
        if play.in_place {
            let start = self.frame(0).translations[root];
            translations[root].x = start.x;
            translations[root].z = start.z;
        }
        ClipPose { rotations, translations }
    }

    /// The clip as F3CLIP bytes (format 1): rotations packed into 48 bits each, translations as 16-bit steps
    /// over each track's own range.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        self.check()?;
        let n = self.skeleton.len();
        if n > u16::MAX as usize || self.frames > u32::MAX as usize {
            return Err("the clip is too large for its format".into());
        }
        let mut w = Writer::new(MAGIC, FORMAT);
        w.str(&self.name)?;
        w.f32(self.fps);
        w.u32(self.frames as u32);
        w.u8(self.root_motion.code());
        w.u8(u8::from(self.looping));
        w.u16(n as u16);
        for j in 0..n {
            w.str(&self.skeleton.names[j])?;
            w.i16(self.skeleton.parents[j].map_or(-1, |p| p as i16));
            w.vec3(self.skeleton.bind_t[j]);
            w.quat(self.skeleton.bind_r[j]);
        }
        w.u16(self.rotations.len() as u16);
        for (j, t) in &self.rotations {
            w.u16(*j as u16);
            match t {
                Track::Constant(q) => {
                    w.u8(0);
                    w.packed(*q);
                }
                Track::Frames(f) => {
                    w.u8(1);
                    for q in f {
                        w.packed(*q);
                    }
                }
            }
        }
        w.u16(self.translations.len() as u16);
        for m in &self.translations {
            w.u16(m.joint as u16);
            let lo = m.frames.iter().fold(Vec3::splat(f32::INFINITY), |a, b| a.min(*b));
            let hi = m.frames.iter().fold(Vec3::splat(f32::NEG_INFINITY), |a, b| a.max(*b));
            let step = ((hi - lo) / 65535.0).max(Vec3::splat(1e-9));
            w.vec3(lo);
            w.vec3(step);
            for v in &m.frames {
                let q = ((*v - lo) / step + Vec3::splat(0.5)).floor().clamp(Vec3::ZERO, Vec3::splat(65535.0));
                for x in q.to_array() {
                    w.u16(x as u16);
                }
            }
        }
        Ok(w.out)
    }

    /// Reads F3CLIP bytes; every count and index is checked, and a newer format is refused.
    pub fn from_bytes(data: &[u8]) -> Result<Clip, String> {
        let (mut r, _) = Reader::open(data, MAGIC, FORMAT, "F3CLIP")?;
        let name = r.str()?;
        let fps = r.f32()?;
        let frames = r.u32()? as usize;
        let root_motion = RootMotion::from_code(r.u8()?).ok_or("unknown root motion")?;
        let looping = r.u8()? != 0;
        let n = r.u16()? as usize;
        let mut skeleton = ClipSkeleton { names: Vec::with_capacity(n), parents: Vec::with_capacity(n), bind_t: Vec::with_capacity(n), bind_r: Vec::with_capacity(n) };
        for _ in 0..n {
            skeleton.names.push(r.str()?);
            let p = r.i16()?;
            skeleton.parents.push(if p < 0 { None } else { Some(p as usize) });
            skeleton.bind_t.push(r.vec3()?);
            skeleton.bind_r.push(r.quat()?);
        }
        let count = r.u16()? as usize;
        let mut rotations = Vec::with_capacity(count);
        for _ in 0..count {
            let j = r.u16()? as usize;
            let t = match r.u8()? {
                0 => Track::Constant(r.packed()?),
                1 => {
                    let mut f = Vec::with_capacity(frames.min(1 << 20));
                    for _ in 0..frames {
                        f.push(r.packed()?);
                    }
                    Track::Frames(f)
                }
                k => return Err(format!("unknown rotation track kind {k}")),
            };
            rotations.push((j, t));
        }
        let count = r.u16()? as usize;
        let mut translations = Vec::with_capacity(count);
        for _ in 0..count {
            let joint = r.u16()? as usize;
            let lo = r.vec3()?;
            let step = r.vec3()?;
            let mut f = Vec::with_capacity(frames.min(1 << 20));
            for _ in 0..frames {
                let q = Vec3::new(r.u16()? as f32, r.u16()? as f32, r.u16()? as f32);
                f.push(lo + q * step);
            }
            translations.push(Moves { joint, frames: f });
        }
        r.end()?;
        let clip = Clip { name, fps, frames, root_motion, looping, skeleton, rotations, translations };
        clip.check()?;
        Ok(clip)
    }

    /// Builds a clip from sampled local poses on a skeleton, keeping a rotation track only for joints that move
    /// (more than `still` radians from their bind in some frame) and a translation track for the root and any
    /// joint whose translation leaves its bind by more than 5 micrometres.
    pub fn from_poses(name: &str, fps: f32, root_motion: RootMotion, looping: bool, skeleton: ClipSkeleton, poses: &[ClipPose], still: f32) -> Result<Clip, String> {
        let frames = poses.len();
        let n = skeleton.len();
        let root = skeleton.parents.iter().position(|p| p.is_none()).unwrap_or(0);
        let mut rotations = Vec::new();
        let mut translations = Vec::new();
        for j in 0..n {
            let q: Vec<Quat> = poses.iter().map(|p| p.rotations[j]).collect();
            let bind = skeleton.bind_r[j];
            let moves = q.iter().any(|x| x.angle_between(bind) > still);
            if moves {
                let first = q[0];
                if q.iter().all(|x| x.angle_between(first) <= still) {
                    rotations.push((j, Track::Constant(first)));
                } else {
                    rotations.push((j, Track::Frames(q)));
                }
            }
            let t: Vec<Vec3> = poses.iter().map(|p| p.translations[j]).collect();
            if j == root || t.iter().any(|x| (*x - skeleton.bind_t[j]).abs().max_element() > 5e-6) {
                translations.push(Moves { joint: j, frames: t });
            }
        }
        let clip = Clip { name: name.to_string(), fps, frames, root_motion, looping, skeleton, rotations, translations };
        clip.check()?;
        Ok(clip)
    }
}
