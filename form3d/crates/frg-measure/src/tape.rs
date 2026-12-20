use std::collections::BTreeMap;

use frg_body::{BodyModel, Shape};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::cut;

static TAPES: &str = include_str!("../data/tapes.json");

const STEPS: usize = 24;

/// The stages a solve unlocks in order: the frame (height, shoulders, inseam), the torso girths, the limbs, then
/// the hands, wrists and head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Frame,
    Torso,
    Limbs,
    Extremities,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Frame, Group::Torso, Group::Limbs, Group::Extremities];

    pub fn stage(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Group::Frame => "frame",
            Group::Torso => "torso",
            Group::Limbs => "limbs",
            Group::Extremities => "extremities",
        }
    }
}

/// A point on the surface: mesh vertices with weights that sum to one (one vertex, or an edge crossing).
#[derive(Debug, Clone, PartialEq)]
pub struct Sample(pub Vec<(u32, f32)>);

impl Sample {
    pub fn at(&self, positions: &[Vec3]) -> Vec3 {
        self.0.iter().map(|(v, w)| positions[*v as usize] * *w).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Floor to the highest crown vertex: the height the body is pinned to.
    Stature,
    /// A closed section, measured round its convex hull (a tape bridges hollows) or along the section itself.
    Girth { samples: Vec<Sample>, hull: bool, u: Vec3, v: Vec3 },
    /// Straight lengths through surface points in order.
    Path { points: Vec<Sample> },
    /// The height of a surface point above the floor.
    Drop { from: Sample },
}

/// A tape resolved onto one base: fixed surface samples, so its length is a smooth function of the shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Tape {
    pub name: String,
    pub label: String,
    pub group: Group,
    pub kind: Kind,
}

#[derive(Debug, Clone, Deserialize)]
struct Anchor {
    near: String,
    within: f32,
    toward: [f32; 3],
    #[serde(default)]
    midline: Option<f32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Def {
    name: String,
    #[serde(default)]
    label: String,
    group: Option<Group>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    through: Vec<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    axis: Option<[String; 2]>,
    #[serde(default)]
    level: Option<[String; 2]>,
    #[serde(default)]
    at: Option<[f32; 2]>,
    #[serde(default)]
    pick: Option<String>,
    #[serde(default)]
    hull: Option<bool>,
    #[serde(default)]
    only: Option<String>,
    #[serde(default)]
    skip: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Defs {
    format: u32,
    anchors: BTreeMap<String, Anchor>,
    tapes: Vec<Def>,
    #[serde(default)]
    bases: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
}

fn defs(text: &str) -> Result<Defs, String> {
    let d: Defs = serde_json::from_str(text).map_err(|e| format!("tape definitions: {e}"))?;
    if d.format != 1 {
        return Err(format!("tape definitions format {} is not 1", d.format));
    }
    Ok(d)
}

/// The names of the default tapes, in their order.
pub fn default_names() -> Vec<String> {
    defs(TAPES).map(|d| d.tapes.into_iter().map(|t| t.name).collect()).unwrap_or_default()
}

struct Ctx<'a> {
    model: &'a BodyModel,
    positions: &'a [Vec3],
    joints: &'a [Vec3],
    stature: f32,
    top: f32,
}

impl Ctx<'_> {
    fn joint(&self, spec: &str) -> Result<Vec3, String> {
        if spec == "top" {
            let head = self.joint("head")?;
            return Ok(Vec3::new(head.x, self.top, head.z));
        }
        let (role, index) = match spec.split_once(':') {
            Some((r, i)) => (r, i.parse::<usize>().map_err(|_| format!("tape joint {spec}: bad index"))?),
            None => (spec, 0),
        };
        let ids = self.model.role(role).ok_or_else(|| format!("{} has no joint role {role}", self.model.name))?;
        let j = *ids.get(index).ok_or_else(|| format!("{} role {role} has no joint {index}", self.model.name))?;
        Ok(self.joints[j])
    }

