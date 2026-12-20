mod cloth;
mod comp;
mod post;
mod refine;
mod rigid;
mod skel;
mod surf;
mod voxel;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use frg_analyze::Kind;
use frg_core::{Document, SkinSet, Stage};
use glam::{Mat3, Mat4, Vec3};

use comp::Comp;
use skel::Skel;
use voxel::Sparse;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Voxel,
    Closest,
    Hierarchy,
    Heat,
}

impl Method {
    pub fn parse(text: &str) -> Option<Method> {
        match text {
            "voxel" => Some(Method::Voxel),
            "closest" => Some(Method::Closest),
            "hierarchy" => Some(Method::Hierarchy),
            "heat" => Some(Method::Heat),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Method::Voxel => "voxel",
            Method::Closest => "closest",
            Method::Hierarchy => "hierarchy",
            Method::Heat => "heat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Body,
    Rigid,
    Cloth,
    Hair,
    Ignore,
}

impl Mode {
    pub fn parse(text: &str) -> Option<Mode> {
        match text {
            "body" => Some(Mode::Body),
            "rigid" => Some(Mode::Rigid),
            "cloth" => Some(Mode::Cloth),
            "hair" => Some(Mode::Hair),
            "ignore" => Some(Mode::Ignore),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Body => "body",
            Mode::Rigid => "rigid",
            Mode::Cloth => "cloth",
            Mode::Hair => "hair",
            Mode::Ignore => "ignore",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Override {
    pub component: usize,
    pub mode: Mode,
    pub joint: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub method: Method,
    pub max_influences: usize,
    pub resolution: usize,
    pub smooth: usize,
    pub prune: f32,
    pub parts: Vec<Override>,
    pub tune: Option<[f32; 5]>,
}

impl Default for Options {
    fn default() -> Self {
        Options { method: Method::Voxel, max_influences: 4, resolution: 256, smooth: 2, prune: 0.01, parts: Vec::new(), tune: None }
    }
}

#[derive(Debug, Clone)]
pub struct PartInfo {
    pub component: usize,
    pub mesh_index: usize,
    pub mesh: String,
    pub vertices: usize,
    pub kind: &'static str,
    pub mode: Mode,
    pub joint: Option<usize>,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct PartReport {
    pub component: usize,
    pub mode: Mode,
    pub vertices: usize,
    pub method: &'static str,
    pub seconds: f64,
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BindReport {
    pub method: Method,
    pub seconds: f64,
    pub per_part: Vec<PartReport>,
    pub warnings: Vec<String>,
}

fn kind_name(k: Kind) -> &'static str {
    k.as_str()
}

type Slot = Option<(Vec<Sparse>, PartReport)>;

#[allow(clippy::needless_range_loop)]
pub fn flatten(doc: &mut Document) {
    let world = doc.world_matrices();
    let mut done = vec![false; doc.meshes.len()];
    for ni in 0..doc.nodes.len() {
        if doc.nodes[ni].meshes.is_empty() {
            continue;
        }
        let m = world[ni];
        let mut moved = false;
        for mi in doc.nodes[ni].meshes.clone() {
            if done[mi] || doc.meshes[mi].skinned() {
                continue;
            }
            done[mi] = true;
            if m.abs_diff_eq(Mat4::IDENTITY, 1e-7) {
                continue;
            }
            moved = true;
            let lin = Mat3::from_mat4(m);
            let normal = lin.inverse().transpose();
            let mesh = &mut doc.meshes[mi];
            mesh.positions.iter_mut().for_each(|p| *p = m.transform_point3(Vec3::from(*p)).to_array());
            mesh.normals.iter_mut().for_each(|v| *v = (normal * Vec3::from(*v)).normalize_or_zero().to_array());
            for morph in mesh.morphs.iter_mut() {
                morph.positions.iter_mut().for_each(|p| *p = (lin * Vec3::from(*p)).to_array());
                morph.normals.iter_mut().for_each(|v| *v = (normal * Vec3::from(*v)).normalize_or_zero().to_array());
            }
        }
        if moved {
            let node = &mut doc.nodes[ni];
            node.translation = [0.0; 3];
            node.rotation = [0.0, 0.0, 0.0, 1.0];
            node.scale = [1.0; 3];
            if let Some(p) = node.parent.take() {
                doc.nodes[p].children.retain(|c| *c != ni);
            }
        }
    }
}

const CLOTH_WORDS: [&str; 20] = ["shirt", "cloth", "jacket", "pants", "trouser", "dress", "coat", "skirt", "hoodie", "cape", "robe", "glove", "shoe", "boot", "sock", "scarf", "sleeve", "jeans", "vest", "hat"];

fn near_fraction(a: &Comp, b: &Comp, radius: f32) -> f32 {
    let lo = b.min - Vec3::splat(radius);
    let hi = b.max + Vec3::splat(radius);
    if a.max.cmplt(lo).any() || a.min.cmpgt(hi).any() {
        return 0.0;
    }
    let cell = radius.max(1e-6);
    let key = |p: Vec3| [(p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32];
    let mut grid: std::collections::HashMap<[i32; 3], Vec<Vec3>> = std::collections::HashMap::new();
    for p in &b.pos {
        grid.entry(key(*p)).or_default().push(*p);
    }
    let step = (a.pos.len() / 400).max(1);
    let (mut hit, mut total) = (0, 0);
    for p in a.pos.iter().step_by(step) {
        total += 1;
        let k = key(*p);
        'search: for x in k[0] - 1..=k[0] + 1 {
            for y in k[1] - 1..=k[1] + 1 {
                for z in k[2] - 1..=k[2] + 1 {
                    if grid.get(&[x, y, z]).is_some_and(|l| l.iter().any(|q| (*q - *p).length() <= radius)) {
                        hit += 1;
                        break 'search;
                    }
                }
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        hit as f32 / total as f32
    }
}

fn centre(c: &Comp) -> Vec3 {
    0.5 * (c.min + c.max)
}

fn is_segmented(comps: &[Comp]) -> bool {
    let total: usize = comps.iter().map(|c| c.vertices.len()).sum();
    let largest = comps.iter().map(|c| c.vertices.len()).max().unwrap_or(0);
    comps.iter().filter(|c| c.closed).count() >= 8 && largest * 100 < total * 15
}

fn ball_joint(c: &Comp, skel: &Skel, diag: f32) -> Option<usize> {
    let ext = (c.max - c.min).max_element();
    if !c.closed || ext >= 0.06 * diag || !matches!(c.kind, Kind::Body | Kind::Unknown | Kind::Prop) {
        return None;
    }
    let mid = centre(c);
    let mut best = (f32::INFINITY, 0usize);
    for s in &skel.segs {
        let j = s.joint as usize;
        let d = (skel.pos[j] - mid).length();
        if d < best.0 {
            best = (d, j);
        }
    }
    (best.0 < 0.3 * ext).then_some(best.1)
}

fn suggest(comps: &[Comp], skel: &Skel, diag: f32) -> Vec<PartInfo> {
    let candidates: Vec<usize> = (0..comps.len()).filter(|i| matches!(comps[*i].kind, Kind::Body | Kind::Unknown) && !comps[*i].orphan).collect();
    let radius = 0.03 * diag;
    let segmented = is_segmented(comps);
    let eyes: Vec<usize> = (0..skel.names.len()).filter(|i| skel.lower[*i].contains("eye") && !skel.lower[*i].contains("lid")).collect();
    let jaw = skel.find("jaw");
    let head = skel.find("head");
    comps
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (mode, joint, reason): (Mode, Option<usize>, String) = if c.orphan {
                (Mode::Rigid, Some(skel.nearest_joint(centre(c))), "vertices not used by any triangle".into())
            } else if let Some(j) = ball_joint(c, skel, diag) {
                (Mode::Rigid, Some(j), "small closed piece centred on a joint".into())
            } else if CLOTH_WORDS.iter().any(|w| c.label.contains(w)) {
                (Mode::Cloth, None, "name looks like a garment".into())
            } else {
                match c.kind {
                    Kind::Eye => {
                        let pick = eyes.iter().copied().min_by(|a, b| (skel.pos[*a] - centre(c)).length().total_cmp(&(skel.pos[*b] - centre(c)).length()));
                        match pick.or(head) {
                            Some(j) => (Mode::Rigid, Some(j), if pick.is_some() { "eye follows the nearest eye joint".into() } else { "no eye joint, follows the head".into() }),
                            None => (Mode::Rigid, Some(skel.nearest_joint(centre(c))), "eye, nearest joint".into()),
                        }
                    }
                    Kind::Teeth => {
                        let lower = c.label.contains("lower") || c.label.contains("bottom");
                        match (lower, jaw, head) {
                            (true, Some(j), _) => (Mode::Rigid, Some(j), "lower teeth follow the jaw".into()),
                            (_, _, Some(h)) => (Mode::Rigid, Some(h), "teeth follow the head".into()),
                            _ => (Mode::Rigid, Some(skel.nearest_joint(centre(c))), "teeth, nearest joint".into()),
                        }
                    }
                    Kind::Tongue => match jaw.or(head) {
                        Some(j) => (Mode::Rigid, Some(j), "tongue follows the jaw".into()),
                        None => (Mode::Rigid, Some(skel.nearest_joint(centre(c))), "tongue, nearest joint".into()),
                    },
                    Kind::Hair => {
                        let joint = rigid::hair_root(skel, centre(c)).or(head);
                        (Mode::Hair, joint, "hair root joint with a chain gradient when a chain exists".into())
                    }
                    Kind::Prop => (Mode::Rigid, Some(skel.nearest_joint(centre(c))), "separate prop follows the nearest joint".into()),
                    Kind::Body | Kind::Unknown => {
                        let over = !segmented && candidates.iter().any(|b| *b != i && near_fraction(c, &comps[*b], radius) >= 0.6 && near_fraction(&comps[*b], c, radius) < 0.5);
                        if over {
                            (Mode::Cloth, None, "lies over a larger body part".into())
                        } else {
                            (Mode::Body, None, "welded body component".into())
                        }
                    }
                }
            };
            PartInfo { component: i, mesh_index: c.mesh, mesh: String::new(), vertices: c.vertices.len(), kind: kind_name(c.kind), mode, joint, reason }
        })
        .collect()
}

fn diag_of(comps: &[Comp]) -> f32 {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for c in comps {
        lo = lo.min(c.min);
        hi = hi.max(c.max);
    }
    if lo.x <= hi.x {
        (hi - lo).length()
    } else {
        1.0
    }
}

pub fn parts(doc: &Document) -> Vec<PartInfo> {
    let comps = comp::build(doc);
    let mut out = match Skel::from_document(doc) {
        Some(skel) => suggest(&comps, &skel, diag_of(&comps)),
        None => comps
            .iter()
            .enumerate()
            .map(|(i, c)| PartInfo { component: i, mesh_index: c.mesh, mesh: String::new(), vertices: c.vertices.len(), kind: kind_name(c.kind), mode: Mode::Body, joint: None, reason: "no skeleton yet".into() })
            .collect(),
    };
    for (p, c) in out.iter_mut().zip(&comps) {
        p.mesh = doc.meshes[c.mesh].name.clone();
    }
    out
}

fn finish_all(mut w: Vec<Sparse>, comp: &Comp, opt: &Options, smooth: bool, fallback: u16) -> Vec<Sparse> {
    if smooth {
        w = post::smooth(&w, &comp.adj, opt.smooth);
    }
    for s in w.iter_mut() {
        post::finish_one(s, opt.prune, opt.max_influences, fallback);
    }
    w
}

fn solve_body(c: &Comp, skel: &Skel, opt: &Options, h_global: f32, small_limit: f32, largest: usize) -> (Vec<Sparse>, &'static str, Option<String>) {
    let fallback = skel.nearest_joint(centre(c)) as u16;
    let keep = (opt.max_influences + 2).clamp(6, 10);
    let mut note = None;
    let mut method = opt.method;
    if c.tris.is_empty() && method != Method::Closest {
        method = Method::Closest;
        note = Some("no triangles, closest bone".to_string());
    }
    if method == Method::Heat && !c.closed {
        method = Method::Voxel;
        note = Some("open component, voxel instead of heat".to_string());
    }
    let w: Vec<Sparse> = match method {
        Method::Closest => surf::closest(&c.pos, &skel.segs),
        Method::Hierarchy => surf::hierarchy(&c.pos, skel),
        Method::Heat => surf::heat(c, &skel.segs),
        Method::Voxel => {
            let t = opt.tune.unwrap_or([16.0, 0.5, 3.0, 0.05, 0.0]);
            let params = voxel::Params { bias: t[3], keep, power: t[0], offset: t[1], cull: t[2], rel: t[4] };
            let h = voxel::voxel_size(c.min, c.max, h_global, opt.resolution);
            let mut w = voxel::solve(&c.pos, &c.tris, &skel.segs, h, c.closed, &skel.parent, &params);
            refine::fine_clusters(c, skel, h, opt.resolution, &params, &mut w);
            refine::chain_only(&skel.parent, &mut w);
            let near = surf::closest(&c.pos, &skel.segs);
            let mut empty = 0;
            for (i, s) in w.iter_mut().enumerate() {
                if s.is_empty() {
                    *s = near[i].clone();
                    empty += 1;
                }
            }
            if empty > 0 {
                note = Some(format!("{empty} vertices fell back to the closest bone"));
            }
            w
        }
    };
    let mut w = post::smooth(&w, &c.adj, opt.smooth);
    refine::chain_only(&skel.parent, &mut w);
    refine::bridge(&c.adj, &skel.parent, &mut w, 4, 0.25);
    for s in w.iter_mut() {
        post::finish_one(s, opt.prune, opt.max_influences, fallback);
    }
    if c.closed && (c.max - c.min).max_element() < small_limit && (largest == 0 || c.vertices.len() <= largest) {
        let mut sum: HashMap<u16, f32> = HashMap::new();
        for s in &w {
            for (j, x) in s {
                *sum.entry(*j).or_insert(0.0) += x;
            }
        }
        if let Some((j, _)) = sum.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))) {
            w = vec![vec![(j, 1.0)]; w.len()];
            note = Some("small closed piece bound rigidly to its dominant joint".to_string());
        }
    }
    (w, method.as_str(), note)
}

pub fn bind(doc: &mut Document, opt: &Options) -> Result<BindReport, String> {
    let started = Instant::now();
    let skel = Skel::from_document(doc).ok_or("build or import a skeleton first")?;
    if doc.meshes.is_empty() {
        return Err("there is no mesh to bind".into());
    }
    flatten(doc);
    let comps = comp::build(doc);
    let diag = diag_of(&comps);
    let mut info = suggest(&comps, &skel, diag);
    for o in &opt.parts {
        let Some(p) = info.get_mut(o.component) else { return Err(format!("no component {}", o.component)) };
        if o.joint.is_some_and(|j| j >= skel.names.len()) {
            return Err(format!("no joint {}", o.joint.unwrap_or(0)));
        }
        p.mode = o.mode;
        p.joint = o.joint.or(p.joint);
        p.reason = "set by the caller".into();
    }
    let mut warnings: Vec<String> = Vec::new();
    let cap = opt.max_influences.clamp(1, 8);
    let opt = Options { max_influences: cap, resolution: opt.resolution.clamp(64, 512), smooth: opt.smooth.min(20), prune: opt.prune.clamp(0.0, 0.2), ..opt.clone() };
    let mut extent = Vec3::ZERO;
    {
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (c, p) in comps.iter().zip(&info) {
            if matches!(p.mode, Mode::Body | Mode::Cloth) {
                lo = lo.min(c.min);
                hi = hi.max(c.max);
            }
        }
        if lo.x <= hi.x {
            extent = hi - lo;
        }
    }
    let segmented = is_segmented(&comps);
    let largest_count = comps.iter().map(|c| c.vertices.len()).max().unwrap_or(0);
    let closed_count = comps.iter().filter(|c| c.closed).count();
    let small_limit = if segmented { f32::INFINITY } else { 0.06 * diag };
    if segmented {
        warnings.push(format!("{closed_count} closed pieces and no dominant one: every closed body piece is bound rigidly"));
    }
    let h_global = (extent.max_element() / opt.resolution as f32).max(1e-5);
    let mut results: Vec<Option<(Vec<Sparse>, PartReport)>> = (0..comps.len()).map(|_| None).collect();

    let mut body_ids: Vec<usize> = (0..comps.len()).filter(|i| info[*i].mode == Mode::Body).collect();
    body_ids.sort_by_key(|i| std::cmp::Reverse(comps[*i].pos.len()));
    let slots: Mutex<Vec<Slot>> = Mutex::new((0..comps.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(body_ids.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some(&ci) = body_ids.get(k) else { break };
                let t = Instant::now();
                let (w, method, note) = solve_body(&comps[ci], &skel, &opt, h_global, small_limit, largest_count);
                let report = PartReport { component: ci, mode: Mode::Body, vertices: comps[ci].vertices.len(), method, seconds: t.elapsed().as_secs_f64(), note };
                slots.lock().unwrap()[ci] = Some((w, report));
            });
        }
    });
    for (i, s) in slots.into_inner().unwrap().into_iter().enumerate() {
        if s.is_some() {
            results[i] = s;
        }
    }

    for (ci, c) in comps.iter().enumerate() {
        let p = &info[ci];
        let t = Instant::now();
        let n = c.pos.len();
        let (w, note): (Vec<Sparse>, Option<String>) = match p.mode {
            Mode::Rigid => {
                let j = p.joint.unwrap_or_else(|| skel.nearest_joint(centre(c)));
                if c.orphan {
                    ((0..n).map(|i| vec![(skel.nearest_joint(c.pos[i]) as u16, 1.0)]).collect(), None)
                } else {
                    (vec![vec![(j as u16, 1.0)]; n], None)
                }
            }
            Mode::Hair => {
                let root = p.joint.or_else(|| skel.find("head")).unwrap_or(0);
                (rigid::hair(c, &skel, root), None)
            }
            Mode::Ignore => {
                let old = &doc.meshes[c.mesh];
                let mut rep = vec![0usize; n];
                for (k, l) in c.local.iter().enumerate() {
                    rep[*l as usize] = c.vertices[k] as usize;
                }
                let w = (0..n)
                    .map(|li| {
                        let vi = rep[li];
                        let mut s: Sparse = Vec::new();
                        for set in &old.skin {
                            if let (Some(j), Some(w)) = (set.joints.get(vi), set.weights.get(vi)) {
                                for k in 0..4 {
                                    if w[k] > 0.0 {
                                        s.push((j[k], w[k]));
                                    }
                                }
                            }
                        }
                        if s.is_empty() {
                            s.push((skel.nearest_joint(c.pos[li]) as u16, 1.0));
                        }
                        s
                    })
                    .collect();
                (w, Some("kept the previous weights".to_string()))
            }
            Mode::Body | Mode::Cloth => continue,
        };
        let fallback = skel.nearest_joint(centre(c)) as u16;
        let w = if p.mode == Mode::Hair { finish_all(w, c, &opt, true, fallback) } else { finish_all(w, c, &opt, false, fallback) };
        let report = PartReport { component: ci, mode: p.mode, vertices: c.vertices.len(), method: p.mode.as_str(), seconds: t.elapsed().as_secs_f64(), note };
        results[ci] = Some((w, report));
    }

    let cloth_ids: Vec<usize> = (0..comps.len()).filter(|i| info[*i].mode == Mode::Cloth).collect();
    if !cloth_ids.is_empty() {
        let mut body = cloth::BodyMesh { pos: Vec::new(), tris: Vec::new(), weights: Vec::new() };
        for ci in 0..comps.len() {
            if info[ci].mode != Mode::Body {
                continue;
            }
            let Some((w, _)) = &results[ci] else { continue };
            let base = body.pos.len() as u32;
            body.pos.extend(comps[ci].pos.iter().copied());
            body.weights.extend(w.iter().cloned());
            body.tris.extend(comps[ci].tris.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
        }
        let radius = 0.05 * diag;
        let index = cloth::BodyIndex::new(&body, radius);
        for ci in cloth_ids {
            let c = &comps[ci];
            let t = Instant::now();
            let fallback = |p: Vec3| skel.nearest_joint(p) as u16;
            let out = if body.tris.is_empty() {
                warnings.push(format!("component {ci} is cloth but no body part exists to transfer from"));
                cloth::ClothOut { weights: c.pos.iter().map(|p| vec![(fallback(*p), 1.0)]).collect(), transferred: 0, inpainted: 0, fallback: c.pos.len() }
            } else {
                cloth::transfer(c, &index, radius, fallback)
            };
            let note = Some(format!("{} transferred, {} inpainted, {} closest bone", out.transferred, out.inpainted, out.fallback));
            let w = finish_all(out.weights, c, &opt, true, skel.nearest_joint(centre(c)) as u16);
            let report = PartReport { component: ci, mode: Mode::Cloth, vertices: c.vertices.len(), method: "transfer", seconds: t.elapsed().as_secs_f64(), note };
            results[ci] = Some((w, report));
        }
    }

    let sets = if cap > 4 { 2 } else { 1 };
    let mut skins: Vec<Vec<SkinSet>> = doc
        .meshes
        .iter()
        .map(|m| (0..sets).map(|_| SkinSet { joints: vec![[0; 4]; m.positions.len()], weights: vec![[0.0; 4]; m.positions.len()] }).collect())
        .collect();
    let mut per_part = Vec::new();
    for (ci, r) in results.into_iter().enumerate() {
        let Some((w, report)) = r else { continue };
        let c = &comps[ci];
        for (k, v) in c.vertices.iter().enumerate() {
            let s = &w[c.local[k] as usize];
            for (slot, (j, x)) in s.iter().enumerate().take(sets * 4) {
                skins[c.mesh][slot / 4].joints[*v as usize][slot % 4] = *j;
                skins[c.mesh][slot / 4].weights[*v as usize][slot % 4] = *x;
            }
        }
        if let Some(n) = &report.note {
            if report.mode != Mode::Cloth {
                warnings.push(format!("component {ci}: {n}"));
            }
        }
        per_part.push(report);
    }
    for (mesh, skin) in doc.meshes.iter_mut().zip(skins) {
        mesh.skin = skin;
    }
    for node in doc.nodes.iter_mut() {
        node.skinned = !node.meshes.is_empty();
    }
    doc.rig.stage = Stage::Bound;
    doc.rig.provisional_skin = false;
    warnings.truncate(20);
    Ok(BindReport { method: opt.method, seconds: started.elapsed().as_secs_f64(), per_part, warnings })
}
