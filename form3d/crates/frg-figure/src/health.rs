use glam::Vec3;
use serde::Serialize;

use crate::colour::{colour_seams, flat_below, uv_gaps, Picture};
use crate::flip::wrong_way;
use crate::parts::{Guess, Part};
use crate::region::{Frame, Region};
use crate::space::Tree;
use crate::topo::{self, Shell};
use crate::{Alpha, Figure, JointMap};

pub const GAME_TRIANGLES: usize = 150_000;
pub(crate) const HIDDEN_TRIANGLES: usize = 6_000;
const LIMB_BENDS: [&str; 8] = ["leftLowerArm", "rightLowerArm", "leftLowerLeg", "rightLowerLeg", "leftFoot", "rightFoot", "leftIndexProximal", "rightIndexProximal"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Note,
    Warn,
    Bad,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub id: String,
    pub level: Level,
    pub count: usize,
    pub text: String,
    pub fix: bool,
    pub mesh: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClipDepth {
    pub clip: usize,
    pub mesh: usize,
    pub deepest_mm: f32,
    pub seconds: f32,
    pub points: usize,
    pub checked: usize,
    pub place: String,
    pub text: String,
}

struct Report<'a> {
    figure: &'a Figure,
    parts: &'a [Guess],
    has_eyes: bool,
    out: Vec<Finding>,
}

impl Report<'_> {
    fn whole(&mut self, id: &str, level: Level, count: usize, fix: bool, text: String) {
        self.out.push(Finding { id: id.into(), level, count, text, fix, mesh: None });
    }

    fn mesh(&mut self, id: &str, mesh: usize, level: Level, count: usize, fix: bool, text: String) {
        let text = format!("{}: {text}", self.figure.meshes[mesh].name);
        self.out.push(Finding { id: format!("{id}@{mesh}"), level, count, text, fix, mesh: Some(mesh) });
    }
}

pub(crate) fn many(n: usize, one: &str, more: &str) -> String {
    format!("{} {}", grouped(n), if n == 1 { one } else { more })
}

