use std::collections::BTreeMap;

use glam::Vec3;

/// Fairs a displacement field over the welded edges of a mesh: each pass moves every masked vertex's displacement
/// towards the hinge-weighted mean of its neighbours' by `strength` times its mask, where an edge's hinge weight
/// falls with the angle between its two faces on the rest mesh ((1 + cos)/2 squared), so creases (lids, lips,
/// nostrils) smooth along themselves and not across. Vertices with a zero mask hold their displacement. Only the
/// layer's displacement is smoothed, never posed positions.
pub fn fair(rest: &[Vec3], triangles: &[[u32; 3]], field: &mut [Vec3], mask: &[f32], iterations: usize, strength: f32) {
    let normal = |t: &[u32; 3]| (rest[t[1] as usize] - rest[t[0] as usize]).cross(rest[t[2] as usize] - rest[t[0] as usize]).normalize_or_zero();
    let mut faces: BTreeMap<(u32, u32), Vec<Vec3>> = BTreeMap::new();
    for t in triangles {
        let active = t.iter().any(|v| mask.get(*v as usize).copied().unwrap_or(0.0) > 0.0);
        if !active {
            continue;
        }
        let n = normal(t);
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            faces.entry((a.min(b), a.max(b))).or_default().push(n);
        }
    }
    let mut links: BTreeMap<u32, Vec<(u32, f32)>> = BTreeMap::new();
    for ((a, b), ns) in &faces {
        let w = if ns.len() == 2 {
            let c = 0.5 * (1.0 + ns[0].dot(ns[1]));
            c * c
        } else {
            1.0
        };
        links.entry(*a).or_default().push((*b, w));
        links.entry(*b).or_default().push((*a, w));
    }
    let s = strength.clamp(0.0, 1.0);
    for _ in 0..iterations {
        let before: Vec<(u32, Vec3)> = links
            .iter()
            .filter_map(|(v, list)| {
                let m = mask.get(*v as usize).copied().unwrap_or(0.0);
                let total: f32 = list.iter().map(|x| x.1).sum();
                if m <= 0.0 || total <= 0.0 {
                    return None;
                }
                let mean: Vec3 = list.iter().map(|(u, w)| field[*u as usize] * *w).sum::<Vec3>() / total;
                let d = field[*v as usize];
                Some((*v, d + (mean - d) * s * m.min(1.0)))
            })
            .collect();
        for (v, d) in before {
            field[v as usize] = d;
        }
    }
}