    fn anchor(&self, a: &Anchor) -> Result<Sample, String> {
        let c = self.joint(&a.near)?;
        let r = a.within * self.stature;
        let dir = Vec3::from(a.toward).normalize_or_zero();
        let best = self
            .positions
            .iter()
            .enumerate()
            .filter(|(_, p)| p.distance(c) <= r && a.midline.is_none_or(|m| p.x.abs() <= m * self.stature))
            .max_by(|x, y| (*x.1 - c).dot(dir).total_cmp(&(*y.1 - c).dot(dir)).then(y.0.cmp(&x.0)))
            .map(|(i, _)| i as u32)
            .ok_or_else(|| format!("{}: no surface point near {}", self.model.name, a.near))?;
        Ok(Sample(vec![(best, 1.0)]))
    }

    fn subtree(&self, role: &str) -> Result<Vec<usize>, String> {
        let ids = self.model.role(role).ok_or_else(|| format!("{} has no joint role {role}", self.model.name))?;
        Ok((0..self.model.joints.len()).filter(|j| ids.iter().any(|r| self.model.descends_from(*j, *r))).collect())
    }

    fn triangles(&self, only: Option<&str>, skip: &[String]) -> Result<Vec<[u32; 3]>, String> {
        if only.is_none() && skip.is_empty() {
            return Ok(self.model.triangles().to_vec());
        }
        let inside = match only {
            Some(r) => Some(self.subtree(r)?),
            None => None,
        };
        let mut outside = Vec::new();
        for r in skip {
            outside.extend(self.subtree(r)?);
        }
        let keep: Vec<bool> = (0..self.model.vertex_count())
            .map(|v| {
                let j = self.model.influences_of(v).first().map_or(usize::MAX, |x| x.0);
                inside.as_ref().is_none_or(|s| s.contains(&j)) && !outside.contains(&j)
            })
            .collect();
        Ok(self.model.triangles().iter().filter(|t| t.iter().all(|v| keep[*v as usize])).copied().collect())
    }

    fn section(&self, triangles: &[[u32; 3]], point: Vec3, n: Vec3, centre: Vec3, hull: bool) -> Option<(Vec<Sample>, Vec3, Vec3, f32)> {
        let (u, v) = cut::plane_basis(n);
        let flat = |p: Vec3| Vec2::new((p - point).dot(u), (p - point).dot(v));
        let c = flat(centre);
        let mut best: Option<(Vec<Sample>, f32)> = None;
        for lp in cut::loops(self.positions, triangles, point, n) {
            let pts: Vec<Vec3> = lp.iter().map(|s| s.at(self.positions)).collect();
            let flat_pts: Vec<Vec2> = pts.iter().map(|p| flat(*p)).collect();
            if !cut::winds(&flat_pts, c) {
                continue;
            }
            let length = girth(&pts, &flat_pts, hull);
            if best.as_ref().is_none_or(|b| length < b.1) {
                best = Some((lp, length));
            }
        }
        best.map(|(s, l)| (s, u, v, l))
    }
}

fn girth(pts: &[Vec3], flat: &[Vec2], hull: bool) -> f32 {
    let order: Vec<usize> = if hull { cut::hull(flat) } else { (0..pts.len()).collect() };
    (0..order.len()).map(|i| pts[order[i]].distance(pts[order[(i + 1) % order.len()]])).sum()
}

fn merged(def: &Def, over: Option<&serde_json::Value>) -> Result<Def, String> {
    let Some(over) = over else { return Ok(def.clone()) };
    let mut v = serde_json::json!({
        "name": def.name, "label": def.label, "group": def.group, "kind": def.kind, "through": def.through,
        "from": def.from, "axis": def.axis, "level": def.level, "at": def.at, "pick": def.pick, "hull": def.hull,
        "only": def.only, "skip": def.skip,
    });
    if let (Some(base), Some(o)) = (v.as_object_mut(), over.as_object()) {
        for (k, x) in o {
            base.insert(k.clone(), x.clone());
        }
    }
    serde_json::from_value(v).map_err(|e| format!("tape {}: {e}", def.name))
}

