use std::collections::HashMap;

use frg_core::Mesh;

pub struct Topo {
    pub rep: Vec<u32>,
    pub dups: HashMap<u32, Vec<u32>>,
    pub nbr: Vec<Vec<u32>>,
}

pub fn diagonal(positions: &[[f32; 3]]) -> f32 {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in positions {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    if min[0] > max[0] {
        return 0.0;
    }
    ((max[0] - min[0]).powi(2) + (max[1] - min[1]).powi(2) + (max[2] - min[2]).powi(2)).sqrt()
}

impl Topo {
    pub fn build(mesh: &Mesh) -> Topo {
        let n = mesh.positions.len();
        let q = (diagonal(&mesh.positions) * 1e-5).max(1e-9);
        let mut seen: HashMap<[i64; 3], u32> = HashMap::with_capacity(n);
        let mut rep = vec![0u32; n];
        let mut dups: HashMap<u32, Vec<u32>> = HashMap::new();
        for (i, p) in mesh.positions.iter().enumerate() {
            let key = [(p[0] / q).round() as i64, (p[1] / q).round() as i64, (p[2] / q).round() as i64];
            let r = *seen.entry(key).or_insert(i as u32);
            rep[i] = r;
            if r != i as u32 {
                dups.entry(r).or_insert_with(|| vec![r]).push(i as u32);
            }
        }
        let mut nbr: Vec<Vec<u32>> = vec![Vec::new(); n];
        for tri in mesh.indices.as_chunks::<3>().0 {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                let (ra, rb) = (rep[a as usize], rep[b as usize]);
                if ra != rb {
                    nbr[ra as usize].push(rb);
                    nbr[rb as usize].push(ra);
                }
            }
        }
        for list in nbr.iter_mut() {
            list.sort_unstable();
            list.dedup();
        }
        Topo { rep, dups, nbr }
    }

    pub fn members(&self, v: u32) -> Vec<u32> {
        match self.dups.get(&self.rep[v as usize]) {
            Some(list) => list.clone(),
            None => vec![v],
        }
    }
}
