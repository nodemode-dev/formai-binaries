use std::collections::{HashMap, VecDeque};

use frg_core::{Clip, Document, Track};
use glam::Quat;

use crate::motion::Motion;
use crate::names::{canonical, detect, plain};
use crate::target::Target;

pub struct Retargeted {
    pub clip: Clip,
    pub mapped: usize,
    pub unmapped: Vec<String>,
}

pub fn map_names(target: &[String], source: &[String]) -> Vec<Option<usize>> {
    let tc = detect(target);
    let sc = detect(source);
    let mut by_canon: HashMap<String, usize> = HashMap::new();
    let mut by_plain: HashMap<String, usize> = HashMap::new();
    for (i, name) in target.iter().enumerate() {
        if let Some(c) = canonical(name, tc) {
            by_canon.entry(c).or_insert(i);
        }
        by_plain.entry(plain(name)).or_insert(i);
    }
    let mut used = vec![false; target.len()];
    source
        .iter()
        .map(|name| {
            let hit = canonical(name, sc).and_then(|c| by_canon.get(&c).copied()).or_else(|| by_plain.get(&plain(name)).copied());
            hit.filter(|t| !std::mem::replace(&mut used[*t], true))
        })
        .collect()
}

fn inherits(canon: &str) -> bool {
    canon == "head" || canon == "jaw" || ["Hand", "Toes", "Eye", "Thumb", "Index", "Middle", "Ring", "Little"].iter().any(|k| canon.contains(k))
}

fn is_descendant(motion: &Motion, mut j: usize, of: usize) -> bool {
    while let Some(p) = motion.joints[j].parent {
        if p == of {
            return true;
        }
        j = p;
    }
    false
}

