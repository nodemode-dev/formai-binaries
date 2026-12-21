use frg_pose::{Library, Limb, Limits, PoseState, Skeleton, StanceRef, Values};
use glam::{Quat, Vec3};

use crate::clip::{Clip, ClipPose, RootMotion};
use crate::ik;
use crate::retarget::clip_skeleton;

/// Settings of the procedural idle: the seed, the length in seconds (rounded to whole frames), the frame rate, an
/// overall amount (1 is our default size of every motion) and the stance it starts from.
#[derive(Debug, Clone, PartialEq)]
pub struct IdleOptions {
    pub seed: u64,
    pub seconds: f32,
    pub fps: f32,
    pub amount: f32,
    pub stance: String,
}

impl Default for IdleOptions {
    fn default() -> Self {
        IdleOptions { seed: 1, seconds: 12.0, fps: 30.0, amount: 1.0, stance: "relaxed".into() }
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

/// A smooth signal in -1 to 1 that repeats exactly over the clip: three sines with whole numbers of cycles in a
/// band, random phases and weights.
struct Wave {
    parts: Vec<(f32, f32, f32)>,
}

impl Wave {
    fn new(rng: &mut Rng, period: f32, slowest_s: f32, fastest_s: f32, parts: usize) -> Wave {
        let lo = (period / slowest_s).round().max(1.0);
        let hi = (period / fastest_s).round().max(lo);
        let mut p: Vec<(f32, f32, f32)> = (0..parts).map(|_| (rng.range(lo, hi + 1.0).floor().min(hi), rng.range(0.0, std::f32::consts::TAU), rng.range(0.4, 1.0))).collect();
        let total: f32 = p.iter().map(|x| x.2).sum();
        for x in p.iter_mut() {
            x.2 /= total;
        }
        Wave { parts: p }
    }

    fn at(&self, phase: f32) -> f32 {
        self.parts.iter().map(|(c, ph, w)| w * (std::f32::consts::TAU * c * phase + ph).sin()).sum()
    }
}

fn turn(skel: &Skeleton, locals: &mut [Quat], j: usize, axis: Vec3, degrees: f32) {
    let up = skel.parents[j].map_or(Quat::IDENTITY, |p| skel.world_rotations(locals)[p]);
    let d = Quat::from_axis_angle(axis, degrees.to_radians());
    locals[j] = (up.inverse() * d * up * locals[j]).normalize();
}

/// A procedural idle generated on the device: the stance solved on the skeleton, then breathing (the spine
/// extending and the clavicles lifting on each breath, 3.6 to 5 s a breath), a slow weight shift (the pelvis
/// swaying sideways and rolling, the spine leaning back over it), the head drifting in yaw and pitch, and the arms
/// swinging slightly with the shift; the feet stay where the stance planted them through the stance pass. Every
/// signal has a whole number of cycles over the clip, so it loops exactly. Seeded, with no clock: the same seed and
/// settings give the same clip.
pub fn idle(skel: &Skeleton, library: &Library, options: &IdleOptions) -> Result<Clip, String> {
    let frames = (options.seconds * options.fps).round().max(8.0) as usize;
    let period = frames as f32 / options.fps;
    let limits = Limits::builtin(skel);
    let state = PoseState { stance: Some(StanceRef { name: options.stance.clone(), amount: 1.0, offset: Values::default(), mirrored: false }), ..PoseState::default() };
    let base = state.solve(skel, library, &limits)?;
    let lift = base.root + base.placement;
    let feet: Vec<(Limb, Vec3)> = [Limb::LegLeft, Limb::LegRight].into_iter().filter_map(|l| skel.chain(l).map(|c| (l, base.world[c[2]].p - base.placement))).collect();
    let mut rng = Rng(options.seed ^ 0x6d6f_7469_6f6e);
    let breaths = (period / rng.range(3.6, 5.0)).round().max(1.0);
    let breath_phase = rng.range(0.0, std::f32::consts::TAU);
    let sway = Wave::new(&mut rng, period, 14.0, 6.0, 2);
    let yaw = Wave::new(&mut rng, period, 9.0, 3.0, 3);
    let pitch = Wave::new(&mut rng, period, 8.0, 2.5, 3);
    let arms = Wave::new(&mut rng, period, 10.0, 4.0, 2);
    let a = options.amount;
    let spine = skel.role_all("spine").to_vec();
    let pelvis = skel.role("pelvis");
    let mut poses = Vec::with_capacity(frames);
    let out = clip_skeleton(skel);
    let roots = skel.roots();
    for f in 0..frames {
        let phase = f as f32 / frames as f32;
        let mut locals = base.locals.clone();
        let mut root = base.root;
        let b = (std::f32::consts::TAU * breaths * phase + breath_phase).sin();
        let s = sway.at(phase);
        if let Some(p) = pelvis {
            turn(skel, &mut locals, p, Vec3::Z, -2.0 * s * a);
        }
        root.x += 0.014 * s * a;
        let share = 1.0 / spine.len().max(1) as f32;
        for &j in &spine {
            turn(skel, &mut locals, j, Vec3::X, -1.4 * b * a * share);
            turn(skel, &mut locals, j, Vec3::Z, 2.6 * s * a * share);
        }
        for (role, side) in [("clavicle_l", 1.0), ("clavicle_r", -1.0)] {
            if let Some(j) = skel.role(role) {
                turn(skel, &mut locals, j, Vec3::Z, side * 0.8 * (b * 0.5 + 0.5) * a);
            }
        }
        for (role, side) in [("upperarm_l", 1.0), ("upperarm_r", -1.0)] {
            if let Some(j) = skel.role(role) {
                turn(skel, &mut locals, j, Vec3::X, -1.5 * (arms.at(phase) + 0.4 * side * s) * a);
            }
        }
        if let Some(h) = skel.role("head") {
            turn(skel, &mut locals, h, Vec3::Y, 3.0 * yaw.at(phase) * a);
            turn(skel, &mut locals, h, Vec3::X, 1.8 * pitch.at(phase) * a);
        }
        ik::stance(skel, &mut locals, &mut root, &feet);
        limits.follow(skel, &mut locals);
        let mut translations = out.bind_t.clone();
        for r in &roots {
            translations[*r] += root + (lift - base.root);
        }
        poses.push(ClipPose { rotations: locals, translations });
    }
    let mut clip = Clip::from_poses("idle", options.fps, RootMotion::InPlace, true, out, &poses, 2e-5)?;
    clip.looping = true;
    Ok(clip)
}
