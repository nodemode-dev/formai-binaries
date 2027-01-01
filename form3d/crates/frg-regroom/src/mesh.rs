use glam::Vec3;

const WELD: f32 = 2.0e-5;

/// A hair mesh made ready: points welded by place, triangles that have an area, wound the same way across every
/// shared edge, each with its connected piece, and for each welded point its colour and the input points it stands
/// for (`from`).
pub(crate) struct Mesh {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub colours: Option<Vec<Vec3>>,
    pub from: Vec<u32>,
    pub pieces: Vec<u32>,
    pub piece_area: Vec<f32>,
    pub open: Vec<(u32, u32)>,
}

pub(crate) fn corner(p: &[Vec3], t: &[u32; 3]) -> [Vec3; 3] {
    t.map(|v| p[v as usize])
}

pub(crate) fn area_normal(p: &[Vec3], t: &[u32; 3]) -> Vec3 {
    let [a, b, c] = corner(p, t);
    (b - a).cross(c - a) * 0.5
}

/// Numbers each point by place: points closer than the weld distance on every axis share a number.
fn weld(points: &[[f32; 3]]) -> (Vec<u32>, Vec<Vec3>) {
    let key = |p: &[f32; 3]| p.map(|x| (x / WELD).round() as i64);
    let mut order: Vec<u32> = (0..points.len() as u32).filter(|i| points[*i as usize].iter().all(|x| x.is_finite())).collect();
    order.sort_by_key(|i| (key(&points[*i as usize]), *i));
    let mut of = vec![u32::MAX; points.len()];
    let mut first = vec![u32::MAX; points.len()];
    let mut last: Option<u32> = None;
    for i in &order {
        let head = match last {
            Some(l) if key(&points[l as usize]) == key(&points[*i as usize]) => l,
            _ => {
                last = Some(*i);
                *i
            }
        };
        first[*i as usize] = head;
    }
    let mut out = Vec::new();
    for i in 0..points.len() {
        if first[i] == i as u32 {
            of[i] = out.len() as u32;
            out.push(Vec3::from(points[i]));
        }
    }
    for i in 0..points.len() {
        if first[i] != u32::MAX {
            of[i] = of[first[i] as usize];
        }
    }
    (of, out)
}

pub(crate) fn find(p: &mut [u32], mut x: u32) -> u32 {
    while p[x as usize] != x {
        p[x as usize] = p[p[x as usize] as usize];
        x = p[x as usize];
    }
    x
}

/// Every edge as (low point, high point, triangle, whether the triangle runs it low to high), sorted.
pub(crate) fn edges(triangles: &[[u32; 3]]) -> Vec<(u32, u32, u32, bool)> {
    let mut e = Vec::with_capacity(triangles.len() * 3);
    for (i, t) in triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            e.push((a.min(b), a.max(b), i as u32, a < b));
        }
    }
    e.sort_unstable();
    e
}

/// Runs of `e` that share an edge.
pub(crate) fn runs(e: &[(u32, u32, u32, bool)]) -> impl Iterator<Item = &[(u32, u32, u32, bool)]> {
    e.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1)
}

fn wind(points: &[Vec3], triangles: &mut [[u32; 3]]) {
    let e = edges(triangles);
    let mut near: Vec<Vec<(u32, bool)>> = vec![Vec::new(); triangles.len()];
    for r in runs(&e).filter(|r| r.len() == 2) {
        let same = r[0].3 == r[1].3;
        near[r[0].2 as usize].push((r[1].2, same));
        near[r[1].2 as usize].push((r[0].2, same));
    }
    let mut flip: Vec<Option<bool>> = vec![None; triangles.len()];
    for s in 0..triangles.len() {
        if flip[s].is_some() {
            continue;
        }
        flip[s] = Some(false);
        let mut group = vec![s as u32];
        let mut at = 0;
        while at < group.len() {
            let t = group[at];
            at += 1;
            for &(u, same) in &near[t as usize] {
                if flip[u as usize].is_none() {
                    flip[u as usize] = Some(flip[t as usize] == Some(true) && !same || flip[t as usize] == Some(false) && same);
                    group.push(u);
                }
            }
        }
        let (mut kept, mut turned) = (0.0f32, 0.0f32);
        for t in &group {
            let a = area_normal(points, &triangles[*t as usize]).length();
            if flip[*t as usize] == Some(true) {
                turned += a;
            } else {
                kept += a;
            }
        }
        if turned > kept {
            group.iter().for_each(|t| flip[*t as usize] = flip[*t as usize].map(|f| !f));
        }
    }
    for (t, f) in triangles.iter_mut().zip(flip) {
        if f == Some(true) {
            t.swap(1, 2);
        }
    }
}

