use glam::Vec3;

use crate::comp::Comp;
use crate::skel::{seg_point, Skel};
use crate::voxel::Sparse;

fn is_hair(skel: &Skel, j: usize) -> bool {
    skel.lower[j].contains("hair")
}

fn chains(skel: &Skel) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for j in 0..skel.names.len() {
        if !is_hair(skel, j) || skel.parent[j].is_some_and(|p| is_hair(skel, p)) {
            continue;
        }
        let mut chain = vec![j];
        let mut at = j;
        while let Some(next) = (0..skel.names.len()).find(|k| skel.parent[*k] == Some(at) && is_hair(skel, *k)) {
            chain.push(next);
            at = next;
        }
        out.push(chain);
    }
    out
}

pub fn hair_root(skel: &Skel, near: Vec3) -> Option<usize> {
    chains(skel).into_iter().min_by(|a, b| (skel.pos[a[0]] - near).length().total_cmp(&(skel.pos[b[0]] - near).length())).and_then(|c| skel.parent[c[0]])
}

pub fn hair(c: &Comp, skel: &Skel, root: usize) -> Vec<Sparse> {
    let list = chains(skel);
    if list.is_empty() {
        return vec![vec![(root as u16, 1.0)]; c.pos.len()];
    }
    c.pos
        .iter()
        .map(|p| {
            let mut best: Option<(f32, Sparse)> = None;
            for chain in &list {
                let mut joints: Vec<usize> = Vec::new();
                if let Some(parent) = skel.parent[chain[0]] {
                    joints.push(parent);
                }
                joints.extend(chain.iter().copied());
                if joints.len() < 2 {
                    continue;
                }
                let mut near = (f32::INFINITY, 0usize, 0f32);
                for k in 0..joints.len() - 1 {
                    let (d, t) = seg_point(skel.pos[joints[k]], skel.pos[joints[k + 1]], *p);
                    if d < near.0 {
                        near = (d, k, t);
                    }
                }
                let w: Sparse = vec![(joints[near.1] as u16, 1.0 - near.2), (joints[near.1 + 1] as u16, near.2)];
                if best.as_ref().is_none_or(|b| near.0 < b.0) {
                    best = Some((near.0, w));
                }
            }
            best.map_or_else(|| vec![(root as u16, 1.0)], |b| b.1)
        })
        .collect()
}
