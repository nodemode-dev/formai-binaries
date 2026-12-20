use std::collections::BTreeMap;

use glam::{Vec2, Vec3};

use crate::tape::Sample;

/// Two unit vectors spanning the plane with normal `n`, so a loop can be read in 2D.
pub fn plane_basis(n: Vec3) -> (Vec3, Vec3) {
    let helper = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
    let u = helper.cross(n).normalize();
    (u, n.cross(u).normalize())
}

/// The closed loops where the plane through `point` with normal `n` crosses the mesh, each as edge samples in
/// walking order. The walk goes triangle to triangle across shared edges, so a loop is one continuous section.
pub fn loops(positions: &[Vec3], triangles: &[[u32; 3]], point: Vec3, n: Vec3) -> Vec<Vec<Sample>> {
    let side = |v: u32| (positions[v as usize] - point).dot(n);
    let mut links: BTreeMap<(u32, u32), Vec<(u32, u32)>> = BTreeMap::new();
    for t in triangles {
        let d = [side(t[0]), side(t[1]), side(t[2])];
        let pos = [d[0] >= 0.0, d[1] >= 0.0, d[2] >= 0.0];
        if pos[0] == pos[1] && pos[1] == pos[2] {
            continue;
        }
        let mut cross = Vec::with_capacity(2);
        for e in 0..3 {
            let (a, b) = (e, (e + 1) % 3);
            if pos[a] != pos[b] {
                cross.push((t[a].min(t[b]), t[a].max(t[b])));
            }
        }
        if cross.len() == 2 && cross[0] != cross[1] {
            links.entry(cross[0]).or_default().push(cross[1]);
            links.entry(cross[1]).or_default().push(cross[0]);
        }
    }
    let mut seen: BTreeMap<(u32, u32), bool> = links.keys().map(|k| (*k, false)).collect();
    let mut out = Vec::new();
    let keys: Vec<(u32, u32)> = links.keys().copied().collect();
    for start in keys {
        if seen[&start] {
            continue;
        }
        let mut chain = vec![start];
        seen.insert(start, true);
        let mut prev = start;
        let mut at = start;
        let closed;
        loop {
            let next = links[&at].iter().copied().find(|k| *k != prev && !seen[k]);
            match next {
                Some(k) => {
                    seen.insert(k, true);
                    chain.push(k);
                    prev = at;
                    at = k;
                }
                None => {
                    closed = chain.len() > 2 && links[&at].contains(&start);
                    break;
                }
            }
        }
        if !closed {
            continue;
        }
        let samples = chain
            .into_iter()
            .map(|(a, b)| {
                let (da, db) = (side(a), side(b));
                let t = if (da - db).abs() > 1e-12 { (da / (da - db)).clamp(0.0, 1.0) } else { 0.5 };
                Sample(vec![(a, 1.0 - t), (b, t)])
            })
            .collect();
        out.push(samples);
    }
    out
}

/// The winding number of `loop2d` around `c`.
pub fn winds(loop2d: &[Vec2], c: Vec2) -> bool {
    let mut w = 0i32;
    for i in 0..loop2d.len() {
        let (a, b) = (loop2d[i] - c, loop2d[(i + 1) % loop2d.len()] - c);
        if a.y <= 0.0 {
            if b.y > 0.0 && a.perp_dot(b) > 0.0 {
                w += 1;
            }
        } else if b.y <= 0.0 && a.perp_dot(b) < 0.0 {
            w -= 1;
        }
    }
    w != 0
}

/// The indices of the convex hull of `points`, counter-clockwise (Andrew's monotone chain).
pub fn hull(points: &[Vec2]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|a, b| points[*a].x.total_cmp(&points[*b].x).then(points[*a].y.total_cmp(&points[*b].y)));
    if order.len() < 3 {
        return order;
    }
    let turn = |o: usize, a: usize, b: usize| (points[a] - points[o]).perp_dot(points[b] - points[o]);
    let mut out: Vec<usize> = Vec::with_capacity(order.len() * 2);
    for pass in 0..2 {
        let floor = out.len();
        let seq: Vec<usize> = if pass == 0 { order.clone() } else { order.iter().rev().copied().collect() };
        for i in seq {
            while out.len() >= floor + 2 && turn(out[out.len() - 2], out[out.len() - 1], i) <= 0.0 {
                out.pop();
            }
            out.push(i);
        }
        out.pop();
    }
    out
}
