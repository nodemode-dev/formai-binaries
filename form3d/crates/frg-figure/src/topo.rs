use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
pub(crate) struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(23) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

pub(crate) type QuickMap<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

pub(crate) struct Weld {
    pub of: Vec<u32>,
    pub count: usize,
}

pub(crate) fn key(p: &[f32; 3]) -> [u32; 3] {
    p.map(|v| (v + 0.0).to_bits())
}

pub(crate) fn weld(positions: &[[f32; 3]]) -> Weld {
    let mut map: QuickMap<[u32; 3], u32> = QuickMap::with_capacity_and_hasher(positions.len(), Default::default());
    let of: Vec<u32> = positions
        .iter()
        .map(|p| {
            let n = map.len() as u32;
            *map.entry(key(p)).or_insert(n)
        })
        .collect();
    Weld { count: map.len(), of }
}

pub(crate) struct Groups(Vec<u32>);

impl Groups {
    pub fn new(n: usize) -> Groups {
        Groups((0..n as u32).collect())
    }

    pub fn find(&mut self, mut a: u32) -> u32 {
        while self.0[a as usize] != a {
            self.0[a as usize] = self.0[self.0[a as usize] as usize];
            a = self.0[a as usize];
        }
        a
    }

    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b) as usize] = a.min(b);
        }
    }
}

pub(crate) struct Edge {
    pub a: u32,
    pub b: u32,
    pub tri: u32,
}

pub(crate) struct Shell {
    pub weld: Weld,
    pub open: Vec<Edge>,
    pub crowded: Vec<Edge>,
    pub turned: Vec<Edge>,
    pub piece: Vec<u32>,
    pub pieces: usize,
    pub thin: Vec<u32>,
    pub twins: Vec<u32>,
}

pub(crate) fn shell(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Shell {
    let weld = weld(positions);
    let mut thin = Vec::new();
    let mut edges: Vec<(u64, u32, bool)> = Vec::with_capacity(triangles.len() * 3);
    let mut groups = Groups::new(weld.count);
    let mut faces: Vec<([u32; 3], bool, u32)> = Vec::with_capacity(triangles.len());
    for (i, t) in triangles.iter().enumerate() {
        let w = t.map(|v| weld.of[v as usize]);
        if w[0] == w[1] || w[1] == w[2] || w[0] == w[2] {
            thin.push(i as u32);
            continue;
        }
        let mut sorted = w;
        sorted.sort_unstable();
        let first = if w[0] == sorted[0] { 0 } else if w[1] == sorted[0] { 1 } else { 2 };
        faces.push((sorted, w[(first + 1) % 3] == sorted[1], i as u32));
        groups.join(w[0], w[1]);
        groups.join(w[1], w[2]);
        for k in 0..3 {
            let (a, b) = (w[k], w[(k + 1) % 3]);
            edges.push((((a.min(b) as u64) << 32) | a.max(b) as u64, i as u32, a < b));
        }
    }
    faces.sort_unstable();
    let twins: Vec<u32> = faces.windows(2).filter(|w| (w[0].0, w[0].1) == (w[1].0, w[1].1)).map(|w| w[1].2).collect();
    edges.sort_unstable();
    let (mut open, mut crowded, mut turned) = (Vec::new(), Vec::new(), Vec::new());
    let mut i = 0;
    while i < edges.len() {
        let mut j = i + 1;
        while j < edges.len() && edges[j].0 == edges[i].0 {
            j += 1;
        }
        let e = Edge { a: (edges[i].0 >> 32) as u32, b: edges[i].0 as u32, tri: edges[i].1 };
        match j - i {
            1 => open.push(e),
            2 if edges[i].2 == edges[i + 1].2 => turned.push(e),
            2 => {}
            _ => crowded.push(e),
        }
        i = j;
    }
    let mut number: QuickMap<u32, u32> = QuickMap::default();
    let mut piece = vec![u32::MAX; triangles.len()];
    for (i, t) in triangles.iter().enumerate() {
        let g = groups.find(weld.of[t[0] as usize]);
        let w = t.map(|v| weld.of[v as usize]);
        if w[0] == w[1] || w[1] == w[2] || w[0] == w[2] {
            continue;
        }
        let n = number.len() as u32;
        piece[i] = *number.entry(g).or_insert(n);
    }
    Shell { weld, open, crowded, turned, pieces: number.len(), piece, thin, twins }
}

pub(crate) fn loops(edges: &[Edge]) -> Vec<Vec<usize>> {
    let mut at: QuickMap<u32, u32> = QuickMap::default();
    for e in edges {
        for v in [e.a, e.b] {
            let n = at.len() as u32;
            at.entry(v).or_insert(n);
        }
    }
    let mut groups = Groups::new(at.len());
    for e in edges {
        groups.join(at[&e.a], at[&e.b]);
    }
    let mut out: QuickMap<u32, Vec<usize>> = QuickMap::default();
    for (i, e) in edges.iter().enumerate() {
        out.entry(groups.find(at[&e.a])).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = out.into_values().collect();
    out.sort_by_key(|l| (std::cmp::Reverse(l.len()), l[0]));
    out
}
