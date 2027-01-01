use std::cmp::Ordering;
use std::collections::BinaryHeap;

use frg_groom::{Head, Scalp};
use glam::{Vec2, Vec3};

use crate::mesh::{area_normal, edges, find, runs, Mesh};
use crate::space::{eigen, outer, Buckets, Ground};
use crate::types::{Params, Zone};

const NONE: u8 = 0;

fn soft(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much skin at `p` belongs to a face zone (0 to 1), from the face anchors; edges fade over a few millimetres.
pub(crate) fn place(head: &Head, zone: Zone, p: Vec3) -> f32 {
    let a = &head.anchors;
    let s = a.scale();
    let mid = a.nose_base[0];
    let e = (a.eye[0][0] - a.eye[1][0]).abs().max(0.02 * s);
    let l = a.lower_face();
    let x = (p.x - mid).abs();
    let ear_z = 0.5 * (a.ear[0][2] + a.ear[1][2]);
    let ear_y = 0.5 * (a.ear[0][1] + a.ear[1][1]);
    let f = 0.004 * s;
    let front = soft(ear_z + 0.015 * s, ear_z + 0.03 * s, p.z);
    match zone {
        Zone::Head => 1.0,
        Zone::Brows => {
            let brow = 0.5 * (a.brow[0][1] + a.brow[1][1]);
            let u = (x - 0.15 * e) / (0.8 * e);
            let arch = brow + 0.05 * e * (1.0 - (2.0 * u - 1.1).powi(2));
            let half = 0.1 * e * (1.0 - 0.55 * u.clamp(0.0, 1.0));
            soft(-0.03, 0.05, u) * (1.0 - soft(0.9, 1.08, u)) * (1.0 - soft(half, half + 1.2 * f, (p.y - arch).abs())) * front
        }
        Zone::Moustache => {
            let (top, low) = (a.nose_base[1], a.mouth[1] + 0.08 * l);
            (1.0 - soft(0.45 * e, 0.55 * e, x)) * soft(low - f, low + 0.5 * f, p.y) * (1.0 - soft(top - 0.5 * f, top + f, p.y)) * front
        }
        Zone::Beard | Zone::Stubble => {
            let corner = 0.4 * e;
            let side = (0.5 * (a.ear[0][0] - a.ear[1][0]).abs()).max(corner + 0.02 * s);
            let mouth = a.mouth[1] - 0.2 * l;
            let line = if x < corner { mouth } else { mouth + (ear_y - 0.3 * l - mouth) * ((x - corner) / (side - corner)).clamp(0.0, 1.0).powf(1.3) };
            let end = a.chin[1] - 0.4 * l;
            let lip = if zone == Zone::Stubble { place(head, Zone::Moustache, p) } else { 0.0 };
            let under = (1.0 - soft(line - f, line + f, p.y)) * soft(end - 2.0 * f, end + 2.0 * f, p.y) * soft(ear_z + 0.008 * s, ear_z + 0.022 * s, p.z);
            under.max(lip)
        }
    }
}

/// The scalp a zone's roots are bound to: the head's own for `Zone::Head`, and for a face zone the face's skin with
/// that zone's growth. The same head always gives the same triangles, so a saved groom finds its roots again.
pub fn zone_scalp(head: &Head, zone: Zone) -> Result<Scalp, String> {
    if zone == Zone::Head {
        return Ok(head.scalp.clone());
    }
    let s = head.anchors.scale();
    let normals = frg_groom::vertex_normals(&head.skin, &head.skin_triangles);
    let density = head.skin.iter().zip(&normals).map(|(p, n)| {
        let open = head.whole.distance(*p + *n * (0.007 * s)) > 0.0035 * s && head.whole.distance(*p + *n * (0.016 * s)) > 0.006 * s;
        let w = place(head, zone, *p);
        if open && w > 0.02 { w } else { 0.0 }
    }).collect();
    Scalp::new(head.skin.clone(), head.skin_triangles.clone(), density, head.scalp.centre).map_err(|_| format!("This head has no skin for the {}.", zone.name()))
}

fn lab(c: Vec3) -> Vec3 {
    let c = c.clamp(Vec3::ZERO, Vec3::ONE);
    let l = Vec3::new(0.412_221_46 * c.x + 0.536_332_55 * c.y + 0.051_445_995 * c.z, 0.211_903_5 * c.x + 0.680_699_5 * c.y + 0.107_396_96 * c.z, 0.088_302_46 * c.x + 0.281_718_85 * c.y + 0.629_978_7 * c.z).powf(1.0 / 3.0);
    Vec3::new(0.210_454_26 * l.x + 0.793_617_8 * l.y - 0.004_072_047 * l.z, 1.977_998_5 * l.x - 2.428_592_2 * l.y + 0.450_593_7 * l.z, 0.025_904_037 * l.x + 0.782_771_77 * l.y - 0.808_675_77 * l.z)
}

struct Shade {
    mean: Vec3,
    wide: Vec3,
}

impl Shade {
    /// The middle and the spread of a colour over its seeds, outliers left out.
    fn of(seeds: &[Vec3]) -> Option<Shade> {
        if seeds.len() < 12 {
            return None;
        }
        let pick = |k: usize, q: f32| {
            let mut v: Vec<f32> = seeds.iter().map(|s| s[k]).collect();
            v.sort_by(f32::total_cmp);
            v[((v.len() - 1) as f32 * q) as usize]
        };
        let mean = Vec3::new(pick(0, 0.5), pick(1, 0.5), pick(2, 0.5));
        let wide = Vec3::new(pick(0, 0.84) - pick(0, 0.16), pick(1, 0.84) - pick(1, 0.16), pick(2, 0.84) - pick(2, 0.16)) * 0.5;
        Some(Shade { mean, wide: wide.max(Vec3::new(0.09, 0.02, 0.02)) })
    }

    fn far(&self, c: Vec3) -> f32 {
        let d = (c - self.mean) / self.wide;
        (0.35 * d.x * d.x + d.y * d.y + d.z * d.z).min(18.0)
    }
}

/// What a source was read as: one label per welded point (0 not hair, then the zone), the zones found, and whether
/// hair, skin and clothes were one mesh.
pub(crate) struct Read {
    pub label: Vec<u8>,
    pub fused: bool,
}

struct Nearby {
    near: Vec<Vec<(u32, f32)>>,
}

impl Nearby {
    fn new(mesh: &Mesh) -> Nearby {
        let mut near = vec![Vec::new(); mesh.points.len()];
        let e = edges(&mesh.triangles);
        for r in runs(&e) {
            let (a, b) = (r[0].0, r[0].1);
            let bend = if r.len() == 2 {
                let (m, n) = (area_normal(&mesh.points, &mesh.triangles[r[0].2 as usize]).normalize_or_zero(), area_normal(&mesh.points, &mesh.triangles[r[1].2 as usize]).normalize_or_zero());
                let m = if r[0].3 == r[1].3 { -m } else { m };
                m.dot(n).clamp(0.0, 1.0).powi(4)
            } else {
                1.0
            };
            let tone = mesh.colours.as_ref().map_or(1.0, |c| {
                let d = lab(c[a as usize]).distance(lab(c[b as usize]));
                (-(d / 0.05).powi(2)).exp()
            });
            let w = 0.02 + bend * tone;
            near[a as usize].push((b, w));
            near[b as usize].push((a, w));
        }
        Nearby { near }
    }
}

#[derive(PartialEq)]
struct Item(f32, u32);

impl Eq for Item {}

impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// How grooved the surface is one way at each point (0 to 1): hair is, skin is not.
fn grooved(mesh: &Mesh, near: &Nearby) -> Vec<f32> {
    let mut t = vec![[0.0f32; 6]; mesh.points.len()];
    for tri in &mesh.triangles {
        let n = area_normal(&mesh.points, tri);
        let o = outer(n.normalize_or_zero(), n.length());
        tri.iter().for_each(|v| (0..6).for_each(|k| t[*v as usize][k] += o[k]));
    }
    for _ in 0..4 {
        let old = t.clone();
        for (v, list) in near.near.iter().enumerate() {
            for (u, _) in list {
                (0..6).for_each(|k| t[v][k] += old[*u as usize][k] * 0.5);
            }
        }
    }
    t.iter().map(|t| {
        let (l, _) = eigen(*t);
        let all = (l[0] + l[1] + l[2]).max(1e-20);
        let (m, s) = (l[1] / all, l[2].max(0.0) / all);
        (m - s) / (m + s + 2e-3) * (m / 0.05).min(1.0)
    }).collect()
}

fn in_face(head: &Head, p: Vec3) -> bool {
    let a = &head.anchors;
    let e = (a.eye[0][0] - a.eye[1][0]).abs();
    let x = (p.x - a.nose_base[0]).abs();
    let eye = 0.5 * (a.eye[0][1] + a.eye[1][1]);
    x < 0.75 * e && p.y < eye - 0.12 * e && p.y > a.mouth[1] - 0.1 * a.lower_face() && p.z > 0.5 * (a.eye[0][2] + a.eye[1][2]) - 0.3 * e
}

/// Reads a mesh: whether it is a fused bust, which points are hair, and the zone each grows from.
pub(crate) fn read(mesh: &Mesh, head: &Head, params: &Params) -> Result<Read, String> {
    let n = mesh.points.len();
    let s = head.anchors.scale();
    let ground = Ground::new(head, &head.scalp);
    let clear: Vec<f32> = mesh.points.iter().map(|p| ground.clear(*p)).collect();
    let index = Buckets::new(&mesh.points, 0.006 * s);
    let (mut faces, mut met, mut ahead) = (0usize, 0usize, 0usize);
    for p in head.skin.iter().filter(|p| in_face(head, **p)) {
        faces += 1;
        met += index.nearest(&mesh.points, *p, 0.0035 * s).is_some() as usize;
        ahead += index.nearest(&mesh.points, *p, 0.03 * s).is_some() as usize;
    }
    let share = |k: usize| k as f32 / faces.max(1) as f32;
    let fused = share(met) > 0.5;
    if !fused && share(ahead) > 0.85 && mesh.points.iter().zip(&clear).filter(|(p, c)| in_face(head, **p) && **c < 0.03 * s).count() * 12 > n {
        return Err("This bust and the character's head do not line up. Move or scale the bust onto the head and try again.".into());
    }
    let near = Nearby::new(mesh);
    let over: Vec<f32> = mesh.points.iter().zip(&clear).map(|(p, c)| if *c < 0.11 * s { ground.grows(ground.foot(*p)) } else { 0.0 }).collect();
    let mut hair = vec![true; n];
    let shade = mesh.colours.as_ref().map(|c| c.iter().map(|c| lab(*c)).collect::<Vec<_>>());
    let chin = head.anchors.chin[1];
    let l = head.anchors.lower_face();
    let mut skin_shade = None;
    if fused {
        let groove = grooved(mesh, &near);
        let seeds = |pick: &dyn Fn(usize) -> bool| shade.as_ref().and_then(|c| Shade::of(&(0..n).filter(|v| pick(*v)).map(|v| c[v]).collect::<Vec<_>>()));
        let skin = seeds(&|v| clear[v].abs() < 0.0025 * s && in_face(head, mesh.points[v]));
        let locks = seeds(&|v| over[v] > 0.6 && (clear[v] > 0.006 * s || (clear[v] > 0.002 * s && groove[v] > 0.5)));
        let cloth = seeds(&|v| mesh.points[v].y < chin - 1.4 * l && clear[v] > 0.002 * s && over[v] <= 0.0 && groove[v] < 0.5);
        let mut score: Vec<Vec3> = (0..n).map(|v| {
            let d = clear[v] / s;
            let off = soft(0.0015, 0.0055, d);
            let scalp = over[v] > 0.3;
            let low = soft(chin - 0.3 * l, chin - 1.6 * l, mesh.points[v].y);
            let dressed = if shade.is_some() { 3.4 } else { 4.6 };
            let mut q = Vec3::new(-2.2 + 4.4 * off + if scalp { 1.8 } else { -0.4 }, 2.2 - 4.4 * off - if scalp { 1.0 } else { 0.0 }, -2.5 + dressed * low);
            q.x += 1.8 * (groove[v] - 0.45);
            q.y -= 1.0 * (groove[v] - 0.45);
            if let Some(c) = shade.as_ref().map(|c| c[v]) {
                let cost = |k: &Option<Shade>, lost: f32| k.as_ref().map_or(lost, |k| k.far(c));
                let (h, k, w) = (cost(&locks, 7.0), cost(&skin, 7.0), cost(&cloth, 7.0));
                let least = h.min(k).min(w);
                q -= Vec3::new(h - least, k - least, w - least) * 0.33;
            }
            q
        }).collect();
        let own = score.clone();
        for sweep in 0..40 {
            for step in 0..n {
                let v = if sweep % 2 == 0 { step } else { n - 1 - step };
                let (mut sum, mut all) = (own[v] * 0.12, 0.12f32);
                for (u, w) in &near.near[v] {
                    sum += score[*u as usize] * *w;
                    all += w;
                }
                score[v] = sum / all;
            }
        }
        (0..n).for_each(|v| hair[v] = score[v].x > score[v].y && score[v].x > score[v].z);
        skin_shade = skin;
    }
    if let Some(p) = &params.painted {
        for (i, v) in mesh.from.iter().enumerate().filter(|(_, v)| **v != u32::MAX) {
            match p.get(i) {
                Some(0) => hair[*v as usize] = false,
                Some(1..=5) => hair[*v as usize] = true,
                _ => {}
            }
        }
    }
    islands(mesh, &mut hair, 1.0e-4 * s * s);
    let mut label = vec![NONE; n];
    let normal = frg_groom::vertex_normals(&head.skin, &head.skin_triangles);
    let hair_places: Vec<Vec3> = (0..n).filter(|v| hair[*v]).map(|v| mesh.points[v]).collect();
    let hair_index = Buckets::new(&hair_places, 0.006 * s);
    let mut active = Vec::new();
    for zone in [Zone::Brows, Zone::Moustache, Zone::Beard] {
        let (mut all, mut on) = (0.0f32, 0.0f32);
        for (p, m) in head.skin.iter().zip(&normal) {
            let w = place(head, zone, *p);
            if w > 0.5 && head.whole.distance(*p + *m * (0.01 * s)) > 0.005 * s {
                all += w;
                on += w * hair_index.nearest(&hair_places, *p, if fused && zone != Zone::Brows { 0.013 } else { 0.0055 } * s).is_some() as u8 as f32;
            }
        }
        if on > 0.3 * all && all > 0.0 {
            active.push(zone);
        }
    }
    let mut heap = BinaryHeap::new();
    let mut dist = vec![f32::INFINITY; n];
    let face_near = 0.006 * s;
    for v in (0..n).filter(|v| hair[*v]) {
        let p = mesh.points[v];
        let foot = if clear[v] < 0.03 * s { ground.foot(p) } else { p };
        let zone = if over[v] > 0.05 && clear[v] < 0.03 * s {
            Some(Zone::Head)
        } else if clear[v] < face_near || fused && clear[v] < 0.02 * s {
            active.iter().copied().find(|z| place(head, *z, foot) > 0.35 && (*z != Zone::Brows || clear[v] < face_near))
        } else {
            None
        };
        if let Some(z) = zone {
            label[v] = z.byte();
            dist[v] = 0.0;
            heap.push(Item(0.0, v as u32));
        }
    }
    while let Some(Item(d, v)) = heap.pop() {
        if d > dist[v as usize] {
            continue;
        }
        for (u, _) in &near.near[v as usize] {
            let u = *u as usize;
            let to = d + mesh.points[v as usize].distance(mesh.points[u]);
            if hair[u] && to < dist[u] {
                dist[u] = to;
                label[u] = label[v as usize];
                heap.push(Item(to, u as u32));
            }
        }
    }
    for v in 0..n {
        if hair[v] && label[v] == NONE {
            if fused {
                hair[v] = false;
            } else {
                label[v] = Zone::Head.byte();
            }
        }
    }
    whole_pieces(mesh, head, &mut label);
    if let (Some(c), Some(skin)) = (&shade, &skin_shade) {
        let dark = |v: usize| c[v].x < skin.mean.x - 0.055 && (c[v] - skin.mean).length() > 0.06 && c[v].y < skin.mean.y + 0.012;
        let (mut all, mut on) = (0usize, Vec::new());
        for v in (0..n).filter(|v| !hair[*v] && clear[*v].abs() < 0.004 * s && place(head, Zone::Stubble, mesh.points[*v]) > 0.5) {
            all += 1;
            if dark(v) {
                on.push(v);
            }
        }
        if all > 20 && on.len() * 3 > all {
            on.iter().for_each(|v| label[*v] = Zone::Stubble.byte());
        }
        let brow_seen = label.contains(&Zone::Brows.byte());
        if !brow_seen {
            let strip: Vec<usize> = (0..n).filter(|v| !hair[*v] && clear[*v].abs() < 0.006 * s && place(head, Zone::Brows, mesh.points[*v]) > 0.2).collect();
            let on: Vec<usize> = strip.iter().copied().filter(|v| dark(*v)).collect();
            if strip.len() > 12 && on.len() * 4 > strip.len() {
                on.iter().for_each(|v| label[*v] = Zone::Brows.byte());
            }
        }
    }
    if let Some(p) = &params.painted {
        for (i, v) in mesh.from.iter().enumerate().filter(|(_, v)| **v != u32::MAX) {
            if let Some(b) = p.get(i).filter(|b| **b <= 5) {
                label[*v as usize] = *b;
            }
        }
    }
    Ok(Read { label, fused })
}

/// Turns patches of hair, or of not hair, smaller than `least` to what is round them.
fn islands(mesh: &Mesh, hair: &mut [bool], least: f32) {
    for keep in [true, false] {
        let mut parent: Vec<u32> = (0..hair.len() as u32).collect();
        for t in &mesh.triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if hair[a as usize] == keep && hair[b as usize] == keep {
                    let (a, b) = (find(&mut parent, a), find(&mut parent, b));
                    if a != b {
                        parent[a.max(b) as usize] = a.min(b);
                    }
                }
            }
        }
        let mut area = vec![0.0f32; hair.len()];
        let mut met = vec![false; hair.len()];
        for t in &mesh.triangles {
            let a = area_normal(&mesh.points, t).length() / 3.0;
            let mixed = t.iter().any(|v| hair[*v as usize] != keep);
            for v in t {
                let r = find(&mut parent, *v) as usize;
                area[r] += a;
                met[r] |= mixed;
            }
        }
        for v in 0..hair.len() {
            let r = find(&mut parent, v as u32) as usize;
            if hair[v] == keep && area[r] < least && met[r] {
                hair[v] = !keep;
            }
        }
    }
}

