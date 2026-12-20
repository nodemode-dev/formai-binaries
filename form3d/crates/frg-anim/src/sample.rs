use frg_core::{Clip, Document, ScaleTrack, Track};
use glam::{Mat4, Quat, Vec3};

use crate::target::Target;

pub fn sample(track: &Track, t: f32) -> Option<(Quat, Option<Vec3>)> {
    let n = track.times.len().min(track.rotations.len());
    if n == 0 {
        return None;
    }
    let at = |i: usize| (Quat::from_array(track.rotations[i]), track.translations.get(i).map(|v| Vec3::from(*v)));
    if t <= track.times[0] || n == 1 {
        return Some(at(0));
    }
    if t >= track.times[n - 1] {
        return Some(at(n - 1));
    }
    let hi = track.times[..n].partition_point(|x| *x <= t).clamp(1, n - 1);
    let lo = hi - 1;
    let span = track.times[hi] - track.times[lo];
    let s = if span > 1e-9 { (t - track.times[lo]) / span } else { 0.0 };
    let (qa, ta) = at(lo);
    let (qb, tb) = at(hi);
    let qb = if qa.dot(qb) < 0.0 { -qb } else { qb };
    let q = qa.slerp(qb, s).normalize();
    let tr = match (ta, tb) {
        (Some(a), Some(b)) => Some(a.lerp(b, s)),
        _ => None,
    };
    Some((q, tr))
}

pub fn sample_scale(track: &ScaleTrack, t: f32) -> Option<Vec3> {
    let n = track.times.len().min(track.scales.len());
    if n == 0 {
        return None;
    }
    if t <= track.times[0] || n == 1 {
        return Some(Vec3::from(track.scales[0]));
    }
    if t >= track.times[n - 1] {
        return Some(Vec3::from(track.scales[n - 1]));
    }
    let hi = track.times[..n].partition_point(|x| *x <= t).clamp(1, n - 1);
    let lo = hi - 1;
    let span = track.times[hi] - track.times[lo];
    let s = if span > 1e-9 { (t - track.times[lo]) / span } else { 0.0 };
    Some(Vec3::from(track.scales[lo]).lerp(Vec3::from(track.scales[hi]), s))
}

pub fn world_at(doc: &Document, clip: Option<&Clip>, t: f32) -> Result<Vec<Mat4>, String> {
    let target = Target::new(doc)?;
    let n = doc.nodes.len();
    let mut by_node: Vec<Option<(Quat, Option<Vec3>)>> = vec![None; n];
    let mut by_scale: Vec<Option<Vec3>> = vec![None; n];
    if let Some(clip) = clip {
        for track in &clip.tracks {
            if let Some(j) = target.names.iter().position(|x| *x == track.joint) {
                by_node[target.node_of[j]] = sample(track, t);
            }
        }
        for track in &clip.scales {
            if let Some(j) = target.names.iter().position(|x| *x == track.joint) {
                by_scale[target.node_of[j]] = sample_scale(track, t);
            }
        }
    }
    let mut wm = vec![Mat4::IDENTITY; n];
    for &i in &target.order {
        let pm = target.parent[i].map(|p| wm[p]).unwrap_or(Mat4::IDENTITY);
        let (q, tr) = by_node[i].unwrap_or((target.rest_q[i], None));
        wm[i] = pm * Mat4::from_scale_rotation_translation(by_scale[i].unwrap_or(target.rest_s[i]), q, tr.unwrap_or(target.rest_t[i]));
    }
    Ok(wm)
}

pub fn joint_positions(doc: &Document, clip: Option<&Clip>, t: f32) -> Result<Vec<[f32; 3]>, String> {
    let target = Target::new(doc)?;
    let wm = world_at(doc, clip, t)?;
    Ok(target.node_of.iter().map(|n| wm[*n].w_axis.truncate().to_array()).collect())
}
