use frg_body::{BodyModel, Shape};
use frg_motion::{solved, Clip, Playback};
use frg_pose::Skeleton;
use glam::{Mat4, Quat, Vec3};
use serde_json::json;

use crate::character::Character;
use crate::glb::Gltf;
use crate::rigged::{build, GlbOptions, GENERATOR};

/// A clip as the character's joints' local matrices at sample times (seconds from 0, ascending).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClipFrames {
    pub name: String,
    pub times: Vec<f32>,
    pub locals: Vec<Vec<Mat4>>,
}

/// A frg-motion clip (retargeted onto `skel`, the frg-pose skeleton of the same body, shape and height) sampled at
/// `fps` from its start to its end, each sample evaluated through frg-pose and frg-body so the locals are exactly
/// those that pose the body's `rigged` document (`Evaluated::locals`, the placement in the root's).
pub fn sample_clip(model: &BodyModel, shape: &Shape, skel: &Skeleton, clip: &Clip, fps: f32, play: Playback) -> Result<ClipFrames, String> {
    clip.check()?;
    let fps = if fps > 0.0 && fps.is_finite() { fps } else { clip.fps.max(1.0) };
    let duration = clip.duration();
    let count = ((duration * fps).round() as usize).max(1) + 1;
    let mut out = ClipFrames { name: clip.name.clone(), times: Vec::with_capacity(count), locals: Vec::with_capacity(count) };
    for i in 0..count {
        let t = (i as f32 / fps).min(duration);
        let pose = clip.sample(t, Playback { wrap: false, ..play });
        let s = solved(skel, &pose);
        let posed = frg_pose::evaluate(model, shape, skel, &s, false)?;
        out.times.push(t);
        out.locals.push(posed.body.locals);
    }
    Ok(out)
}

fn varies(values: &[Vec3], rest: Vec3, tolerance: f32) -> bool {
    values.iter().any(|v| (*v - rest).abs().max_element() > tolerance)
}

/// Adds clips to a GLB under construction as animations of the joint nodes: rotation for every joint, translation
/// and scale only where they move off the rest by more than a micrometre (or a millionth of scale), linear.
pub(crate) fn write_clips(g: &mut Gltf, c: &Character, nodes: &[usize], clips: &[ClipFrames]) -> Result<(), String> {
    for clip in clips {
        let frames = clip.times.len();
        if frames == 0 || clip.locals.len() != frames {
            return Err(format!("clip {}: {} times for {} poses", clip.name, frames, clip.locals.len()));
        }
        if clip.times.windows(2).any(|w| w[1].partial_cmp(&w[0]) != Some(std::cmp::Ordering::Greater)) {
            return Err(format!("clip {}: its times do not increase", clip.name));
        }
        if let Some(bad) = clip.locals.iter().find(|l| l.len() != c.joints.len()) {
            return Err(format!("clip {}: a pose of {} joints for a skeleton of {}", clip.name, bad.len(), c.joints.len()));
        }
        let input = g.floats(&clip.times, 1, None, true);
        let mut samplers = Vec::new();
        let mut channels = Vec::new();
        for (j, joint) in c.joints.iter().enumerate() {
            let mut t = Vec::with_capacity(frames);
            let mut r: Vec<Quat> = Vec::with_capacity(frames);
            let mut s = Vec::with_capacity(frames);
            for pose in &clip.locals {
                let (sc, rot, tr) = pose[j].to_scale_rotation_translation();
                let mut q = rot.normalize();
                if let Some(prev) = r.last() {
                    if prev.dot(q) < 0.0 {
                        q = -q;
                    }
                }
                t.push(tr);
                r.push(q);
                s.push(sc);
            }
            let mut add = |g: &mut Gltf, data: Vec<f32>, comps: usize, path: &str| {
                let out = g.floats(&data, comps, None, false);
                samplers.push(json!({ "input": input, "output": out, "interpolation": "LINEAR" }));
                channels.push(json!({ "sampler": samplers.len() - 1, "target": { "node": nodes[j], "path": path } }));
            };
            add(g, r.iter().flat_map(|q| q.to_array()).collect(), 4, "rotation");
            if varies(&t, joint.translation, 1e-6) {
                add(g, t.iter().flat_map(|v| v.to_array()).collect(), 3, "translation");
            }
            if varies(&s, joint.scale, 1e-6) {
                add(g, s.iter().flat_map(|v| v.to_array()).collect(), 3, "scale");
            }
        }
        g.animations.push(json!({ "name": clip.name, "samplers": samplers, "channels": channels }));
    }
    Ok(())
}

/// An animation GLB: the character rigged at its bind (the neutral rest the skin was made in; a pose on the
/// character is ignored) with each clip as a glTF animation of the joints.
pub fn animation(c: &Character, clips: &[ClipFrames], o: &GlbOptions) -> Result<Vec<u8>, String> {
    let mut neutral = c.clone();
    neutral.pose = None;
    let mut g = Gltf::new();
    let nodes = build(&mut g, &neutral, o)?;
    write_clips(&mut g, &neutral, &nodes, clips)?;
    Ok(g.finish(GENERATOR))
}
