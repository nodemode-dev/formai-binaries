use std::collections::HashMap;

use glam::Vec3;

pub struct Islands {
    pub of_tri: Vec<u32>,
    pub of_vertex: Vec<u32>,
    pub count: usize,
    pub mirrored: Vec<bool>,
    pub overlapped: Vec<bool>,
}

fn find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        parent[x as usize] = parent[parent[x as usize] as usize];
        x = parent[x as usize];
    }
    x
}

pub fn islands(pos: &[Vec3], uvs: &[[f32; 2]], tris: &[[u32; 3]], diag: f32) -> Islands {
    let q = (diag * 1e-5).max(1e-9);
    let mut canon: HashMap<([i64; 3], [i32; 2]), u32> = HashMap::with_capacity(pos.len());
    let mut key_of = vec![0u32; pos.len()];
    for (i, p) in pos.iter().enumerate() {
        let k = ([(p.x / q).round() as i64, (p.y / q).round() as i64, (p.z / q).round() as i64], [(uvs[i][0] * 1e5).round() as i32, (uvs[i][1] * 1e5).round() as i32]);
        let next = canon.len() as u32;
        key_of[i] = *canon.entry(k).or_insert(next);
    }
    let mut parent: Vec<u32> = (0..canon.len() as u32).collect();
    for t in tris {
        let a = find(&mut parent, key_of[t[0] as usize]);
        for k in 1..3 {
            let b = find(&mut parent, key_of[t[k] as usize]);
            if a != b {
                parent[b as usize] = a;
            }
        }
    }
    let mut label: HashMap<u32, u32> = HashMap::new();
    let mut of_tri = Vec::with_capacity(tris.len());
    for t in tris {
        let r = find(&mut parent, key_of[t[0] as usize]);
        let next = label.len() as u32;
        of_tri.push(*label.entry(r).or_insert(next));
    }
    let count = label.len();
    let mut of_vertex = vec![u32::MAX; pos.len()];
    for (ti, t) in tris.iter().enumerate() {
        for v in t {
            if of_vertex[*v as usize] == u32::MAX {
                of_vertex[*v as usize] = of_tri[ti];
            }
        }
    }
    let mut hand = vec![[0usize; 2]; count];
    let mut lo = vec![[f32::INFINITY; 2]; count];
    let mut hi = vec![[f32::NEG_INFINITY; 2]; count];
    for (ti, t) in tris.iter().enumerate() {
        let i = of_tri[ti] as usize;
        let (a, b, c) = (uvs[t[0] as usize], uvs[t[1] as usize], uvs[t[2] as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() > 1e-14 {
            hand[i][usize::from(area < 0.0)] += 1;
        }
        for p in [a, b, c] {
            for k in 0..2 {
                lo[i][k] = lo[i][k].min(p[k]);
                hi[i][k] = hi[i][k].max(p[k]);
            }
        }
    }
    let majority: Vec<usize> = hand.iter().map(|h| usize::from(h[1] > h[0])).collect();
    let mut mirrored: Vec<bool> = hand.iter().map(|h| h[0].min(h[1]) as f32 > 0.05 * (h[0] + h[1]).max(1) as f32).collect();
    let mut overlapped = vec![false; count];
    if count <= 4000 {
        let size = |i: usize| (hi[i][0] - lo[i][0]).max(0.0) * (hi[i][1] - lo[i][1]).max(0.0);
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|a, b| lo[*a][0].total_cmp(&lo[*b][0]));
        for (n, &i) in order.iter().enumerate() {
            for &j in &order[n + 1..] {
                if lo[j][0] >= hi[i][0] {
                    break;
                }
                let w = hi[i][0].min(hi[j][0]) - lo[i][0].max(lo[j][0]);
                let h = hi[i][1].min(hi[j][1]) - lo[i][1].max(lo[j][1]);
                if w <= 0.0 || h <= 0.0 {
                    continue;
                }
                if w * h > 0.5 * size(i).min(size(j)) {
                    overlapped[i] = true;
                    overlapped[j] = true;
                    if majority[i] != majority[j] {
                        mirrored[i] = true;
                        mirrored[j] = true;
                    }
                }
            }
        }
    }
    Islands { of_tri, of_vertex, count, mirrored, overlapped }
}
