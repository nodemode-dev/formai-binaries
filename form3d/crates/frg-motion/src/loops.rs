use glam::Vec3;

use crate::clip::{Clip, ClipPose};

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Makes a clip loop: the first `window` frames are taken off the front and crossfaded into the end, so the last
/// frame runs on into the new first one. Rotations are blended by slerp on a smoothstep weight; the root's
/// horizontal travel is blended as per-frame velocity and integrated again, so a walk keeps advancing instead of
/// sliding back to where it began; the root's height and every other translation are blended as positions.
pub fn crossfade(clip: &Clip, window: usize) -> Result<Clip, String> {
    let n = clip.frames;
    if window == 0 || n < 2 * window + 2 {
        return Err(format!("a {window}-frame crossfade needs at least {} frames; the clip has {n}", 2 * window + 2));
    }
    let m = n - window;
    let src: Vec<ClipPose> = (0..n).map(|i| clip.frame(i)).collect();
    let root = clip.root();
    let flat = Vec3::new(1.0, 0.0, 1.0);
    let step = |i: usize| (src[(i + 1).min(n - 1)].translations[root] - src[i].translations[root]) * flat;
    let mut poses: Vec<ClipPose> = Vec::with_capacity(m);
    let mut at = src[window].translations[root] * flat;
    for j in 0..m {
        let i = j + window;
        let (pose, velocity) = if j + window >= m {
            let k = j + window - m;
            let s = smooth((k + 1) as f32 / window as f32);
            let (a, b) = (&src[i], &src[k]);
            let rotations = a.rotations.iter().zip(&b.rotations).map(|(x, y)| x.slerp(*y, s).normalize()).collect();
            let translations = a.translations.iter().zip(&b.translations).map(|(x, y)| x.lerp(*y, s)).collect();
            let v = if i + 1 < n { step(i) } else { step(k) };
            (ClipPose { rotations, translations }, v.lerp(step(k), s))
        } else {
            (src[i].clone(), step(i))
        };
        let mut pose = pose;
        let y = pose.translations[root].y;
        pose.translations[root] = at + Vec3::new(0.0, y, 0.0);
        at += velocity;
        poses.push(pose);
    }
    let mut out = Clip::from_poses(&clip.name, clip.fps, clip.root_motion, true, clip.skeleton.clone(), &poses, 2e-5)?;
    out.looping = true;
    Ok(out)
}
