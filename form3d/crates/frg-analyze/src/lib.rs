mod fixes;
mod geom;
mod orient;

use frg_core::Document;
use glam::Vec3;

pub use fixes::{fix_degenerate, fix_facing, fix_merge, fix_origin, fix_scale, fix_up, unit_factor, Problem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Up {
    Y,
    Z,
}

impl Up {
    pub fn as_str(self) -> &'static str {
        match self {
            Up::Y => "y",
            Up::Z => "z",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    PlusZ,
    MinusZ,
    PlusX,
    MinusX,
    Unknown,
}

impl Facing {
    pub fn as_str(self) -> &'static str {
        match self {
            Facing::PlusZ => "+z",
            Facing::MinusZ => "-z",
            Facing::PlusX => "+x",
            Facing::MinusX => "-x",
            Facing::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Body,
    Eye,
    Teeth,
    Tongue,
    Hair,
    Prop,
    Unknown,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Body => "body",
            Kind::Eye => "eye",
            Kind::Teeth => "teeth",
            Kind::Tongue => "tongue",
            Kind::Hair => "hair",
            Kind::Prop => "prop",
            Kind::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    pub index: usize,
    pub mesh: String,
    pub vertices: usize,
    pub triangles: usize,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub closed: bool,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub code: &'static str,
    pub message: String,
    pub fix: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Symmetry {
    pub axis: &'static str,
    pub error: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub components: Vec<Component>,
    pub open_edges: usize,
    pub non_manifold_edges: usize,
    pub degenerate: usize,
    pub duplicate_vertices: usize,
    pub height_m: f32,
    pub unit_hint: &'static str,
    pub facing: Facing,
    pub up: Up,
    pub origin_offset: [f32; 3],
    pub symmetry: Symmetry,
    pub pose: &'static str,
    pub arm_angle_deg: Option<f32>,
    pub issues: Vec<Issue>,
}

fn unit_of(height: f32) -> &'static str {
    if (58.0..82.0).contains(&height) {
        "in"
    } else if height >= 400.0 {
        "mm"
    } else if height >= 12.0 {
        "cm"
    } else {
        "m"
    }
}

fn axis_name(axis: usize) -> &'static str {
    ["x", "y", "z"][axis.min(2)]
}

fn name_kind(name: &str) -> Option<Kind> {
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["lash", "brow", "hair", "beard", "mustache", "moustache", "fur"]) {
        Some(Kind::Hair)
    } else if has(&["eye", "iris", "pupil", "cornea"]) {
        Some(Kind::Eye)
    } else if has(&["teeth", "tooth", "gum"]) {
        Some(Kind::Teeth)
    } else if has(&["tongue"]) {
        Some(Kind::Tongue)
    } else if has(&["prop", "weapon", "sword", "gun", "shield"]) {
        Some(Kind::Prop)
    } else if has(&["body", "skin", "surface", "torso"]) {
        Some(Kind::Body)
    } else {
        None
    }
}

fn mesh_label(doc: &Document, mi: usize) -> String {
    let mut label = doc.meshes[mi].name.to_lowercase();
    for node in doc.nodes.iter().filter(|n| n.meshes.contains(&mi)) {
        label.push(' ');
        label.push_str(&node.name.to_lowercase());
    }
    label
}

struct Raw {
    mesh: usize,
    piece: geom::Piece,
}

fn guess_kind(raw: &Raw, label: &str, main: &Raw, f: &orient::Frame, core_min: usize) -> Kind {
    if let Some(k) = name_kind(label) {
        return k;
    }
    let height = f.top - f.floor;
    let (lo, hi) = (raw.piece.min, raw.piece.max);
    let centre = 0.5 * (lo + hi);
    let size = hi - lo;
    let reach = 0.1 * height;
    let inside = (0..3).all(|a| centre[a] >= main.piece.min[a] - reach && centre[a] <= main.piece.max[a] + reach);
    let rel = (centre[f.up] - f.floor) / height;
    let sphericity = size.min_element() / size.max_element().max(1e-12);
    if raw.piece.triangles * 4 >= main.piece.triangles || (raw.piece.triangles >= core_min && inside) {
        return Kind::Body;
    }
    if !inside || rel < -0.02 {
        return Kind::Prop;
    }
    if rel > 0.8 && size.length() < 0.08 * height && sphericity > 0.5 {
        return Kind::Eye;
    }
    if rel > 0.85 && size.length() >= 0.1 * height && raw.piece.open > 0 {
        return Kind::Hair;
    }
    Kind::Unknown
}

pub fn check(doc: &Document) -> Report {
    let world = geom::world_points(doc);
    let all: Vec<&Vec<Vec3>> = world.iter().collect();
    let diag = geom::diagonal(&all.iter().flat_map(|v| v.iter().copied()).collect::<Vec<Vec3>>());
    let eps = geom::WELD * diag;
    let floor = geom::area_floor(diag);

    let (mut open, mut non_manifold, mut degenerate, mut duplicates, mut raw_open) = (0, 0, 0, 0, 0);
    let mut raws: Vec<Raw> = Vec::new();
    let mut welded_open = 0;
    for (mi, mesh) in doc.meshes.iter().enumerate() {
        let points = &world[mi];
        let ids = geom::weld(points, eps);
        let topo = geom::topology(mesh, points, &ids, floor);
        open += topo.open;
        non_manifold += topo.non_manifold;
        degenerate += topo.degenerate;
        welded_open += geom::open_edges(&mesh.indices, &ids);
        let own = fixes::mesh_ids(mesh);
        duplicates += mesh.positions.len() - fixes::dedupe(mesh, &own).1;
        let identity: Vec<u32> = (0..mesh.positions.len() as u32).collect();
        raw_open += geom::open_edges(&mesh.indices, &identity);
        raws.extend(topo.pieces.into_iter().map(|piece| Raw { mesh: mi, piece }));
    }

    let max_tris = raws.iter().map(|r| r.piece.triangles).max().unwrap_or(0);
    let core_min = (max_tris as f32 * 0.03).ceil() as usize;
    let core: Vec<Vec3> = {
        let mut keep = vec![false; doc.meshes.len()];
        for r in raws.iter().filter(|r| r.piece.triangles >= core_min.max(1)) {
            keep[r.mesh] = true;
        }
        let mut pts = Vec::new();
        for (mi, m) in doc.meshes.iter().enumerate() {
            if keep[mi] {
                let used: Vec<bool> = {
                    let mut u = vec![false; world[mi].len()];
                    for i in &m.indices {
                        if let Some(x) = u.get_mut(*i as usize) {
                            *x = true;
                        }
                    }
                    u
                };
                pts.extend(world[mi].iter().zip(used).filter(|(_, u)| *u).map(|(p, _)| *p));
            }
        }
        pts
    };

    let frame = orient::frame(&core);
    let empty = Report {
        components: Vec::new(),
        open_edges: 0,
        non_manifold_edges: 0,
        degenerate: 0,
        duplicate_vertices: 0,
        height_m: 0.0,
        unit_hint: "m",
        facing: Facing::Unknown,
        up: Up::Y,
        origin_offset: [0.0; 3],
        symmetry: Symmetry { axis: "x", error: 0.0 },
        pose: "other",
        arm_angle_deg: None,
        issues: Vec::new(),
    };
    let Some(f) = frame else { return empty };

    let main_index = raws.iter().enumerate().max_by_key(|(_, r)| r.piece.triangles).map(|(i, _)| i).unwrap_or(0);
    let components: Vec<Component> = raws
        .iter()
        .enumerate()
        .map(|(index, r)| Component {
            index,
            mesh: doc.meshes[r.mesh].name.clone(),
            vertices: r.piece.vertices,
            triangles: r.piece.triangles,
            min: r.piece.min.to_array(),
            max: r.piece.max.to_array(),
            closed: r.piece.open == 0,
            kind: guess_kind(r, &mesh_label(doc, r.mesh), &raws[main_index], &f, core_min),
        })
        .collect();

    let height = f.top - f.floor;
    let up = if f.up == 2 { Up::Z } else { Up::Y };
    let facing = match (up, f.facing, f.face) {
        (Up::Y, Some(s), 2) => {
            if s > 0.0 {
                Facing::PlusZ
            } else {
                Facing::MinusZ
            }
        }
        (Up::Y, Some(s), 0) => {
            if s > 0.0 {
                Facing::PlusX
            } else {
                Facing::MinusX
            }
        }
        _ => Facing::Unknown,
    };
    let mut offset = [0.0f32; 3];
    offset[f.lat] = f.plane;
    offset[f.up] = f.floor;
    offset[f.face] = f.foot_face;

    let body: Vec<Vec3> = {
        let mut pts = Vec::new();
        for (mi, m) in doc.meshes.iter().enumerate() {
            let ok = components.iter().any(|c| c.mesh == m.name && c.kind != Kind::Prop);
            if ok {
                pts.extend(world[mi].iter().copied());
            }
        }
        pts
    };
    let arm = orient::arm_angle(if body.is_empty() { &core } else { &body }, &f);
    let pose = match arm {
        Some(a) if a.abs() <= 14.0 => "T",
        Some(a) if a > 14.0 && a <= 62.0 => "A",
        _ => "other",
    };

    let unit_hint = unit_of(height);
    let mut issues = Vec::new();
    if up == Up::Z {
        issues.push(Issue { code: "up_z", message: "The model is Z up. FormRig works Y up.".into(), fix: Some("up") });
    }
    if unit_hint != "m" {
        let factor = unit_factor(unit_hint).unwrap_or(1.0);
        issues.push(Issue { code: "units", message: format!("Height is {height:.1} units, which looks like {unit_hint}. Scale by {factor} to get metres."), fix: Some("scale") });
    }
    if up == Up::Y {
        match facing {
            Facing::PlusZ => {}
            Facing::Unknown => issues.push(Issue { code: "facing_unknown", message: "Could not tell which way the model faces.".into(), fix: None }),
            other => issues.push(Issue { code: "facing", message: format!("The model faces {}. FormRig expects +z.", other.as_str()), fix: Some("facing") }),
        }
        if offset[f.up].abs() > 0.01 * height || offset[f.lat].abs() > 0.03 * height || offset[f.face].abs() > 0.08 * height {
            issues.push(Issue {
                code: "origin",
                message: format!("The feet centre is at ({:.3}, {:.3}, {:.3}), not the world origin.", offset[0], offset[1], offset[2]),
                fix: Some("origin"),
            });
        }
    }
    if duplicates > 0 && raw_open > welded_open {
        issues.push(Issue { code: "unwelded", message: format!("{duplicates} duplicate vertices leave {} edges open.", raw_open - welded_open), fix: Some("merge") });
    }
    if degenerate > 0 {
        issues.push(Issue { code: "degenerate", message: format!("{degenerate} triangles have no area."), fix: Some("degenerate") });
    }
    if open > 0 {
        issues.push(Issue { code: "open_edges", message: format!("{open} open edges."), fix: None });
    }
    if non_manifold > 0 {
        issues.push(Issue { code: "non_manifold", message: format!("{non_manifold} edges are shared by more than two triangles."), fix: None });
    }
    if f.sym_error > 0.02 {
        issues.push(Issue { code: "asymmetric", message: format!("Mirror error is {:.1}% of the height; marker mirroring may be off.", f.sym_error * 100.0), fix: None });
    }
    if pose == "other" {
        issues.push(Issue { code: "pose", message: "The pose is neither T nor A; marker guessing works best from one of those.".into(), fix: None });
    }

    Report {
        components,
        open_edges: open,
        non_manifold_edges: non_manifold,
        degenerate,
        duplicate_vertices: duplicates,
        height_m: height,
        unit_hint,
        facing,
        up,
        origin_offset: offset,
        symmetry: Symmetry { axis: axis_name(f.lat), error: f.sym_error },
        pose,
        arm_angle_deg: arm,
        issues,
    }
}