/// Resolves the default tape set onto `model` at `shape`: every anchor becomes a surface vertex, every girth the
/// section its definition picks (the largest or smallest over the plane positions it names) as fixed edge samples.
pub fn resolve(model: &BodyModel, shape: &Shape) -> Result<Vec<Tape>, String> {
    resolve_from(TAPES, model, shape)
}

/// `resolve` with tape definitions of the app's own, in the format of the crate's `data/tapes.json`.
pub fn resolve_from(text: &str, model: &BodyModel, shape: &Shape) -> Result<Vec<Tape>, String> {
    let d = defs(text)?;
    let positions = model.rest_standing(shape)?;
    let joints = model.rest(shape).joints;
    let floor = positions.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let top = model.crown().iter().map(|i| positions[*i as usize].y).fold(f32::NEG_INFINITY, f32::max);
    let ctx = Ctx { model, positions: &positions, joints: &joints, stature: (top - floor).max(1e-6), top };
    let overrides = d.bases.get(model.kind.as_str());
    let mut anchors: BTreeMap<String, Sample> = BTreeMap::new();
    for (name, a) in &d.anchors {
        anchors.insert(name.clone(), ctx.anchor(a)?);
    }
    let named = |n: &str| anchors.get(n).cloned().ok_or_else(|| format!("tape anchor {n} is not defined"));
    let mut out = Vec::new();
    for raw in &d.tapes {
        let def = merged(raw, overrides.and_then(|o| o.get(&raw.name)))?;
        let group = def.group.unwrap_or(Group::Frame);
        let label = if def.label.is_empty() { def.name.clone() } else { def.label.clone() };
        let kind = match def.kind.as_str() {
            "stature" => Kind::Stature,
            "path" => Kind::Path { points: def.through.iter().map(|n| named(n)).collect::<Result<_, _>>()? },
            "drop" => Kind::Drop { from: named(def.from.as_deref().ok_or_else(|| format!("tape {} has no from", def.name))?)? },
            "girth" => {
                let hull = def.hull.unwrap_or(true);
                let [f0, f1] = def.at.unwrap_or([0.5, 0.5]);
                let pick = def.pick.as_deref().unwrap_or("mid");
                let steps = if pick == "mid" { 1 } else { STEPS };
                let tris = ctx.triangles(def.only.as_deref(), &def.skip)?;
                let mut best: Option<(Vec<Sample>, Vec3, Vec3, f32)> = None;
                for s in 0..steps {
                    let f = if steps == 1 { 0.5 * (f0 + f1) } else { f0 + (f1 - f0) * s as f32 / (steps - 1) as f32 };
                    let (point, n, centre) = if let Some([a, b]) = &def.axis {
                        let (a, b) = (ctx.joint(a)?, ctx.joint(b)?);
                        let p = a.lerp(b, f);
                        (p, (b - a).normalize_or_zero(), p)
                    } else if let Some([a, b]) = &def.level {
                        let (a, b) = (ctx.joint(a)?, ctx.joint(b)?);
                        let p = a.lerp(b, f);
                        let c = if (b.y - a.y).abs() > 1e-6 { a.lerp(b, ((p.y - a.y) / (b.y - a.y)).clamp(0.0, 1.0)) } else { a };
                        (p, Vec3::Y, Vec3::new(c.x, p.y, c.z))
                    } else {
                        return Err(format!("tape {} has no axis or level", def.name));
                    };
                    if n == Vec3::ZERO {
                        continue;
                    }
                    let Some(found) = ctx.section(&tris, point, n, centre, hull) else { continue };
                    let better = match (&best, pick) {
                        (None, _) => true,
                        (Some(b), "max") => found.3 > b.3,
                        (Some(b), "min") => found.3 < b.3,
                        _ => false,
                    };
                    if better {
                        best = Some(found);
                    }
                }
                let (samples, u, v, _) = best.ok_or_else(|| format!("{}: tape {} finds no section", model.name, def.name))?;
                Kind::Girth { samples, hull, u, v }
            }
            other => return Err(format!("tape {} has an unknown kind {other}", def.name)),
        };
        out.push(Tape { name: def.name.clone(), label, group, kind });
    }
    Ok(out)
}

