use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use glam::Vec3A;

use crate::surface::{closest_on_triangle, weld, Surface};
use crate::Garment;

const WALL: f32 = 0.014;
const TRIM_NEAR: f32 = 0.008;
const TRIM_SIZE: f32 = 0.03;
const JOIN: f32 = 0.004;
const NONE: u32 = u32::MAX;

pub(crate) struct Sheet {
    pub rest: Vec<Vec3A>,
    pub probe: Vec<[u32; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub edges: Vec<[u32; 2]>,
    pub depth: Vec<f32>,
    pub hold: Vec<f32>,
    pub area: Vec<f32>,
}

pub(crate) struct Drawn {
    pub to_weld: Vec<u32>,
    pub first: Vec<u32>,
    pub corners: Vec<[u32; 3]>,
    pub rest: Vec<Vec3A>,
    pub rest_n: Vec<Vec3A>,
    pub bind: Vec<[u32; 3]>,
    pub share: Vec<[f32; 3]>,
    pub tested: Vec<u32>,
    pub riders: Vec<(u32, [u32; 3], [f32; 3])>,
    pub hold: Vec<f32>,
}

struct Parts {
    of: Vec<u32>,
    count: usize,
}

fn parts(n: usize, tris: &[[u32; 3]]) -> Parts {
    let mut up: Vec<u32> = (0..n as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            up[i as usize] = up[up[i as usize] as usize];
            i = up[i as usize];
        }
        i
    }
    for t in tris {
        for k in 1..3 {
            let (a, b) = (root(&mut up, t[0]), root(&mut up, t[k]));
            up[a.max(b) as usize] = a.min(b);
        }
    }
    let mut of = vec![NONE; n];
    let mut count = 0;
    for i in 0..n as u32 {
        let r = root(&mut up, i) as usize;
        if of[r] == NONE {
            of[r] = count;
            count += 1;
        }
        of[i as usize] = of[r];
    }
    Parts { of, count: count as usize }
}

struct Graph {
    at: Vec<u32>,
    to: Vec<(u32, f32)>,
}

impl Graph {
    fn new(n: usize, pairs: &[(u32, u32, f32)]) -> Graph {
        let mut at = vec![0u32; n + 1];
        for &(a, b, _) in pairs {
            at[a as usize + 1] += 1;
            at[b as usize + 1] += 1;
        }
        for i in 0..n {
            at[i + 1] += at[i];
        }
        let mut next = at.clone();
        let mut to = vec![(0, 0.0); pairs.len() * 2];
        for &(a, b, d) in pairs {
            to[next[a as usize] as usize] = (b, d);
            next[a as usize] += 1;
            to[next[b as usize] as usize] = (a, d);
            next[b as usize] += 1;
        }
        Graph { at, to }
    }

    fn of(&self, v: u32) -> &[(u32, f32)] {
        &self.to[self.at[v as usize] as usize..self.at[v as usize + 1] as usize]
    }

    fn flood(&self, seeds: &[(u32, u32)], dist: &mut [f32], owner: &mut [u32]) {
        let mut heap = BinaryHeap::new();
        for &(v, id) in seeds {
            dist[v as usize] = 0.0;
            owner[v as usize] = id;
            heap.push(Reverse((0u32, v)));
        }
        while let Some(Reverse((d, v))) = heap.pop() {
            let d = f32::from_bits(d);
            if d > dist[v as usize] {
                continue;
            }
            for &(w, l) in self.of(v) {
                let nd = d + l;
                if nd < dist[w as usize] {
                    dist[w as usize] = nd;
                    owner[w as usize] = owner[v as usize];
                    heap.push(Reverse((nd.to_bits(), w)));
                }
            }
        }
    }
}

struct Grid {
    cell: f32,
    map: HashMap<[i32; 3], Vec<u32>>,
}

impl Grid {
    fn new(cell: f32) -> Grid {
        Grid { cell, map: HashMap::new() }
    }

    fn key(&self, p: Vec3A) -> [i32; 3] {
        let k = (p / self.cell).floor();
        [k.x as i32, k.y as i32, k.z as i32]
    }

    fn put(&mut self, p: Vec3A, i: u32) {
        let k = self.key(p);
        self.map.entry(k).or_default().push(i);
    }