pub(crate) fn grouped(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(crate) fn part_of(parts: &[Guess], mesh: usize) -> Part {
    parts.iter().find(|g| g.mesh == mesh).map_or(Part::Other, |g| g.part)
}

pub(crate) fn skin_meshes(figure: &Figure, parts: &[Guess]) -> Vec<usize> {
    (0..figure.meshes.len()).filter(|m| matches!(part_of(parts, *m), Part::Body | Part::Head)).collect()
}

pub(crate) fn solid(figure: &Figure, mesh: usize) -> bool {
    figure.meshes[mesh].material.is_none_or(|m| figure.materials[m].alpha == Alpha::Solid && figure.materials[m].transmission < 0.5)
}

pub(crate) struct Cover {
    tree: Tree,
    from: Vec<(u32, bool)>,
}

const FAN: [[f32; 3]; 9] =
    [[0.0, 0.0, 1.0], [0.7, 0.0, 0.7], [-0.7, 0.0, 0.7], [0.0, 0.7, 0.7], [0.0, -0.7, 0.7], [0.64, 0.64, 0.4], [-0.64, 0.64, 0.4], [0.64, -0.64, 0.4], [-0.64, -0.64, 0.4]];

impl Cover {
    pub fn of(figure: &Figure, parts: &[Guess]) -> Cover {
        let (mut list, mut from) = (Vec::new(), Vec::new());
        for (i, m) in figure.meshes.iter().enumerate() {
            let cloth = part_of(parts, i) == Part::Garment;
            let skin = matches!(part_of(parts, i), Part::Body | Part::Head);
            if !(cloth || skin) || !solid(figure, i) {
                continue;
            }
            for t in &m.triangles {
                list.push((from.len() as u32, t.map(|v| Vec3::from(m.positions[v as usize]))));
                from.push((i as u32, cloth));
            }
        }
        Cover { tree: Tree::of(list), from }
    }

    pub fn hides(&self, mesh: usize, p: Vec3, n: Vec3, tall: f32, cloth_only: bool) -> bool {
        let n = n.normalize_or(Vec3::Y);
        let (a, b) = n.any_orthonormal_pair();
        let start = p + n * (2e-4 * tall);
        FAN.iter().enumerate().all(|(k, f)| {
            let dir = (a * f[0] + b * f[1] + n * f[2]).normalize();
            let reach = if k == 0 { 0.06 * tall } else { tall };
            let take = |t: u32| {
                let (m, cloth) = self.from[t as usize];
                if k == 0 || cloth_only { cloth && m as usize != mesh } else { cloth || m as usize == mesh }
            };
            self.tree.ray(start, dir, 1e-5 * tall, reach, &take).is_some()
        })
    }
}

fn normals_of(figure: &Figure, mesh: usize) -> Vec<[f32; 3]> {
    let m = &figure.meshes[mesh];
    if m.normals.len() == m.positions.len() {
        return m.normals.clone();
    }
    let mut copy = m.clone();
    copy.compute_normals();
    copy.normals
}

pub(crate) struct Skin {
    tree: Tree,
    corners: Vec<[Vec3; 3]>,
    rim: Vec<u8>,
}

impl Skin {
    pub fn of(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Skin {
        let shell = topo::shell(positions, triangles);
        let weld = &shell.weld;
        let mut sum = vec![Vec3::ZERO; weld.count];
        for t in triangles {
            let [a, b, c] = t.map(|v| Vec3::from(positions[v as usize]));
            let n = (b - a).cross(c - a);
            t.iter().for_each(|v| sum[weld.of[*v as usize] as usize] += n);
        }
        let mut edge = vec![false; weld.count];
        for e in &shell.open {
            edge[e.a as usize] = true;
            edge[e.b as usize] = true;
        }
        let rim = triangles.iter().map(|t| (0..3).filter(|k| edge[weld.of[t[*k] as usize] as usize]).map(|k| 1u8 << k).sum()).collect();
        Skin { tree: Tree::new(positions, triangles), corners: triangles.iter().map(|t| t.map(|v| sum[weld.of[v as usize] as usize].normalize_or_zero())).collect(), rim }
    }

    pub fn depth(&self, p: Vec3, reach: f32) -> Option<(f32, Vec3, Vec3)> {
        let near = self.tree.nearest(p, reach)?;
        let on = (0..3).filter(|k| near.share[*k] > 1e-4).map(|k| 1u8 << k).sum::<u8>();
        if on != 7 && self.rim[near.tri as usize] & on == on {
            return None;
        }
        let c = &self.corners[near.tri as usize];
        let n = (c[0] * near.share[0] + c[1] * near.share[1] + c[2] * near.share[2]).normalize_or_zero();
        let off = near.at - p;
        Some((if off.dot(n) > 0.0 { near.far2.sqrt() } else { -near.far2.sqrt() }, near.at, n))
    }
}

pub(crate) fn skin_of(figure: &Figure, parts: &[Guess]) -> Option<Skin> {
    let (mut at, mut tris) = (Vec::new(), Vec::new());
    for i in skin_meshes(figure, parts) {
        let m = &figure.meshes[i];
        let base = at.len() as u32;
        at.extend_from_slice(&m.positions);
        tris.extend(m.triangles.iter().map(|t| t.map(|v| v + base)));
    }
    (!tris.is_empty()).then(|| Skin::of(&at, &tris))
}

pub(crate) fn thickness(figure: &Figure, mesh: usize, tall: f32) -> Option<(f32, f32)> {
    let m = &figure.meshes[mesh];
    if m.triangles.len() < 50 {
        return None;
    }
    let tree = Tree::new(&m.positions, &m.triangles);
    let normals = normals_of(figure, mesh);
    let step = (m.positions.len() / 1500).max(1);
    let (mut walls, mut tried) = (Vec::new(), 0);
    for v in (0..m.positions.len()).step_by(step) {
        let (p, n) = (Vec3::from(m.positions[v]), Vec3::from(normals[v]).normalize_or(Vec3::Y));
        tried += 1;
        if let Some(h) = tree.ray(p, -n, 2e-5 * tall, 0.012 * tall, &|t| !m.triangles[t as usize].contains(&(v as u32))) {
            if !h.front {
                walls.push(h.far);
            }
        }
    }
    walls.sort_by(f32::total_cmp);
    let share = walls.len() as f32 / tried.max(1) as f32;
    Some((share, walls.get(walls.len() / 2).copied().unwrap_or(0.0)))
}

fn places(edges: &[topo::Edge], at: &[Vec3], frame: &Frame, count: &dyn Fn(&str) -> bool) -> (usize, usize, String) {
    let (mut total, mut loops) = (0, 0);
    let mut words: Vec<(String, usize)> = Vec::new();
    for l in topo::loops(edges) {
        let mid = l.iter().map(|e| at[edges[*e].a as usize] + at[edges[*e].b as usize]).sum::<Vec3>() / (2 * l.len()) as f32;
        let w = frame.near(mid);
        if !count(&w) {
            continue;
        }
        total += l.len();
        loops += 1;
        match words.iter_mut().find(|x| x.0 == w) {
            Some(x) => x.1 += l.len(),
            None => words.push((w, l.len())),
        }
    }
    words.sort_by_key(|w| std::cmp::Reverse(w.1));
    let text = words.iter().take(4).map(|w| w.0.as_str()).collect::<Vec<_>>().join(", ");
    (total, loops, text)
}

pub fn health(figure: &Figure, parts: &[Guess], joints: &JointMap) -> Vec<Finding> {
    health_with_pictures(figure, parts, joints, &|_| None)
}

pub fn health_with_pictures(figure: &Figure, parts: &[Guess], joints: &JointMap, pictures: &dyn Fn(usize) -> Option<Picture>) -> Vec<Finding> {
    let mut frame = Frame::of(figure, joints);
    frame.mouth_from(figure, (0..figure.meshes.len()).filter(|m| part_of(parts, *m) == Part::Teeth));
    let mut r = Report { figure, parts, has_eyes: parts.iter().any(|g| g.part == Part::Eye), out: Vec::new() };
    for (i, m) in figure.meshes.iter().enumerate() {
        surface(&mut r, &frame, i, part_of(parts, i));
        if m.weights.is_empty() {
            continue;
        }
        let (mut off, mut none) = (0usize, 0usize);
        for v in 0..m.positions.len() {
            let sum: f32 = m.influences(v).map(|w| w.1).sum();
            none += usize::from(sum < 1e-4);
            off += usize::from(sum >= 1e-4 && (sum - 1.0).abs() > 0.01);
        }
        if off + none > 0 {
            let lost = if none > 0 { format!(" {} held by no joint at all.", many(none, "is", "are")) } else { String::new() };
            r.mesh("weights", i, Level::Warn, off + none, true, format!("the joint weights of {} do not add up to one.{lost}", many(off + none, "point", "points")));
        }
    }
    skeleton(&mut r, joints, parts);
    face(&mut r, &frame, parts, joints);
    clothes(&mut r, &frame, parts);
    hair(&mut r, parts);
    drawn(&mut r, &frame, parts, joints, pictures);
    let total = figure.triangles();
    if total > GAME_TRIANGLES {
        r.whole("triangles", if total > 5 * GAME_TRIANGLES { Level::Warn } else { Level::Note }, total, true, format!("It has {} triangles. A game character has about {} or fewer.", grouped(total), grouped(GAME_TRIANGLES)));
    }
    let tall = frame.tall;
    if !(1.35..2.3).contains(&tall) && !skin_meshes(figure, parts).is_empty() {
        r.whole("height", Level::Note, 1, false, format!("It is {tall:.2} m tall. Set the height if that is wrong."));
    }
    for (k, n) in figure.notes.iter().enumerate() {
        r.out.push(Finding { id: format!("read-{k}"), level: Level::Note, count: 1, text: n.clone(), fix: false, mesh: None });
    }
    r.out.sort_by(|a, b| b.level.cmp(&a.level));
    r.out
}

fn surface(r: &mut Report, frame: &Frame, i: usize, part: Part) {
    let m = &r.figure.meshes[i];
    let shell = topo::shell(&m.positions, &m.triangles);
    let mut at = vec![Vec3::ZERO; shell.weld.count];
    for (v, g) in shell.weld.of.iter().enumerate() {
        at[*g as usize] = Vec3::from(m.positions[v]);
    }
    let dead = shell.thin.len() + shell.twins.len();
    if dead * 4000 > m.triangles.len() {
        r.mesh("degenerate", i, Level::Note, dead, true, format!("{} no size or lie twice in the same place.", many(dead, "triangle has", "triangles have")));
    }
    let same = repeated(r.figure, i);
    if same * 50 > m.positions.len() {
        r.mesh("weld", i, Level::Note, same, true, format!("{} stored twice, so the surface is heavier than it need be.", many(same, "point is", "points are")));
    }
    let cloth = part == Part::Garment;
    let skin = matches!(part, Part::Body | Part::Head);
    let cracks = if skin || cloth { crack_pairs(&shell, &at, &m.triangles, frame.tall) } else { Vec::new() };
    if !cracks.is_empty() {
        r.mesh("cracks", i, Level::Warn, cracks.len(), true, format!("the surface is split by thin cracks at {}.", many(cracks.len(), "point", "points")));
    }
    if skin && !shell.open.is_empty() && !m.trimmed {
        let two = (0..r.figure.meshes.len()).any(|k| k != i && r.parts.iter().any(|g| g.mesh == k && matches!(g.part, Part::Body | Part::Head)));
        let (edges, loops, place) = places(&shell.open, &at, frame, &|w| !(r.has_eyes && w.ends_with("eye")) && !(two && w.ends_with("neck")));
        if edges > 0 {
            r.mesh("holes", i, Level::Warn, edges, false, format!("the surface is open along {} in {}: {place}.", many(edges, "edge", "edges"), many(loops, "place", "places")));
        }
    }
    if shell.crowded.len() > 3 * shell.twins.len() + 2 {
        let (edges, _, place) = places(&shell.crowded, &at, frame, &|_| true);
        let level = if edges * 1000 > m.triangles.len() { Level::Warn } else { Level::Note };
        r.mesh("crowded", i, level, edges, false, format!("{} more than two faces, at {place}.", many(edges, "edge joins", "edges join")));
    }
    let wrong = wrong_way(m, &shell, &at).count;
    if wrong * 1000 > m.triangles.len() && (wrong > 8 || m.triangles.len() < 200) {
        let level = if wrong * 100 > m.triangles.len() { Level::Warn } else { Level::Note };
        r.mesh("flipped", i, level, wrong, true, format!("{} the wrong way, so parts may look like holes.", many(wrong, "face points", "faces point")));
    }
    if m.normals.len() != m.positions.len() {
        r.mesh("normals", i, Level::Warn, m.positions.len(), true, "it has no shading directions, so it would look broken.".into());
    }
    let drawn = m.material.is_some_and(|k| r.figure.materials[k].base_texture.is_some());
    if m.uvs.len() != m.positions.len() && (skin || cloth || drawn) {
        r.mesh("uvs", i, if drawn { Level::Bad } else { Level::Note }, 1, false, "it has no flat map (UVs), so no picture can be laid on it. FormSurface can make one.".into());
    }
}

pub(crate) fn repeated(figure: &Figure, mesh: usize) -> usize {
    let m = &figure.meshes[mesh];
    let map = same_points(m);
    map.iter().enumerate().filter(|(i, t)| **t as usize != *i).count()
}

pub(crate) fn same_points(m: &crate::FigMesh) -> Vec<u32> {
    let mut seen: topo::QuickMap<([u32; 3], [u32; 3], [u32; 2], [u32; 2], [u32; 4], [u16; 4]), u32> = topo::QuickMap::default();
    let moved = {
        let mut f = vec![0u64; m.positions.len()];
        for (k, s) in m.morphs.iter().enumerate() {
            for (v, d) in s.vertices.iter().zip(&s.deltas) {
                let b = topo::key(d);
                let h = (k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((b[0] as u64) << 32 | b[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ (b[2] as u64);
                f[*v as usize] = f[*v as usize].rotate_left(7) ^ h.wrapping_mul(0x1656_67B1_9E37_79F9);
            }
        }
        f
    };
    (0..m.positions.len())
        .map(|v| {
            let bits = |x: Option<&[f32; 3]>| x.map_or([0; 3], topo::key);
            let two = |x: Option<&[f32; 2]>| x.map_or([0; 2], |u| u.map(f32::to_bits));
            let mut four = m.colours.get(v).map_or([0; 4], |c| c.map(f32::to_bits));
            four[3] ^= (moved[v] >> 32) as u32;
            four[2] ^= moved[v] as u32;
            *seen.entry((topo::key(&m.positions[v]), bits(m.normals.get(v)), two(m.uvs.get(v)), two(m.uvs1.get(v)), four, m.joints.get(v).copied().unwrap_or([0; 4]))).or_insert(v as u32)
        })
        .collect()
}

pub(crate) fn crack_pairs(shell: &Shell, at: &[Vec3], triangles: &[[u32; 3]], tall: f32) -> Vec<(u32, u32)> {
    let reach = 2e-5 * tall;
    let mut joined: topo::QuickMap<(u32, u32), ()> = topo::QuickMap::default();
    for t in triangles {
        let g = t.map(|v| shell.weld.of[v as usize]);
        for k in 0..3 {
            let (a, b) = (g[k], g[(k + 1) % 3]);
            if (at[a as usize] - at[b as usize]).length_squared() < 4.0 * reach * reach {
                joined.insert((a.min(b), a.max(b)), ());
            }
        }
    }
    let mut rim: Vec<u32> = shell.open.iter().flat_map(|e| [e.a, e.b]).collect();
    rim.sort_unstable();
    rim.dedup();
    let cell = |p: Vec3| (p / reach).floor().as_ivec3();
    let mut grid: topo::QuickMap<[u32; 3], Vec<u32>> = topo::QuickMap::default();
    for v in &rim {
        let c = cell(at[*v as usize]);
        grid.entry([c.x as u32, c.y as u32, c.z as u32]).or_default().push(*v);
    }
    let mut out = Vec::new();
    for v in &rim {
        let c = cell(at[*v as usize]);
        let mut best: Option<(f32, u32)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = grid.get(&[(c.x.wrapping_add(dx)) as u32, (c.y.wrapping_add(dy)) as u32, (c.z.wrapping_add(dz)) as u32]) else { continue };
                    for w in list.iter().filter(|w| **w < *v) {
                        let d = (at[*w as usize] - at[*v as usize]).length();
                        if d <= reach && best.is_none_or(|b| d < b.0) && !joined.contains_key(&(*w, *v)) {
                            best = Some((d, *w));
                        }
                    }
                }
            }
        }
        if let Some((_, w)) = best {
            out.push((*v, w));
        }
    }
    out
}

fn skeleton(r: &mut Report, joints: &JointMap, parts: &[Guess]) {
    let figure = r.figure;
    if figure.joints.is_empty() {
        r.whole("no-skeleton", Level::Bad, 1, false, "It has no skeleton, so it cannot be posed yet. FormRig can add one.".into());
        return;
    }
    let loose = (0..figure.meshes.len()).filter(|m| !figure.meshes[*m].skinned()).count();
    if loose > 0 {
        r.whole("loose", Level::Warn, loose, false, format!("{} not held by the skeleton and will stay behind when it moves.", many(loose, "part is", "parts are")));
    }
    if !joints.complete() {
        let missing = ["hips", "spine", "head", "leftUpperLeg", "leftLowerLeg", "leftFoot", "rightUpperLeg", "rightLowerLeg", "rightFoot", "leftUpperArm", "leftLowerArm", "leftHand", "rightUpperArm", "rightLowerArm", "rightHand"]
            .iter()
            .filter(|n| joints.get(n).is_none())
            .count();
        r.whole("joints", Level::Bad, missing, false, format!("{} not found. Choose them in the list of joints.", many(missing, "main joint was", "main joints were")));
    }
    let free = joints.found.iter().filter(|m| m.name != "hips" && figure.joints[m.joint].limits.is_none()).count();
    if free > 0 {
        r.whole("limits", Level::Warn, free, false, format!("{} no bending range, so a pose can bend them too far.", many(free, "joint has", "joints have")));
    }
    let skins = skin_meshes(figure, parts);
    if !skins.is_empty() && joints.complete() {
        let world = figure.rest_world();
        let tall = figure.height().max(0.1);
        let helped = LIMB_BENDS.iter().filter_map(|n| joints.get(n)).filter(|j| {
            let c = world[*j].w_axis.truncate();
            skins.iter().any(|m| {
                let m = &figure.meshes[*m];
                m.morphs.iter().any(|s| s.vertices.iter().any(|v| (Vec3::from(m.positions[*v as usize]) - c).length() < 0.02 * tall))
            })
        });
        if helped.count() == 0 {
            r.whole("correctives", Level::Note, 1, false, "No shape keeps the elbows, knees, knuckles and toes full when they bend.".into());
        }
    }
}

fn face(r: &mut Report, frame: &Frame, parts: &[Guess], joints: &JointMap) {
    let figure = r.figure;
    let of = |p: Part| (0..figure.meshes.len()).filter(|m| part_of(parts, *m) == p).collect::<Vec<_>>();
    let skins = skin_meshes(figure, parts);
    if !skins.is_empty() && skins.iter().all(|m| figure.meshes[*m].morphs.len() < 4) {
        r.whole("no-face-shapes", Level::Warn, 1, false, "The face has no shapes, so it cannot blink, smile or talk yet.".into());
    }
    let eyes = of(Part::Eye);
    if !eyes.is_empty() {
        let wet = eyes.iter().any(|m| figure.meshes[*m].material.is_some_and(|k| {
            let m = &figure.materials[k];
            m.clearcoat > 0.1 || m.transmission > 0.1 || m.alpha == Alpha::Blend
        }));
        if !wet {
            r.whole("dry-eyes", Level::Note, eyes.len(), false, "The eyes are plain balls with a picture. They have no clear layer, no tear line and no wet shine.".into());
        }
    } else if joints.get("leftEye").is_none() && !skins.is_empty() {
        r.whole("no-eyes", Level::Warn, 1, false, "No separate eyes were found, so they cannot look around.".into());
    }
    let teeth = of(Part::Teeth);
    let line = if figure.joints.is_empty() { mid_line(figure, frame, &skins) } else { frame.head.x };
    for m in &teeth {
        let mesh = &figure.meshes[*m];
        let n = topo::shell(&mesh.positions, &mesh.triangles).pieces;
        if n < 4 {
            r.mesh("teeth-strip", *m, Level::Note, n, false, "the teeth are one solid strip, not separate teeth.".into());
        }
    }
    let mut off = Vec::new();
    for m in teeth.iter().chain(&of(Part::Tongue)) {
        if let Some((c, s)) = figure.meshes[*m].centre_and_size() {
            let d = (c[0] - line) * 1000.0;
            if d.abs() > 1.0 * frame.tall / 1.7 && s[0] > 0.01 * frame.tall {
                off.push((*m, d));
            }
        }
    }
    if let Some((a, b)) = off.iter().map(|o| o.1.abs()).fold(None, |x: Option<(f32, f32)>, d| Some(x.map_or((d, d), |(a, b)| (a.min(d), b.max(d))))) {
        let names = off.iter().map(|o| figure.meshes[o.0].name.as_str()).collect::<Vec<_>>().join(", ");
        let amount = if b - a < 0.15 { format!("{b:.1}") } else { format!("{a:.1} to {b:.1}") };
        r.whole("off-centre", Level::Note, off.len(), false, format!("The inside of the mouth sits {amount} mm off the middle of the face ({names})."));
    }
}

fn mid_line(figure: &Figure, frame: &Frame, skins: &[usize]) -> f32 {
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for m in skins {
        for p in &figure.meshes[*m].positions {
            if p[1] > frame.head.y && (p[0] - frame.head.x).abs() < 0.12 * frame.tall {
                lo = lo.min(p[0]);
                hi = hi.max(p[0]);
            }
        }
    }
    if lo < hi { (lo + hi) * 0.5 } else { frame.head.x }
}

fn clothes(r: &mut Report, frame: &Frame, parts: &[Guess]) {
    let figure = r.figure;
    let worn: Vec<usize> = (0..figure.meshes.len()).filter(|m| part_of(parts, *m) == Part::Garment).collect();
    if worn.is_empty() {
        return;
    }
    let skin = skin_of(figure, parts);
    let cover = Cover::of(figure, parts);
    for &i in &worn {
        let m = &figure.meshes[i];
        let shares = frame.shares(m);
        let shoe = shares[Region::Foot as usize] > 0.6;
        if let Some(s) = &skin {
            let (mut under, mut deep, mut place) = (0usize, 0.0f32, Vec3::ZERO);
            for p in &m.positions {
                let p = Vec3::from(*p);
                if let Some((d, _, _)) = s.depth(p, 0.02 * frame.tall).filter(|d| d.0 > 0.0006 * frame.tall) {
                    under += 1;
                    if d > deep {
                        (deep, place) = (d, p);
                    }
                }
            }
            if under * 3000 > m.positions.len() {
                let level = if under * 50 > m.positions.len() && !shoe { Level::Warn } else { Level::Note };
                r.mesh("under-skin", i, level, under, !shoe, format!("{} under the skin, up to {:.1} mm, at {}.", many(under, "point is", "points are"), deep * 1000.0, frame.near(place)));
            }
        }
        if let Some((share, thick)) = thickness(figure, i, frame.tall) {
            let mm = thick * 1000.0;
            if share < 0.35 {
                r.mesh("one-sided", i, Level::Warn, 1, false, "it is a single sheet with no inner side, so it looks paper-thin and can vanish from behind.".into());
            } else if mm > 2.2 * frame.tall / 1.6 && !shoe {
                r.mesh("thick", i, Level::Note, 1, false, format!("the cloth is {mm:.1} mm thick. A real T-shirt is about 1 mm."));
            }
        }
        let first = m.influences(0).max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        if first.is_some() && m.skinned() && (0..m.positions.len()).step_by((m.positions.len() / 2000).max(1)).all(|v| m.influences(v).all(|x| Some(x.0) == first || x.1 < 0.02)) {
            r.mesh("one-joint", i, Level::Note, 1, false, "it is fixed to one joint like a hard shell, so it cannot hang or fold.".into());
        }
        let normals = normals_of(figure, i);
        let step = (m.positions.len() / 800).max(1);
        let (mut hidden, mut tried) = (0, 0);
        for v in (0..m.positions.len()).step_by(step) {
            let (p, n) = (Vec3::from(m.positions[v]), Vec3::from(normals[v]));
            if skin.as_ref().and_then(|s| s.depth(p, 0.04 * frame.tall)).is_some_and(|d| d.2.dot(n) < 0.0) {
                continue;
            }
            tried += 1;
            hidden += usize::from(cover.hides(i, p, n, frame.tall, true));
        }
        let share = hidden as f32 / tried.max(1) as f32;
        if share > 0.6 && m.triangles.len() > 2 * HIDDEN_TRIANGLES {
            r.mesh("hidden", i, Level::Warn, m.triangles.len(), true, format!("it is hidden under other clothes ({:.0} percent of it) but has {} triangles.", share * 100.0, grouped(m.triangles.len())));
        }
    }
    for i in skin_meshes(figure, parts) {
        let m = &figure.meshes[i];
        if m.trimmed || m.triangles.len() < 2000 {
            continue;
        }
        let normals = normals_of(figure, i);
        let step = (m.positions.len() / 3000).max(1);
        let list: Vec<usize> = (0..m.positions.len()).step_by(step).collect();
        let n = list.iter().filter(|v| cover.hides(i, Vec3::from(m.positions[**v]), Vec3::from(normals[**v]), frame.tall, false)).count();
        let share = n as f32 / list.len() as f32;
        if share > 0.1 {
            let count = (share * m.triangles.len() as f32) as usize;
            r.mesh("hidden-skin", i, Level::Note, count, true, format!("about {:.0} percent of the skin is always covered by clothes. Leaving it out makes it lighter and stops it poking through, but then the clothes cannot be taken off.", share * 100.0));
        }
    }
}

fn hair(r: &mut Report, parts: &[Guess]) {
    let figure = r.figure;
    let (mut pieces, mut triangles, mut names) = (0, 0, Vec::new());
    for (i, m) in figure.meshes.iter().enumerate() {
        if part_of(parts, i) != Part::Hair {
            continue;
        }
        let shell = topo::shell(&m.positions, &m.triangles);
        if shell.pieces > 0 && m.triangles.len() / shell.pieces > 300 {
            pieces += shell.pieces;
            triangles += m.triangles.len();
            names.push(m.name.as_str());
        }
    }
    if pieces > 0 {
        r.whole("solid-hair", Level::Warn, pieces, false, format!("The hair is {} ({} triangles in {}), not separate hairs. It can be turned into strands.", many(pieces, "solid piece", "solid pieces"), grouped(triangles), names.join(", ")));
    }
}

fn drawn(r: &mut Report, frame: &Frame, parts: &[Guess], joints: &JointMap, pictures: &dyn Fn(usize) -> Option<Picture>) {
    let figure = r.figure;
    for (i, m) in figure.meshes.iter().enumerate() {
        let part = part_of(parts, i);
        let skin = matches!(part, Part::Body | Part::Head);
        if skin && m.uvs.len() == m.positions.len() {
            let gaps = uv_gaps(figure, i, joints, 2048);
            if !gaps.is_empty() {
                let big: Vec<&crate::Gap> = gaps.iter().filter(|g| g.pixels >= 400).collect();
                let mut words: Vec<&str> = Vec::new();
                for g in &big {
                    if !words.contains(&g.place.as_str()) {
                        words.push(&g.place);
                    }
                }
                let tail = if big.is_empty() { String::new() } else { format!(" {} large, by {}.", many(big.len(), "is", "are"), words.join(", ")) };
                r.mesh("uv-gaps", i, Level::Note, gaps.len(), false, format!("its flat map has {} inside it at 2048 pixels.{tail}", many(gaps.len(), "gap", "gaps")));
            }
        }
        let Some(picture) = m.material.and_then(|k| figure.materials[k].base_texture).filter(|_| skin || part == Part::Garment).and_then(|t| pictures(t.image)) else { continue };
        let seams = colour_seams(figure, i, &picture, if skin { 8 } else { 16 });
        if seams.changed > 0 {
            let place = seams.at.first().map(|p| frame.near(Vec3::from(*p))).unwrap_or_default();
            let level = if seams.changed * 100 > seams.points { Level::Warn } else { Level::Note };
            r.mesh("colour-seams", i, level, seams.changed, false, format!("the colour jumps at {} of {} seam points, by up to {} of 255, worst at {place}.", grouped(seams.changed), grouped(seams.points), seams.worst));
        }
        if skin {
            if let Some(s) = flat_below(figure, i, frame, &picture).filter(|s| *s < 2.5) {
                r.mesh("flat-skin", i, Level::Note, 1, false, format!("the skin below the face is one flat colour (it varies by {s:.1} of 255)."));
            }
        }
    }
}

pub fn clothes_in_clips(figure: &Figure, parts: &[Guess], joints: &JointMap, moments: usize) -> Vec<ClipDepth> {
    let skins = skin_meshes(figure, parts);
    let worn: Vec<usize> = (0..figure.meshes.len()).filter(|m| matches!(part_of(parts, *m), Part::Garment | Part::Accessory) && figure.meshes[*m].skinned()).collect();
    if skins.is_empty() || worn.is_empty() {
        return Vec::new();
    }
    let frame = Frame::of(figure, joints);
    let moments = moments.clamp(1, 60);
    let mut out = Vec::new();
    for (c, clip) in figure.clips.iter().enumerate() {
        let mut worst: Vec<Option<ClipDepth>> = vec![None; worn.len()];
        for k in 0..moments {
            let t = clip.seconds * (k as f32 + 0.5) / moments as f32;
            let pose = figure.pose(Some(c), t);
            let (mut at, mut tris) = (Vec::new(), Vec::new());
            for i in &skins {
                let base = at.len() as u32;
                at.extend(figure.meshes[*i].posed(&pose, *i));
                tris.extend(figure.meshes[*i].triangles.iter().map(|t| t.map(|v| v + base)));
            }
            let skin = Skin::of(&at, &tris);
            for (slot, i) in worst.iter_mut().zip(&worn) {
                let m = &figure.meshes[*i];
                let placed = m.posed(&pose, *i);
                let (mut deep, mut who, mut points, mut checked) = (0.0f32, 0usize, 0usize, 0usize);
                for v in (0..placed.len()).step_by(3) {
                    checked += 1;
                    if let Some((d, _, _)) = skin.depth(Vec3::from(placed[v]), 0.03 * frame.tall).filter(|d| d.0 > 0.001) {
                        points += 1;
                        if d > deep {
                            (deep, who) = (d, v);
                        }
                    }
                }
                if deep > 0.001 && slot.as_ref().is_none_or(|s| deep * 1000.0 > s.deepest_mm) {
                    let place = frame.near(Vec3::from(m.positions[who]));
                    let text = format!("{} sinks up to {:.0} mm into the skin in {}, at {place}.", m.name, deep * 1000.0, clip.name);
                    *slot = Some(ClipDepth { clip: c, mesh: *i, deepest_mm: deep * 1000.0, seconds: t, points, checked, place, text });
                }
            }
        }
        out.extend(worst.into_iter().flatten());
    }
    out.sort_by(|a, b| b.deepest_mm.total_cmp(&a.deepest_mm));
    out
}
