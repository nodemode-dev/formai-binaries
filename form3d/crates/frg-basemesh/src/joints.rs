use glam::Vec3;
use serde::Deserialize;

use crate::follow::carry;
use crate::pack::{BaseMesh, Part};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct JointRow {
    name: String,
    parent: Option<String>,
    part: Option<String>,
    #[serde(default)]
    of: Vec<(f32, Vec<u32>)>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct MarkerRow {
    id: String,
    joint: Option<String>,
    #[serde(default)]
    of: Vec<(f32, Vec<u32>)>,
}

/// A joint of a body's suggested skeleton: FormRig's joint name, its parent's place in the list, and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct JointAt {
    pub name: String,
    pub parent: Option<usize>,
    pub position: [f32; 3],
}

/// A position for one of frg-rig's humanoid markers, by the marker's id.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerAt {
    pub id: String,
    pub position: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
enum Source {
    /// Weighted means of cage vertices of the first part; the weights sum to one.
    Rings(Vec<(f32, Vec<u32>)>),
    /// The middle of a part's bounds, carried with the skin around it.
    Part(usize),
    Joint(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Joints {
    joints: Vec<(String, Option<usize>, Source)>,
    markers: Vec<(String, Source)>,
}

fn rings(of: Vec<(f32, Vec<u32>)>, vertices: usize, what: &str) -> Result<Source, String> {
    let total: f32 = of.iter().map(|r| r.0).sum();
    if (total - 1.0).abs() > 1e-4 || of.iter().any(|r| r.1.is_empty() || r.1.iter().any(|v| *v as usize >= vertices)) {
        return Err(format!("{what}: its vertices or weights do not hold"));
    }
    Ok(Source::Rings(of))
}

impl Joints {
    pub(crate) fn new(rows: Vec<JointRow>, markers: Vec<MarkerRow>, parts: &[Part]) -> Result<Joints, String> {
        let vertices = parts[0].positions.len();
        let mut out = Joints { joints: Vec::with_capacity(rows.len()), markers: Vec::with_capacity(markers.len()) };
        for row in rows {
            let find = |name: &str| out.joints.iter().position(|j| j.0 == name).ok_or_else(|| format!("joint {}: no joint {name} before it", row.name));
            let parent = row.parent.as_deref().map(find).transpose()?;
            let source = match &row.part {
                Some(name) => Source::Part(parts.iter().position(|p| p.name == *name).ok_or_else(|| format!("joint {}: no part {name}", row.name))?),
                None => rings(row.of, vertices, &row.name)?,
            };
            out.joints.push((row.name, parent, source));
        }
        for row in markers {
            let source = match &row.joint {
                Some(name) => Source::Joint(out.joints.iter().position(|j| j.0 == *name).ok_or_else(|| format!("marker {}: no joint {name}", row.id))?),
                None => rings(row.of, vertices, &row.id)?,
            };
            out.markers.push((row.id, source));
        }
        Ok(out)
    }

    fn place(&self, source: &Source, parts: &[Part], cage: &[[f32; 3]]) -> Vec3 {
        match source {
            Source::Rings(rings) => rings.iter().map(|(w, ring)| ring.iter().map(|v| Vec3::from(cage[*v as usize])).sum::<Vec3>() * (w / ring.len() as f32)).sum(),
            Source::Part(p) => {
                let points = || parts[*p].positions.iter().map(|v| Vec3::from(*v));
                let lo = points().fold(Vec3::INFINITY, Vec3::min);
                let hi = points().fold(Vec3::NEG_INFINITY, Vec3::max);
                let middle = (lo + hi) * 0.5;
                carry(parts, *p, &parts[0].positions, cage).map_or(middle, |c| c.point(middle))
            }
            Source::Joint(j) => self.place(&self.joints[*j].2, parts, cage),
        }
    }
}

impl BaseMesh {
    /// Whether this entry carries joint positions (the four sculpting bodies do).
    pub fn has_joints(&self) -> bool {
        self.joints.is_some()
    }

    fn cage<'a>(&'a self, sculpted: Option<&'a [[f32; 3]]>) -> Result<(&'a Joints, &'a [[f32; 3]]), String> {
        let joints = self.joints.as_ref().ok_or_else(|| format!("{} carries no joints", self.id))?;
        let own = &self.parts[0].positions;
        match sculpted {
            Some(p) if p.len() < own.len() => Err(format!("{} positions for the {} vertices of {}'s cage", p.len(), own.len(), self.id)),
            Some(p) => Ok((joints, p)),
            None => Ok((joints, own)),
        }
    }

    /// The suggested skeleton, parents first. `sculpted` gives the first part's positions after editing, at the cage
    /// or any finer level (its first vertices are the cage's); without it the joints are the authored body's. The
    /// eyes come from the eye parts, carried with the skin around them (`followed`).
    pub fn joints(&self, sculpted: Option<&[[f32; 3]]>) -> Result<Vec<JointAt>, String> {
        let (joints, cage) = self.cage(sculpted)?;
        Ok(joints.joints.iter().map(|(name, parent, source)| JointAt { name: name.clone(), parent: *parent, position: joints.place(source, &self.parts, cage).to_array() }).collect())
    }

    /// A position for each of frg-rig's humanoid markers, from the same rule as `joints`.
    pub fn markers(&self, sculpted: Option<&[[f32; 3]]>) -> Result<Vec<MarkerAt>, String> {
        let (joints, cage) = self.cage(sculpted)?;
        Ok(joints.markers.iter().map(|(id, source)| MarkerAt { id: id.clone(), position: joints.place(source, &self.parts, cage).to_array() }).collect())
    }
}
