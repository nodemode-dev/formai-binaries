use std::collections::BTreeSet;

use frg_core::{Document, MorphTrack, Track};
use glam::{Mat4, Quat};

use crate::eval::apply;
use crate::model;
use crate::skel::Skel;

pub struct Baked {
    pub keys: usize,
    pub joints: Vec<String>,
    pub morph_tracks: usize,
}

pub fn bake(doc: &mut Document, clip: usize) -> Result<Baked, String> {
    let skel = Skel::new(doc).ok_or("the model has no skeleton")?;
    let source = doc.clips.get(clip).ok_or_else(|| format!("there is no clip {clip}"))?.clone();
    let cfg = model::load(doc);
    if cfg.drivers.is_empty() {
        return Err("there are no drivers to bake".into());
    }
    let mut driven: BTreeSet<usize> = BTreeSet::new();
    let mut moved: BTreeSet<usize> = BTreeSet::new();
    for d in &cfg.drivers {
        if let Some(j) = d.target.joint.as_deref().and_then(|n| skel.find(n)) {
            driven.insert(j);
        }
        if let Some(m) = d.target.morph.as_ref() {
            moved.insert(m.mesh);
        }
    }
    let fps = if source.fps > 0.0 { source.fps } else { 30.0 };
    let keys = ((source.duration * fps).ceil() as usize).max(1) + 1;
    let times: Vec<f32> = (0..keys).map(|i| (i as f32 / fps).min(source.duration.max(0.0))).collect();
    let mut tracks: Vec<Track> = driven.iter().map(|j| Track { joint: skel.names[*j].clone(), ..Track::default() }).collect();
    let mut morphs: Vec<MorphTrack> = moved.iter().map(|m| MorphTrack { mesh: *m, ..MorphTrack::default() }).collect();
    let sampled: Vec<Option<&Track>> = skel.names.iter().map(|n| source.tracks.iter().find(|t| t.joint == *n)).collect();
    for &t in &times {
        let mut locals: Vec<Mat4> = skel.rest.clone();
        for (j, track) in sampled.iter().enumerate() {
            let Some((q, tr)) = track.and_then(|tk| frg_anim::sample(tk, t)) else { continue };
            let (s, _, rt) = skel.rest[j].to_scale_rotation_translation();
            locals[j] = Mat4::from_scale_rotation_translation(s, q, tr.unwrap_or(rt));
        }
        let weights = apply(doc, &mut locals);
        for (k, j) in driven.iter().enumerate() {
            let (_, r, tr) = locals[*j].to_scale_rotation_translation();
            let tk = &mut tracks[k];
            let r = match tk.rotations.last() {
                Some(prev) if Quat::from_array(*prev).dot(r) < 0.0 => -r,
                _ => r,
            };
            tk.times.push(t);
            tk.rotations.push(r.to_array());
            tk.translations.push(tr.to_array());
        }
        for mt in morphs.iter_mut() {
            mt.times.push(t);
            mt.weights.push(weights[mt.mesh].clone());
        }
    }
    let joints: Vec<String> = tracks.iter().map(|t| t.joint.clone()).collect();
    let clip_ref = &mut doc.clips[clip];
    clip_ref.tracks.retain(|t| !joints.contains(&t.joint));
    clip_ref.tracks.extend(tracks);
    clip_ref.morphs.retain(|m| !moved.contains(&m.mesh));
    let morph_tracks = morphs.len();
    clip_ref.morphs.extend(morphs);
    if clip_ref.fps <= 0.0 {
        clip_ref.fps = fps;
    }
    doc.dirty = true;
    Ok(Baked { keys, joints, morph_tracks })
}