impl Mesh {
    /// The triangles of `all` that `keep` takes, welded and cleaned.
    pub fn new(positions: &[[f32; 3]], all: &[[u32; 3]], colours: Option<&[[f32; 4]]>, keep: impl Fn(&[u32; 3]) -> bool) -> Mesh {
        let (of, place) = weld(positions);
        let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(all.len());
        for t in all {
            if t.iter().any(|v| *v as usize >= positions.len()) || !keep(t) {
                continue;
            }
            let m = t.map(|v| of[v as usize]);
            if m.contains(&u32::MAX) || m[0] == m[1] || m[1] == m[2] || m[0] == m[2] {
                continue;
            }
            if area_normal(&place, &m).length() > 1.0e-13 {
                triangles.push(m);
            }
        }
        let mut used = vec![u32::MAX; place.len()];
        let mut points = Vec::new();
        for v in triangles.iter_mut().flatten() {
            if used[*v as usize] == u32::MAX {
                used[*v as usize] = points.len() as u32;
                points.push(place[*v as usize]);
            }
            *v = used[*v as usize];
        }
        let from: Vec<u32> = of.iter().map(|v| if *v == u32::MAX { u32::MAX } else { used[*v as usize] }).collect();
        let colours = colours.filter(|c| c.len() == positions.len()).map(|c| {
            let mut sum = vec![(Vec3::ZERO, 0.0f32); points.len()];
            for (i, v) in from.iter().enumerate().filter(|(_, v)| **v != u32::MAX) {
                let q = Vec3::new(c[i][0], c[i][1], c[i][2]);
                if q.is_finite() {
                    sum[*v as usize].0 += q.clamp(Vec3::ZERO, Vec3::ONE);
                    sum[*v as usize].1 += 1.0;
                }
            }
            sum.into_iter().map(|(s, n)| s / n.max(1.0)).collect()
        });
        wind(&points, &mut triangles);
        let mut parent: Vec<u32> = (0..points.len() as u32).collect();
        for t in &triangles {
            for k in 1..3 {
                let (a, b) = (find(&mut parent, t[0]), find(&mut parent, t[k]));
                if a != b {
                    parent[a.max(b) as usize] = a.min(b);
                }
            }
        }
        let mut number = vec![u32::MAX; points.len()];
        let mut pieces = Vec::with_capacity(triangles.len());
        let mut piece_area = Vec::new();
        for t in &triangles {
            let r = find(&mut parent, t[0]) as usize;
            if number[r] == u32::MAX {
                number[r] = piece_area.len() as u32;
                piece_area.push(0.0);
            }
            pieces.push(number[r]);
            piece_area[number[r] as usize] += area_normal(&points, t).length();
        }
        let e = edges(&triangles);
        let open = runs(&e).filter(|r| r.len() == 1).map(|r| if r[0].3 { (r[0].0, r[0].1) } else { (r[0].1, r[0].0) }).collect();
        Mesh { points, triangles, colours, from, pieces, piece_area, open }
    }

    /// This mesh without the pieces in `drop`, with `add` joined on in the mean colour.
    pub fn changed(&self, drop: &[bool], add: Option<(Vec<Vec3>, Vec<[u32; 3]>)>) -> Mesh {
        let base = self.points.len() as u32;
        let (points, triangles) = add.unwrap_or_default();
        let positions: Vec<[f32; 3]> = self.points.iter().chain(&points).map(|p| p.to_array()).collect();
        let all: Vec<[u32; 3]> = self.triangles.iter().zip(&self.pieces).filter(|(_, p)| !drop.get(**p as usize).copied().unwrap_or(false)).map(|(t, _)| *t).chain(triangles.iter().map(|t| t.map(|v| v + base))).collect();
        let colours: Option<Vec<[f32; 4]>> = self.colours.as_ref().map(|c| {
            let mean = self.mean_colour(drop).unwrap_or(Vec3::ZERO);
            c.iter().copied().chain(std::iter::repeat_n(mean, points.len())).map(|q| [q.x, q.y, q.z, 1.0]).collect()
        });
        Mesh::new(&positions, &all, colours.as_deref(), |_| true)
    }

    /// The mean colour by area, leaving out the pieces in `drop`.
    pub fn mean_colour(&self, drop: &[bool]) -> Option<Vec3> {
        let c = self.colours.as_ref()?;
        let (mut sum, mut all) = (Vec3::ZERO, 0.0f32);
        for (t, p) in self.triangles.iter().zip(&self.pieces) {
            if !drop.get(*p as usize).copied().unwrap_or(false) {
                let a = area_normal(&self.points, t).length();
                sum += t.iter().map(|v| c[*v as usize]).sum::<Vec3>() * (a / 3.0);
                all += a;
            }
        }
        (all > 0.0).then(|| sum / all)
    }

    pub fn area(&self) -> f32 {
        self.piece_area.iter().sum()
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.points.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)))
    }
}

/// How much the normals of a piece turn across a small patch: near nothing for a smooth cap, more for locks.
pub(crate) fn turning(mesh: &Mesh, tris: &[&[u32; 3]]) -> f32 {
    let mut sum = vec![Vec3::ZERO; mesh.points.len()];
    let mut all = vec![0.0f32; mesh.points.len()];
    for t in tris {
        let n = area_normal(&mesh.points, t);
        for v in t.iter() {
            sum[*v as usize] += n;
            all[*v as usize] += n.length();
        }
    }
    let (mut turn, mut area) = (0.0f32, 0.0f32);
    for v in 0..sum.len() {
        if all[v] > 0.0 {
            turn += all[v] - sum[v].length();
            area += all[v];
        }
    }
    turn / area.max(1e-12)
}