    fn near(&self, points: &[Vec3A], p: Vec3A, reach: f32) -> Option<(u32, f32)> {
        let k = self.key(p);
        let mut best: Option<(u32, f32)> = None;
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    for &i in self.map.get(&[k[0] + x, k[1] + y, k[2] + z]).into_iter().flatten() {
                        let d = points[i as usize].distance(p);
                        if d <= reach && best.is_none_or(|b| d < b.1 || (d == b.1 && i < b.0)) {
                            best = Some((i, d));
                        }
                    }
                }
            }
        }
        best
    }
}

fn mesh_edges(tris: &[[u32; 3]]) -> Vec<(u32, u32, u32)> {
    let mut e: Vec<(u32, u32)> = tris.iter().flat_map(|t| (0..3).map(|k| (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3])))).collect();
    e.sort_unstable();
    let mut out: Vec<(u32, u32, u32)> = Vec::with_capacity(e.len() / 2);
    for (a, b) in e {
        match out.last_mut() {
            Some(l) if l.0 == a && l.1 == b => l.2 += 1,
            _ => out.push((a, b, 1)),
        }
    }
    out
}

fn along_curve(p: Vec3A) -> u64 {
    let q = ((p + 8.0) * 128.0).clamp(Vec3A::ZERO, Vec3A::splat(65535.0));
    let spread = |v: f32| {
        let mut x = v as u64;
        let mut out = 0u64;
        for b in 0..16 {
            out |= (x & 1) << (3 * b);
            x >>= 1;
        }
        out
    };
    spread(q.x) | spread(q.y) << 1 | spread(q.z) << 2
}