/// A piece that is all one thing stays one thing: a brow or beard piece of its own takes one label, and a lock that
/// hangs before the face keeps to the head.
fn whole_pieces(mesh: &Mesh, head: &Head, label: &mut [u8]) {
    let k = mesh.piece_area.len();
    let mut area = vec![[0.0f32; 6]; k];
    let mut boxed = vec![[0.0f32; 6]; k];
    for (t, p) in mesh.triangles.iter().zip(&mesh.pieces) {
        let a = area_normal(&mesh.points, t).length();
        let c = t.iter().map(|v| mesh.points[*v as usize]).sum::<Vec3>() / 3.0;
        area[*p as usize][label[t[0] as usize] as usize] += a;
        for z in [Zone::Moustache, Zone::Beard, Zone::Brows] {
            boxed[*p as usize][z.byte() as usize] += a * (place(head, z, c) > 0.2) as u8 as f32;
        }
    }
    let mut to = vec![None; k];
    for p in 0..k {
        let all: f32 = area[p].iter().sum();
        if area[p][0] > 0.02 * all {
            continue;
        }
        for z in [Zone::Brows, Zone::Moustache, Zone::Beard] {
            if boxed[p][z.byte() as usize] > 0.6 * all {
                to[p] = Some(z.byte());
            }
        }
        if to[p].is_none() && area[p][Zone::Head.byte() as usize] > 0.5 * all && boxed[p].iter().sum::<f32>() < 0.15 * all {
            to[p] = Some(Zone::Head.byte());
        }
    }
    for (t, p) in mesh.triangles.iter().zip(&mesh.pieces) {
        if let Some(z) = to[*p as usize] {
            t.iter().for_each(|v| label[*v as usize] = z);
        }
    }
}

/// The side of the face `p` is on (-1 or 1) and its place along the brow or lip (x from the middle, y).
pub(crate) fn beside(head: &Head, p: Vec3) -> (f32, Vec2) {
    let x = p.x - head.anchors.nose_base[0];
    (if x >= 0.0 { 1.0 } else { -1.0 }, Vec2::new(x.abs(), p.y))
}