/// A tape's value on `positions` (model units) and its gradient by each sample vertex.
pub(crate) fn length(tape: &Tape, positions: &[Vec3], floor: u32, crown: u32) -> (f32, Vec<(u32, Vec3)>) {
    let mut grad: Vec<(u32, Vec3)> = Vec::new();
    let mut push = |s: &Sample, g: Vec3| {
        for (vtx, w) in &s.0 {
            grad.push((*vtx, g * *w));
        }
    };
    let polyline = |pts: &[Sample], order: &[usize], closed: bool, push: &mut dyn FnMut(&Sample, Vec3)| -> f32 {
        let n = order.len();
        let segs = if closed { n } else { n.saturating_sub(1) };
        let mut total = 0.0;
        for i in 0..segs {
            let (a, b) = (&pts[order[i]], &pts[order[(i + 1) % n]]);
            let d = b.at(positions) - a.at(positions);
            let l = d.length();
            total += l;
            if l > 1e-9 {
                let u = d / l;
                push(b, u);
                push(a, -u);
            }
        }
        total
    };
    let value = match &tape.kind {
        Kind::Stature => {
            push(&Sample(vec![(crown, 1.0)]), Vec3::Y);
            push(&Sample(vec![(floor, 1.0)]), -Vec3::Y);
            positions[crown as usize].y - positions[floor as usize].y
        }
        Kind::Drop { from } => {
            push(from, Vec3::Y);
            push(&Sample(vec![(floor, 1.0)]), -Vec3::Y);
            from.at(positions).y - positions[floor as usize].y
        }
        Kind::Path { points } => {
            let order: Vec<usize> = (0..points.len()).collect();
            polyline(points, &order, false, &mut push)
        }
        Kind::Girth { samples, hull, u, v } => {
            let order: Vec<usize> = if *hull {
                let flat: Vec<Vec2> = samples.iter().map(|s| s.at(positions)).map(|p| Vec2::new(p.dot(*u), p.dot(*v))).collect();
                cut::hull(&flat)
            } else {
                (0..samples.len()).collect()
            };
            polyline(samples, &order, true, &mut push)
        }
    };
    (value, grad)
}

/// The points a tape runs through on `positions`, in order (a girth's hull or section closed back on its start),
/// for drawing it.
pub fn polyline(tape: &Tape, positions: &[Vec3], floor: u32, crown: u32) -> Vec<Vec3> {
    match &tape.kind {
        Kind::Stature => {
            let c = positions[crown as usize];
            vec![Vec3::new(c.x, positions[floor as usize].y, c.z), c]
        }
        Kind::Drop { from } => {
            let p = from.at(positions);
            vec![p, Vec3::new(p.x, positions[floor as usize].y, p.z)]
        }
        Kind::Path { points } => points.iter().map(|s| s.at(positions)).collect(),
        Kind::Girth { samples, hull, u, v } => {
            let pts: Vec<Vec3> = samples.iter().map(|s| s.at(positions)).collect();
            let order: Vec<usize> = if *hull { cut::hull(&pts.iter().map(|p| Vec2::new(p.dot(*u), p.dot(*v))).collect::<Vec<_>>()) } else { (0..pts.len()).collect() };
            let mut out: Vec<Vec3> = order.iter().map(|i| pts[*i]).collect();
            if let Some(first) = out.first().copied() {
                out.push(first);
            }
            out
        }
    }
}
