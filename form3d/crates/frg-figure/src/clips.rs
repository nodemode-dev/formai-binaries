use serde_json::Value;

use crate::build::Scene;
use crate::gltf::{index, rows, text, Doc};
use crate::{Channel, Ease, FigClip, FigMorphTrack, FigTrack, Figure};

pub(crate) fn read(doc: &mut Doc, scene: &Scene, figure: &mut Figure) -> Result<(), String> {
    let mut skipped = false;
    for i in 0..rows(&doc.json, "animations").len() {
        let a: Value = doc.at("animations", i).clone();
        let mut clip = FigClip { name: text(&a["name"]), extras: a["extras"].clone(), ..FigClip::default() };
        if clip.name.is_empty() {
            clip.name = format!("Clip {}", i + 1);
        }
        for c in rows(&a, "channels") {
            let Some(node) = index(&c["target"]["node"]) else { continue };
            let s = &a["samplers"][index(&c["sampler"]).unwrap_or(usize::MAX)];
            let (Some(input), Some(output)) = (index(&s["input"]), index(&s["output"])) else { continue };
            let ease = match s["interpolation"].as_str() {
                Some("STEP") => Ease::Step,
                Some("CUBICSPLINE") => Ease::Cubic,
                _ => Ease::Linear,
            };
            let each = if ease == Ease::Cubic { 3 } else { 1 };
            let times = doc.floats(input, 1)?;
            if times.is_empty() || times.iter().any(|t| !t.is_finite()) || times.windows(2).any(|w| w[1] < w[0]) {
                skipped = true;
                continue;
            }
            let path = c["target"]["path"].as_str().unwrap_or_default();
            if path == "weights" {
                let meshes = scene.meshes_of_node.get(node).cloned().unwrap_or_default();
                let targets = meshes.iter().map(|m| figure.meshes[*m].morphs.len()).max().unwrap_or(0);
                let values = doc.floats(output, 1)?;
                if targets == 0 || values.len() < times.len() * targets * each {
                    skipped = skipped || targets > 0;
                    continue;
                }
                doc.spend(values.len() * 4)?;
                clip.seconds = clip.seconds.max(times[times.len() - 1]);
                clip.morphs.push(FigMorphTrack { meshes, ease, targets, times: times.to_vec(), values: values.iter().map(|v| if v.is_finite() { *v } else { 0.0 }).collect() });
                continue;
            }
            let (channel, parts) = match path {
                "translation" => (Channel::Move, 3),
                "rotation" => (Channel::Turn, 4),
                "scale" => (Channel::Size, 3),
                _ => continue,
            };
            let Some(joint) = scene.joint_of.get(node).copied().flatten() else { continue };
            let raw = doc.floats(output, parts)?;
            if raw.len() < times.len() * parts * each || raw.iter().any(|v| !v.is_finite()) {
                skipped = true;
                continue;
            }
            doc.spend(times.len() * each * 16)?;
            let mut values: Vec<[f32; 4]> = raw.chunks_exact(parts).take(times.len() * each).map(|v| [v[0], v[1], v[2], if parts == 4 { v[3] } else { 0.0 }]).collect();
            scene.track(joint, channel, ease, &mut values);
            clip.seconds = clip.seconds.max(times[times.len() - 1]);
            clip.tracks.push(FigTrack { joint, channel, ease, times: times.to_vec(), values });
        }
        figure.clips.push(clip);
    }
    if skipped {
        figure.note("Some motion in the file is damaged and was left out.");
    }
    Ok(())
}