pub(crate) fn drawn_area(g: &Garment) -> f32 {
    let p = |i: u32| g.positions.get(i as usize).map_or(Vec3A::ZERO, |q| Vec3A::from_array(*q));
    let hold = |i: u32| g.hold.get(i as usize).copied().unwrap_or(0.0).clamp(0.0, 1.0);
    g.triangles.iter().map(|t| {
        let free = 1.0 - (hold(t[0]) + hold(t[1]) + hold(t[2])) / 3.0;
        (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length() * 0.5 * (0.15 + 0.85 * free)
    }).sum()
}

pub(crate) fn build(g: &Garment, body: &Surface, count: usize) -> Result<(Sheet, Drawn), String> {
    let n_source = g.positions.len();
    if g.positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err(format!("{}: a point of this garment has no valid position.", g.id));
    }
    if g.triangles.iter().flatten().any(|&i| i as usize >= n_source) {
        return Err(format!("{}: a triangle of this garment names a point that is not there.", g.id));
    }
    let (to_weld, first) = weld(&g.positions, 5.0e-5);
    let rest: Vec<Vec3A> = first.iter().map(|&i| Vec3A::from_array(g.positions[i as usize])).collect();
    let n = rest.len();
    let tris: Vec<[u32; 3]> = g
        .triangles
        .iter()
        .map(|t| t.map(|i| to_weld[i as usize]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .collect();
    if tris.is_empty() {
        return Err(format!("{}: this garment has no triangles.", g.id));
    }
    let hold: Vec<f32> = {
        let mut sum = vec![0.0f32; n];
        let mut num = vec![0.0f32; n];
        for (i, &w) in to_weld.iter().enumerate() {
            let h = g.hold.get(i).copied().unwrap_or(0.0);
            sum[w as usize] += if h.is_finite() { h.clamp(0.0, 1.0) } else { 0.0 };
            num[w as usize] += 1.0;
        }
        sum.iter().zip(&num).map(|(s, n)| s / n.max(1.0)).collect()
    };
    let edges = mesh_edges(&tris);
    let part = parts(n, &tris);

    let mut volume = vec![0.0f32; part.count];
    let mut area = vec![0.0f32; part.count];
    let mut open = vec![false; part.count];
    let mut facing = vec![0.0f32; part.count];
    let middle = rest.iter().copied().sum::<Vec3A>() / n as f32;
    let mut normals = vec![Vec3A::ZERO; n];
    for t in &tris {
        let [a, b, c] = t.map(|i| rest[i as usize]);
        let c2 = (b - a).cross(c - a);
        let p = part.of[t[0] as usize] as usize;
        volume[p] += (a - middle).dot((b - middle).cross(c - middle));
        area[p] += c2.length() * 0.5;
        for &i in t {
            normals[i as usize] += c2;
        }
    }
    let mut point_area = vec![0.0f32; n];
    for (i, v) in normals.iter_mut().enumerate() {
        point_area[i] = v.length() / 6.0;
        *v = v.normalize_or_zero();
    }
    for &(a, _, c) in &edges {
        if c == 1 {
            open[part.of[a as usize] as usize] = true;
        }
    }
    let mut body_dist = vec![1.0f32; n];
    let mut body_hint = 0;
    for i in 0..n {
        if let Some(near) = body.nearest(rest[i], 1.0, body_hint) {
            body_hint = near.tri;
            let (sd, out) = body.signed(rest[i], &near);
            body_dist[i] = sd;
            facing[part.of[i] as usize] += normals[i].dot(out) * point_area[i];
        }
    }
    let flip: Vec<f32> = (0..part.count).map(|p| if open[p] { if facing[p] < 0.0 { -1.0 } else { 1.0 } } else if volume[p] < 0.0 { -1.0 } else { 1.0 }).collect();
    for (i, v) in normals.iter_mut().enumerate() {
        *v *= flip[part.of[i] as usize];
    }

    let flat: Vec<[f32; 3]> = rest.iter().map(|p| p.to_array()).collect();
    let own = Surface::new(&flat, &tris);
    let own_tri = |t: u32| own.tris[t as usize].map(|i| own.source[i as usize]);
    let own_face = |t: u32| own.face(t).normalize_or_zero() * flip[part.of[own_tri(t)[0] as usize] as usize];
    let mut pair: Vec<Option<([u32; 3], [f32; 3], f32)>> = vec![None; n];
    let mut under: Vec<Option<([u32; 3], [f32; 3], f32)>> = vec![None; n];
    let mut gap = vec![0.3f32; n];
    for i in 0..n {
        let (p, nv) = (rest[i], normals[i]);
        if nv == Vec3A::ZERO {
            continue;
        }
        let mut best = WALL;
        own.ray(p, -nv, WALL, |t, s, w| {
            let c = own_tri(t);
            if s > 1e-5 && s < best && !c.contains(&(i as u32)) && own_face(t).dot(nv) < -0.3 {
                best = s;
                pair[i] = Some((c, w, s));
            }
        });
        let mut cloth = 0.25f32;
        own.ray(p, nv, 0.25, |t, s, w| {
            let c = own_tri(t);
            if s > 1e-5 && s < cloth && !c.contains(&(i as u32)) {
                cloth = s;
                if s < 0.01 {
                    under[i] = Some((c, w, s));
                }
            }
        });
        if body_dist[i] <= 0.0 {
            gap[i] = 0.0;
            under[i] = None;
        } else {
            let mut skin = 0.25f32;
            body.ray(p, nv, 0.25, |t, s, _| {
                if s < skin && body.face(t).dot(nv) < 0.0 {
                    skin = s;
                }
            });
            if skin < cloth {
                gap[i] = skin;
                under[i] = None;
            } else {
                gap[i] = 0.25 + body_dist[i];
            }
        }
    }
    let mut outer: Vec<f32> = (0..n)
        .map(|i| match &pair[i] {
            Some((c, w, _)) => {
                let other: f32 = (0..3).map(|k| gap[c[k] as usize] * w[k]).sum();
                if gap[i] > other { 1.0 } else { -1.0 }
            }
            None => 0.0,
        })
        .collect();
    for _ in 0..4 {
        let mut sum: Vec<f32> = outer.iter().map(|v| v * 1.5).collect();
        for &(a, b, _) in &edges {
            let (a, b) = (a as usize, b as usize);
            if normals[a].dot(normals[b]) > 0.3 {
                sum[a] += outer[b];
                sum[b] += outer[a];
            }
        }
        for i in 0..n {
            if pair[i].is_some() && sum[i] != 0.0 {
                outer[i] = sum[i].signum();
            }
        }
    }
    let covers: Vec<bool> = outer.iter().map(|&o| o > 0.0).collect();
    let paired: Vec<bool> = outer.iter().map(|&o| o != 0.0).collect();

    let mut ride: Vec<Option<([u32; 3], [f32; 3])>> = (0..n)
        .map(|i| {
            let r = if covers[i] { pair[i] } else { under[i] };
            r.map(|(c, w, _)| (c, w.map(|v| v.clamp(0.0, 1.0))))
        })
        .collect();

    let mut by_area: Vec<usize> = (0..part.count).collect();
    by_area.sort_by(|a, b| area[*b].total_cmp(&area[*a]).then(a.cmp(b)));
    let mut members: Vec<Vec<u32>> = vec![Vec::new(); part.count];
    for i in 0..n as u32 {
        members[part.of[i as usize] as usize].push(i);
    }
    let size: Vec<f32> = members
        .iter()
        .map(|m| {
            let (lo, hi) = m.iter().fold((Vec3A::splat(f32::MAX), Vec3A::splat(f32::MIN)), |(l, h), &i| (l.min(rest[i as usize]), h.max(rest[i as usize])));
            (hi - lo).length()
        })
        .collect();
    let mut main = vec![false; part.count];
    let mut grid = Grid::new(TRIM_NEAR);
    let mut pairs: Vec<(u32, u32, f32)> = Vec::new();
    for (rank, &p) in by_area.iter().enumerate() {
        let near: Vec<Option<(u32, f32)>> = members[p].iter().map(|&i| grid.near(&rest, rest[i as usize], TRIM_NEAR)).collect();
        let close = near.iter().flatten().count();
        main[p] = rank == 0 || !(size[p] < TRIM_SIZE || close * 10 >= members[p].len() * 8);
        if main[p] {
            let mut votes = vec![0u32; part.count];
            for (j, d) in near.iter().flatten() {
                if *d < JOIN {
                    votes[part.of[*j as usize] as usize] += 1;
                }
            }
            let most = votes.iter().copied().max().unwrap_or(0);
            for (&i, hit) in members[p].iter().zip(&near) {
                if let Some((j, d)) = hit {
                    if *d < JOIN && votes[part.of[*j as usize] as usize] * 2 >= most {
                        pairs.push((i, *j, d.max(1e-5)));
                    }
                }
            }
            for &i in &members[p] {
                grid.put(rest[i as usize], i);
            }
        }
    }
    let crossing = pairs.len();
    for &(a, b, _) in &edges {
        pairs.push((a, b, rest[a as usize].distance(rest[b as usize]).max(1e-6)));
    }
    for i in 0..n {
        if let Some((c, w, s)) = &pair[i] {
            let k = if w[0] >= w[1] && w[0] >= w[2] { 0 } else if w[1] >= w[2] { 1 } else { 2 };
            if paired[i] {
                pairs.push((i as u32, c[k], s * 0.2 + 1e-6));
            }
        }
    }
    let graph = Graph::new(n, &pairs);
    let is_main: Vec<bool> = (0..n).map(|i| main[part.of[i] as usize]).collect();
    let pick: Vec<bool> = {
        let strict: Vec<bool> = (0..n).map(|i| is_main[i] && (covers[i] || !paired[i])).collect();
        let mut seen = vec![false; part.count];
        for i in 0..n {
            seen[part.of[i] as usize] |= strict[i];
        }
        (0..n).map(|i| strict[i] || (is_main[i] && !seen[part.of[i] as usize])).collect()
    };
    let mut border = vec![false; n];
    for &(a, b, c) in &edges {
        let (a, b) = (a as usize, b as usize);
        if c == 1 || (covers[a] != covers[b] && paired[a] && paired[b]) {
            border[a] = true;
            border[b] = true;
        }
    }

    let eligible = pick.iter().filter(|p| **p).count();
    let count = count.clamp(8, eligible.max(8)).min(eligible.max(1));
    let mut dist: Vec<f32> = pick.iter().map(|_| f32::INFINITY).collect();
    let mut owner = vec![NONE; n];
    let mut seeds: Vec<u32> = Vec::with_capacity(count);
    while seeds.len() < count {
        let mut far = (-1.0f32, NONE);
        for i in 0..n {
            let d = dist[i].min(1e6) * if border[i] { 1.15 } else { 1.0 };
            if pick[i] && d > far.0 {
                far = (d, i as u32);
            }
        }
        if far.1 == NONE || far.0 <= 1e-6 {
            break;
        }
        graph.flood(&[(far.1, seeds.len() as u32)], &mut dist, &mut owner);
        seeds.push(far.1);
    }
    for _ in 0..4 {
        let k = seeds.len();
        let mut sum = vec![Vec3A::ZERO; k];
        let mut mass = vec![0.0f32; k];
        let mut rim = vec![false; k];
        for (c, &s) in seeds.iter().enumerate() {
            rim[c] = border[s as usize];
        }
        for i in 0..n {
            let c = owner[i] as usize;
            if pick[i] && c < k && (!rim[c] || border[i]) {
                let a = point_area[i] + 1e-9;
                sum[c] += rest[i] * a;
                mass[c] += a;
            }
        }
        let mut best = vec![(f32::INFINITY, NONE); k];
        for i in 0..n {
            let c = owner[i] as usize;
            if pick[i] && c < k && (!rim[c] || border[i]) {
                let d = rest[i].distance_squared(sum[c] / mass[c]);
                if d < best[c].0 {
                    best[c] = (d, i as u32);
                }
            }
        }
        for (s, b) in seeds.iter_mut().zip(&best) {
            if b.1 != NONE {
                *s = b.1;
            }
        }
        dist.fill(f32::INFINITY);
        owner.fill(NONE);
        let start: Vec<(u32, u32)> = seeds.iter().enumerate().map(|(c, &s)| (s, c as u32)).collect();
        graph.flood(&start, &mut dist, &mut owner);
    }
    {
        let covered: f32 = (0..n).filter(|&i| pick[i]).map(|i| point_area[i]).sum();
        let least = 0.45 * (covered / seeds.len().max(1) as f32).sqrt();
        let mut drop = vec![false; seeds.len()];
        for &(a, b, _) in &pairs {
            let (x, y) = (owner[a as usize], owner[b as usize]);
            if x != y && x != NONE && y != NONE {
                let (x, y) = (x.min(y) as usize, x.max(y) as usize);
                if !drop[x] && !drop[y] && rest[seeds[x] as usize].distance(rest[seeds[y] as usize]) < least {
                    drop[y] = true;
                }
            }
        }
        let mut c = 0;
        seeds.retain(|_| {
            c += 1;
            !drop[c - 1]
        });
        dist.fill(f32::INFINITY);
        owner.fill(NONE);
        let start: Vec<(u32, u32)> = seeds.iter().enumerate().map(|(c, &s)| (s, c as u32)).collect();
        graph.flood(&start, &mut dist, &mut owner);
    }

    let k = seeds.len();
    let order = {
        let mut order: Vec<u32> = (0..k as u32).collect();
        order.sort_by_key(|&c| (along_curve(rest[seeds[c as usize] as usize]), c));
        order
    };
    let mut place = vec![0u32; k];
    for (new, &old) in order.iter().enumerate() {
        place[old as usize] = new as u32;
    }
    seeds = order.iter().map(|&c| seeds[c as usize]).collect();
    for o in owner.iter_mut().filter(|o| **o != NONE) {
        *o = place[*o as usize];
    }
    let mut sheet_tris: Vec<[u32; 3]> = Vec::new();
    let mut seen: HashSet<[u32; 3]> = HashSet::new();
    let mut used: HashMap<(u32, u32), u32> = HashMap::new();
    for round in 0..2 {
        for t in &tris {
            let front = t.iter().all(|&i| pick[i as usize]);
            if front != (round == 0) || !is_main[t[0] as usize] {
                continue;
            }
            let mut c = t.map(|i| owner[i as usize]);
            if c.contains(&NONE) || c[0] == c[1] || c[1] == c[2] || c[2] == c[0] {
                continue;
            }
            let mut turn = flip[part.of[t[0] as usize] as usize] < 0.0;
            if round == 1 && t.iter().filter(|&&i| paired[i as usize] && !covers[i as usize]).count() >= 2 {
                turn = !turn;
            }
            if turn {
                c.swap(1, 2);
            }
            let mut key = c;
            key.sort_unstable();
            if seen.contains(&key) {
                continue;
            }
            let side = |k: usize| (c[k].min(c[(k + 1) % 3]), c[k].max(c[(k + 1) % 3]));
            if (0..3).any(|k| used.get(&side(k)).copied().unwrap_or(0) >= 2) {
                continue;
            }
            for k in 0..3 {
                *used.entry(side(k)).or_insert(0) += 1;
            }
            seen.insert(key);
            sheet_tris.push(c);
        }
    }
    let mut sheet_edges: Vec<[u32; 2]> = used.keys().map(|&(a, b)| [a, b]).collect();
    let mut has_tri = vec![false; k];
    for t in &sheet_tris {
        for &i in t {
            has_tri[i as usize] = true;
        }
    }
    let mut extra: HashSet<[u32; 2]> = HashSet::new();
    for (e, &(a, b, _)) in pairs.iter().enumerate() {
        let (x, y) = (owner[a as usize], owner[b as usize]);
        if x == NONE || y == NONE || x == y || used.contains_key(&(x.min(y), x.max(y))) {
            continue;
        }
        if e < crossing || !has_tri[x as usize] || !has_tri[y as usize] {
            extra.insert([x.min(y), x.max(y)]);
        }
    }
    sheet_edges.extend(extra);
    sheet_edges.sort_unstable();

    let points: Vec<Vec3A> = seeds.iter().map(|&s| rest[s as usize]).collect();
    let mut sheet_area = vec![0.0f32; k];
    let mut tri_of: Vec<Vec<u32>> = vec![Vec::new(); k];
    for (ti, t) in sheet_tris.iter().enumerate() {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let s = (b - a).cross(c - a).length() / 6.0;
        for &i in t {
            sheet_area[i as usize] += s;
            tri_of[i as usize].push(ti as u32);
        }
    }
    let mean = (sheet_area.iter().sum::<f32>() / k as f32).max(1e-7);
    let mut depth = vec![(0.0f32, 0.0f32); k];
    let mut held = vec![(0.0f32, 0.0f32); k];
    let mut probe: Vec<[u32; 3]> = seeds.iter().map(|&s| [s; 3]).collect();
    let mut reach = vec![0.0f32; k];
    for i in 0..n {
        let c = owner[i] as usize;
        if c >= k {
            continue;
        }
        held[c].0 += hold[i];
        held[c].1 += 1.0;
        if let (true, Some((_, _, s))) = (covers[i], &pair[i]) {
            depth[c].0 += s;
            depth[c].1 += 1.0;
        }
        let d = rest[i].distance_squared(points[c]);
        if pick[i] && d > reach[c] {
            reach[c] = d;
            probe[c][1] = i as u32;
        }
    }
    reach.fill(0.0);
    for i in 0..n {
        let c = owner[i] as usize;
        if c < k && pick[i] {
            let s = (rest[probe[c][1] as usize] - points[c]).cross(rest[i] - points[c]).length_squared();
            if s > reach[c] {
                reach[c] = s;
                probe[c][2] = i as u32;
            }
        }
    }

    let fall_back = |p: Vec3A| {
        let mut best = (f32::INFINITY, 0u32);
        for (c, q) in points.iter().enumerate() {
            let d = q.distance_squared(p);
            if d < best.0 {
                best = (d, c as u32);
            }
        }
        best.1
    };
    let settle = |p: Vec3A, c: u32| -> ([u32; 3], [f32; 3]) {
        let mut best = (f32::INFINITY, [c; 3], [1.0, 0.0, 0.0]);
        for &t in &tri_of[c as usize] {
            let t = sheet_tris[t as usize];
            let [x, y, z] = t.map(|i| points[i as usize]);
            let (w, _) = closest_on_triangle(p, x, y, z);
            let d = (x * w[0] + y * w[1] + z * w[2]).distance_squared(p);
            if d < best.0 {
                best = (d, t, w);
            }
        }
        (best.1, best.2)
    };
    let mut bind = vec![[0u32; 3]; n];
    let mut share = vec![[1.0f32, 0.0, 0.0]; n];
    for i in 0..n {
        if is_main[i] && owner[i] != NONE {
            (bind[i], share[i]) = settle(rest[i], owner[i]);
        }
    }
    for p in 0..part.count {
        if main[p] {
            continue;
        }
        let owner_near = |q: Vec3A| match grid.near(&rest, q, TRIM_NEAR) {
            Some((j, _)) if owner[j as usize] != NONE => owner[j as usize],
            _ => fall_back(q),
        };
        if size[p] < TRIM_SIZE {
            let mid = members[p].iter().map(|&i| rest[i as usize]).sum::<Vec3A>() / members[p].len() as f32;
            let (b, w) = settle(mid, owner_near(mid));
            let carried = members[p].iter().filter_map(|&i| ride[i as usize].map(|r| (i, r))).filter(|(_, r)| part.of[r.0[0] as usize] as usize != p).min_by(|a, b| rest[a.0 as usize].distance_squared(mid).total_cmp(&rest[b.0 as usize].distance_squared(mid)));
            for &i in &members[p] {
                bind[i as usize] = b;
                share[i as usize] = w;
                ride[i as usize] = carried.map(|c| c.1);
            }
        } else {
            for &i in &members[p] {
                (bind[i as usize], share[i as usize]) = settle(rest[i as usize], owner_near(rest[i as usize]));
            }
        }
    }

    let mut level: Vec<u32> = ride.iter().map(|r| if r.is_some() { NONE } else { 0 }).collect();
    for round in 1..8 {
        let mut next = Vec::new();
        for i in 0..n {
            if level[i] == NONE && ride[i].is_some_and(|(c, _)| c.iter().all(|&j| level[j as usize] != NONE)) {
                next.push(i);
            }
        }
        for i in next {
            level[i] = round;
        }
    }
    let mut tested = Vec::new();
    let mut riders = Vec::new();
    for (i, l) in level.iter().enumerate() {
        match (l, ride[i]) {
            (&NONE, _) | (0, _) | (_, None) => tested.push(i as u32),
            (_, Some((c, w))) => riders.push((i as u32, c, w)),
        }
    }
    let heart = |i: u32| (bind[i as usize], along_curve(rest[i as usize]), i);
    tested.sort_by_key(|&i| heart(i));
    riders.sort_by_key(|r| (level[r.0 as usize], heart(r.0)));
    let order: Vec<u32> = tested.iter().copied().chain(riders.iter().map(|r| r.0)).collect();
    let mut place = vec![0u32; n];
    for (new, &old) in order.iter().enumerate() {
        place[old as usize] = new as u32;
    }
    let at = |i: u32| place[i as usize];
    let tested: Vec<u32> = tested.iter().map(|&i| at(i)).collect();
    let riders: Vec<(u32, [u32; 3], [f32; 3])> = riders.iter().map(|(i, c, w)| (at(*i), c.map(at), *w)).collect();
    let probe: Vec<[u32; 3]> = probe.iter().map(|p| p.map(|i| first[i as usize])).collect();
    let to_weld: Vec<u32> = to_weld.iter().map(|&i| at(i)).collect();
    fn sorted<T: Copy>(order: &[u32], v: &[T]) -> Vec<T> {
        order.iter().map(|&i| v[i as usize]).collect()
    }
    let normals: Vec<Vec3A> = normals.iter().enumerate().map(|(i, v)| *v * flip[part.of[i] as usize]).collect();
    let (first, rest, normals, hold) = (sorted(&order, &first), sorted(&order, &rest), sorted(&order, &normals), sorted(&order, &hold));
    let (bind, share) = (sorted(&order, &bind), sorted(&order, &share));

    let sheet = Sheet {
        probe,
        rest: points,
        tris: sheet_tris,
        edges: sheet_edges,
        depth: depth.iter().map(|(s, n)| if *n > 0.0 { s / n } else { 0.0 }).collect(),
        hold: held.iter().map(|(s, n)| s / n.max(1.0)).collect(),
        area: sheet_area.iter().map(|a| a.max(mean * 0.35)).collect(),
    };
    let corners = g.triangles.iter().map(|t| t.map(|i| to_weld[i as usize])).collect();
    let drawn = Drawn { to_weld, first, corners, rest, rest_n: normals, bind, share, tested, riders, hold };
    Ok((sheet, drawn))
}