pub fn retarget(doc: &Document, motion: &Motion) -> Result<Retargeted, String> {
    if motion.frames == 0 || motion.joints.is_empty() {
        return Err("the motion has no frames".into());
    }
    let target = Target::new(doc)?;
    let source_names: Vec<String> = motion.joints.iter().map(|j| j.name.clone()).collect();
    let src_to_tgt = map_names(&target.names, &source_names);
    let mut tgt_to_src: Vec<Option<usize>> = vec![None; target.names.len()];
    for (s, t) in src_to_tgt.iter().enumerate() {
        if let Some(t) = t {
            tgt_to_src[*t] = Some(s);
        }
    }
    let mapped = tgt_to_src.iter().flatten().count();
    if mapped == 0 {
        return Err("no joint of the motion matches a joint of the skeleton".into());
    }
    let unmapped: Vec<String> = source_names.iter().zip(&src_to_tgt).filter(|(_, t)| t.is_none()).map(|(n, _)| n.clone()).collect();

    let rest = motion.world(None);
    let src_pos = |s: usize| rest.mat[s].w_axis.truncate();
    let tc = detect(&target.names);
    let cmu = detect(&source_names) == crate::names::Convention::Cmu;

    let mut arc = vec![Quat::IDENTITY; target.names.len()];
    let mut arc_set = vec![false; target.names.len()];
    for &node in &target.order {
        let Some(tj) = target.joint_of[node] else { continue };
        let Some(sj) = tgt_to_src[tj] else { continue };
        let canon = canonical(&target.names[tj], tc).unwrap_or_default();
        let mut value = None;
        if canon == "hips" {
            value = Some(Quat::IDENTITY);
        } else if !inherits(&canon) && !(cmu && canon.ends_with("Foot")) {
            let mut queue: VecDeque<usize> = target.children[node].iter().copied().collect();
            while let Some(c) = queue.pop_front() {
                if let Some(cj) = target.joint_of[c] {
                    if let Some(cs) = tgt_to_src[cj].filter(|cs| is_descendant(motion, *cs, sj)) {
                        let dt = target.joint_pos(cj) - target.joint_pos(tj);
                        let ds = src_pos(cs) - src_pos(sj);
                        if dt.length() > 1e-6 && ds.length() > 1e-6 {
                            value = Some(Quat::from_rotation_arc(dt.normalize(), ds.normalize()));
                        }
                        break;
                    }
                }
                queue.extend(target.children[c].iter().copied());
            }
        }
        if value.is_none() {
            let mut up = target.parent[node];
            while let Some(p) = up {
                if let Some(pj) = target.joint_of[p].filter(|pj| arc_set[*pj]) {
                    value = Some(arc[pj]);
                    break;
                }
                up = target.parent[p];
            }
        }
        arc[tj] = value.unwrap_or(Quat::IDENTITY);
        arc_set[tj] = true;
    }

    let hips_t = (0..target.names.len()).find(|j| canonical(&target.names[*j], tc).as_deref() == Some("hips") && tgt_to_src[*j].is_some());
    let mut ratio = 1.0f32;
    let mut stand_s = None;
    if let Some(ht) = hips_t {
        let hs = tgt_to_src[ht].unwrap_or(0);
        let low_s = src_to_tgt.iter().enumerate().filter(|(_, t)| t.is_some()).map(|(s, _)| src_pos(s).y).fold(f32::INFINITY, f32::min);
        let low_t = tgt_to_src.iter().enumerate().filter(|(_, s)| s.is_some()).map(|(t, _)| target.joint_pos(t).y).fold(f32::INFINITY, f32::min);
        let height_s = src_pos(hs).y - low_s;
        let height_t = target.joint_pos(ht).y - low_t;
        if height_s > 1e-6 && height_t > 1e-6 {
            ratio = height_t / height_s;
        }
        if height_s > 1e-6 && src_pos(hs).y.abs() < 0.25 * height_s {
            stand_s = Some(height_s);
        }
    }

    let fix: Vec<Quat> = (0..target.names.len()).map(|t| tgt_to_src[t].map_or(Quat::IDENTITY, |s| rest.rot[s].inverse())).collect();
    let mut tracks: Vec<Track> = (0..target.names.len())
        .filter(|t| tgt_to_src[*t].is_some())
        .map(|t| Track { joint: target.names[t].clone(), times: Vec::with_capacity(motion.frames), rotations: Vec::with_capacity(motion.frames), translations: Vec::new() })
        .collect();
    let track_of: HashMap<usize, usize> = (0..target.names.len()).filter(|t| tgt_to_src[*t].is_some()).enumerate().map(|(k, t)| (t, k)).collect();
    let fps = if motion.fps > 0.0 { motion.fps } else { 30.0 };
    let hips_rest = hips_t.map(|t| target.joint_pos(t));
    let hips_src_rest = hips_t.and_then(|t| tgt_to_src[t]).map(|s| {
        let p = src_pos(s);
        stand_s.map_or(p, |h| glam::Vec3::new(p.x, h, p.z))
    });

    for f in 0..motion.frames {
        let w = motion.world(Some(f));
        let mut desired: Vec<Option<Quat>> = vec![None; target.names.len()];
        for t in 0..target.names.len() {
            if let Some(s) = tgt_to_src[t] {
                desired[t] = Some(w.rot[s] * fix[t] * arc[t] * target.joint_world_q(t));
            }
        }
        let hips = match (hips_t, hips_rest, hips_src_rest) {
            (Some(ht), Some(pt), Some(ps)) => {
                let s = tgt_to_src[ht].unwrap_or(0);
                let now = w.mat[s].w_axis.truncate();
                Some((ht, pt + (now - ps) * ratio))
            }
            _ => None,
        };
        let solved = target.solve(&desired, hips);
        let time = f as f32 / fps;
        for (t, k) in &track_of {
            let mut q = solved.rot[*t];
            if let Some(prev) = tracks[*k].rotations.last() {
                if Quat::from_array(*prev).dot(q) < 0.0 {
                    q = -q;
                }
            }
            tracks[*k].times.push(time);
            tracks[*k].rotations.push(q.to_array());
            if Some(*t) == hips_t {
                tracks[*k].translations.push(solved.hips.unwrap_or(target.rest_t[target.node_of[*t]]).to_array());
            }
        }
    }
    let duration = (motion.frames.saturating_sub(1)) as f32 / fps;
    let mut scales = Vec::new();
    for (t, mapped) in tgt_to_src.iter().enumerate() {
        let Some(s) = *mapped else { continue };
        let Some(series) = motion.scales.get(s).filter(|v| !v.is_empty()) else { continue };
        let (src_rest, own) = (motion.joints[s].rest_s, target.rest_s[target.node_of[t]]);
        let ratio = |k: usize, v: f32| if src_rest[k].abs() > 1e-9 { own[k] * v / src_rest[k] } else { own[k] };
        scales.push(frg_core::ScaleTrack {
            joint: target.names[t].clone(),
            times: (0..series.len()).map(|f| f as f32 / fps).collect(),
            scales: series.iter().map(|v| [ratio(0, v[0]), ratio(1, v[1]), ratio(2, v[2])]).collect(),
        });
    }
    let clip = Clip { name: motion.name.clone(), source: motion.source.clone(), fps, duration, tracks, scales, ..Clip::default() };
    Ok(Retargeted { mapped: clip.tracks.len(), clip, unmapped })
}
