use std::collections::HashMap;

use frg_core::Mesh;

pub(crate) fn edges(mesh: &Mesh) -> Vec<Vec<u32>> {
    let n = mesh.positions.len();
    let mut out: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in mesh.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a != b && (a as usize) < n && (b as usize) < n {
                out[a as usize].push(b);
                out[b as usize].push(a);
            }
        }
    }
    for list in out.iter_mut() {
        list.sort_unstable();
        list.dedup();
    }
    out
}

pub(crate) struct Welded {
    pub wid: Vec<u32>,
    pub members: Vec<Vec<u32>>,
    pub nbr: Vec<Vec<u32>>,
}

pub(crate) fn welded(mesh: &Mesh) -> Welded {
    let n = mesh.positions.len();
    let (lo, _, diag) = crate::diagonal(&mesh.positions);
    let q = (diag * 1e-5).max(1e-9);
    let mut ids: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut wid = vec![0u32; n];
    let mut members: Vec<Vec<u32>> = Vec::new();
    for (v, p) in mesh.positions.iter().enumerate() {
        let key = (((p[0] - lo.x) / q).round() as i64, ((p[1] - lo.y) / q).round() as i64, ((p[2] - lo.z) / q).round() as i64);
        let id = *ids.entry(key).or_insert_with(|| {
            members.push(Vec::new());
            (members.len() - 1) as u32
        });
        wid[v] = id;
        members[id as usize].push(v as u32);
    }
    let mut nbr: Vec<Vec<u32>> = vec![Vec::new(); members.len()];
    for t in mesh.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
            if a >= n || b >= n {
                continue;
            }
            let (ga, gb) = (wid[a], wid[b]);
            if ga != gb {
                nbr[ga as usize].push(gb);
                nbr[gb as usize].push(ga);
            }
        }
    }
    for list in nbr.iter_mut() {
        list.sort_unstable();
        list.dedup();
    }
    Welded { wid, members, nbr }
}
