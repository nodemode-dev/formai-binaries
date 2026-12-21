use std::collections::BTreeMap;

use glam::{DVec3, Vec3};

use crate::pack::GnmModel;

/// The closed boundary loops of a set of triangles (edges used by one triangle), each in order.
pub fn boundary_loops(triangles: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let mut count: BTreeMap<(u32, u32), i32> = BTreeMap::new();
    for t in triangles {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut next: BTreeMap<u32, u32> = BTreeMap::new();
    for t in triangles {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            if count[&(a.min(b), a.max(b))] == 1 {
                next.insert(a, b);
            }
        }
    }
    let mut loops = Vec::new();
    while let Some((&start, _)) = next.iter().next() {
        let mut lp = vec![start];
        let mut at = next.remove(&start).unwrap_or(start);
        while at != start {
            lp.push(at);
            match next.remove(&at) {
                Some(n) => at = n,
                None => break,
            }
        }
        loops.push(lp);
    }
    loops
}

/// A plane through the centroid of a closed loop with the loop's Newell normal.
pub fn loop_plane(points: &[DVec3]) -> (DVec3, DVec3) {
    let c = points.iter().copied().sum::<DVec3>() / points.len().max(1) as f64;
    let mut n = DVec3::ZERO;
    for (k, p) in points.iter().enumerate() {
        let q = points[(k + 1) % points.len()];
        n += (*p - c).cross(q - c);
    }
    (c, n.normalize_or(DVec3::Y))
}

/// The neck cut of a GNM head: the plane of the skin's open bottom loop, its normal turned toward the head.
/// `positions` must hold one per GNM vertex.
pub fn neck_plane(model: &GnmModel, positions: &[[f32; 3]]) -> Result<(DVec3, DVec3), String> {
    model.covers(positions.len())?;
    let skin = model.group_triangles(&["skin"])?;
    let loops = boundary_loops(&skin);
    let bottom = loops.iter().max_by_key(|l| l.len()).ok_or("the GNM skin has no open boundary")?;
    let points: Vec<DVec3> = bottom.iter().map(|v| Vec3::from(positions[*v as usize]).as_dvec3()).collect();
    let (c, mut n) = loop_plane(&points);
    if n.y < 0.0 {
        n = -n;
    }
    Ok((c, n))
}

pub fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
