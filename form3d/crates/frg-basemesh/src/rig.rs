use std::collections::BTreeMap;

use frg_core::{Document, SkinSet, Template, TemplateKind};
use frg_pose::{Bone, Ground, Skeleton, Solved};
use glam::{Mat4, Vec3, Vec4};

use crate::pack::{BaseMesh, Role};
use crate::refine::{Refined, Row};

/// frg-pose's role for each joint of the rig that has one.
const ROLES: [(&str, &[&str]); 20] = [
    ("pelvis", &["hips"]),
    ("spine", &["spine", "chest", "upperChest"]),
    ("neck", &["neck"]),
    ("head", &["head"]),
    ("clavicle_l", &["leftShoulder"]),
    ("clavicle_r", &["rightShoulder"]),
    ("upperarm_l", &["leftUpperArm"]),
    ("upperarm_r", &["rightUpperArm"]),
    ("lowerarm_l", &["leftLowerArm"]),
    ("lowerarm_r", &["rightLowerArm"]),
    ("hand_l", &["leftHand"]),
    ("hand_r", &["rightHand"]),
    ("thigh_l", &["leftUpperLeg"]),
    ("thigh_r", &["rightUpperLeg"]),
    ("shin_l", &["leftLowerLeg"]),
    ("shin_r", &["rightLowerLeg"]),
    ("foot_l", &["leftFoot"]),
    ("foot_r", &["rightFoot"]),
    ("toe_l", &["leftToes"]),
    ("toe_r", &["rightToes"]),
];

/// The frg-rig template these bodies are built with.
pub const TEMPLATE: Template = Template { kind: TemplateKind::Humanoid, fingers: 5, spine: 3, neck: 1, tail: 0, face: true, digitigrade: false, legs: 2, segments: 0, ears: false, jaw: true };

/// Skin weights of a body's cage: per vertex the joints that hold it, by their place in `joints`, summing to one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Weights {
    pub joints: Vec<String>,
    pub rows: Vec<Vec<(u16, f32)>>,
}

/// A base mesh ready to pose: the document with its meshes, frg-rig's skeleton and its skin, and the same skeleton
/// for frg-pose, frg-motion and pose libraries, under the entry's id as its base.
#[derive(Debug, Clone)]
pub struct Rigged {
    pub document: Document,
    pub skeleton: Skeleton,
}

fn joint_index(doc: &Document, name: &str) -> Option<usize> {
    doc.skeleton.as_ref()?.joints.iter().position(|j| j.name == name)
}

impl BaseMesh {
    /// The body at a level with frg-rig's humanoid built from the pack's markers and set on the pack's joints, not
    /// skinned yet. `sculpted` gives the first part's vertices at that level after editing.
    pub fn skeleton_document(&self, level: u32, sculpted: Option<&[[f32; 3]]>) -> Result<Document, String> {
        Ok(self.boned(level, sculpted)?.0)
    }

    fn boned(&self, level: u32, sculpted: Option<&[[f32; 3]]>) -> Result<(Document, Vec<u32>), String> {
        let joints = self.joints(sculpted)?;
        let (mut doc, sources) = self.document_of(level, sculpted)?;
        frg_rig::apply_template(&mut doc.rig, TEMPLATE);
        for m in self.markers(sculpted)? {
            if let Some(marker) = doc.rig.markers.iter_mut().find(|x| x.id == m.id) {
                marker.position = Some(m.position);
            }
        }
        frg_rig::build(&mut doc, false, true).map_err(|(_, e)| format!("{}: {e}", self.id))?;
        for j in &joints {
            let index = joint_index(&doc, &j.name).ok_or_else(|| format!("{}: frg-rig builds no joint {}", self.id, j.name))?;
            frg_rig::joint_move(&mut doc, index, j.position, false)?;
        }
        frg_rig::roll(&mut doc, frg_rig::RollMode::Auto)?;
        Ok((doc, sources))
    }

    /// The body at a level (0 the cage, any higher one up to the finest), rigged and skinned, in one call: frg-rig's
    /// skeleton on the pack's joints, the pack's cage weights carried to the level, the eyes on their joints.
    /// `sculpted` gives the first part's vertices at that level after editing; the joints, the eyes and their joints
    /// follow it and the weights stay with their vertices.
    pub fn rigged(&self, level: u32, sculpted: Option<&[[f32; 3]]>) -> Result<Rigged, String> {
        let weights = self.weights.as_ref().ok_or_else(|| format!("{} carries no skin weights", self.id))?;
        self.rigged_with(level, sculpted, weights)
    }

    /// `rigged` with other weights for the cage, such as ones painted in an app. A vertex without a usable weight is
    /// an error that names it.
    pub fn rigged_with(&self, level: u32, sculpted: Option<&[[f32; 3]]>, weights: &Weights) -> Result<Rigged, String> {
        let (mut doc, sources) = self.boned(level, sculpted)?;
        let part = &self.parts[0];
        if weights.rows.len() != part.positions.len() {
            return Err(format!("{}: weights for {} vertices on a cage of {}", self.id, weights.rows.len(), part.positions.len()));
        }
        let sound = |r: &[(u16, f32)]| r.iter().all(|(j, w)| (*j as usize) < weights.joints.len() && w.is_finite() && *w >= 0.0) && r.iter().map(|x| x.1).sum::<f32>() > 0.0;
        if let Some(v) = weights.rows.iter().position(|r| !sound(r)) {
            return Err(format!("{}: vertex {v} has no weight, one that is not a number of zero or more, or a joint past the list", self.id));
        }
        let to: Vec<u16> = weights.joints.iter().map(|n| joint_index(&doc, n).map(|j| j as u16).ok_or_else(|| format!("{}: weights on an unknown joint {n}", self.id))).collect::<Result<_, _>>()?;
        let cage: Vec<Row> = weights.rows.iter().map(|r| Row::new(r.iter().filter_map(|(j, w)| Some((*to.get(*j as usize)?, *w))))).collect();
        let level = level.min(part.levels);
        let rows = if level == 0 { cage } else { Refined::new(part, level).spread_rows(&cage) };
        for (mesh, p) in self.parts.iter().enumerate() {
            let count = doc.meshes[mesh].positions.len();
            let mut set = SkinSet { joints: Vec::with_capacity(count), weights: Vec::with_capacity(count) };
            if mesh == 0 {
                for v in &sources {
                    let (j, w) = rows[*v as usize].four();
                    set.joints.push(j);
                    set.weights.push(w);
                }
            } else {
                let name = match (p.role, p.side) {
                    (Role::Eye | Role::Iris, Some('l')) => "leftEye",
                    (Role::Eye | Role::Iris, Some('r')) => "rightEye",
                    _ => "head",
                };
                let j = joint_index(&doc, name).unwrap_or(0) as u16;
                set.joints = vec![[j, 0, 0, 0]; count];
                set.weights = vec![[1.0, 0.0, 0.0, 0.0]; count];
            }
            doc.meshes[mesh].skin = vec![set];
        }
        for node in doc.nodes.iter_mut().filter(|n| !n.meshes.is_empty()) {
            node.skinned = true;
        }
        doc.rig.stage = frg_core::Stage::Bound;
        let skeleton = self.pose_skeleton(&doc)?;
        Ok(Rigged { document: doc, skeleton })
    }

    fn pose_skeleton(&self, doc: &Document) -> Result<Skeleton, String> {
        let joints = &doc.skeleton.as_ref().ok_or("no skeleton")?.joints;
        let world = doc.world_matrices();
        let rest = joints
            .iter()
            .map(|j| {
                let up = j.parent.map_or(Mat4::IDENTITY, |p| world[joints[p].node]);
                let (_, r, t) = (up.inverse() * world[j.node]).to_scale_rotation_translation();
                Bone { t, r: r.normalize(), s: 1.0 }
            })
            .collect();
        let names: Vec<String> = joints.iter().map(|j| j.name.clone()).collect();
        let roles: BTreeMap<String, Vec<usize>> = ROLES.iter().map(|(role, of)| (role.to_string(), of.iter().filter_map(|n| names.iter().position(|x| x == n)).collect())).collect();
        let mut skel = Skeleton::new(&self.id, names, joints.iter().map(|j| j.parent).collect(), rest, roles)?;
        let mesh = &doc.meshes[0];
        let positions: Vec<Vec3> = mesh.positions.iter().map(|p| Vec3::from(*p)).collect();
        let every: Vec<u32> = (0..positions.len() as u32).collect();
        let set = &mesh.skin[0];
        let influences = |v: usize| set.joints[v].iter().zip(set.weights[v]).filter(|(_, w)| *w > 0.0).map(|(j, w)| (*j as usize, w)).collect();
        skel.measure(&positions, &influences, &every);
        Ok(skel)
    }
}

impl Rigged {
    /// Each joint's local matrix at a solved pose, in the document's joint order, the body placed on the floor as
    /// frg-pose solved it (`Ground::Lowest` by the posed cage vertices, as `frg_pose::evaluate` does): what
    /// `form3d_view::Scene::pose`, `form3d_export::Character::pose` and frg-drive take.
    pub fn locals(&self, solved: &Solved) -> Vec<Mat4> {
        let mut world: Vec<Mat4> = solved.world.iter().map(|f| Mat4::from_rotation_translation(f.r, f.p)).collect();
        if solved.ground == Ground::Lowest {
            if let Some(low) = self.lowest(&world).map(|y| y - solved.placement.y) {
                for m in world.iter_mut() {
                    m.w_axis.y -= low;
                }
            }
        }
        (0..world.len()).map(|j| self.skeleton.parents[j].map_or(world[j], |p| world[p].inverse() * world[j])).collect()
    }

    /// The height of the body's lowest vertex with its joints at `world`, linearly skinned.
    fn lowest(&self, world: &[Mat4]) -> Option<f32> {
        let joints = &self.document.skeleton.as_ref()?.joints;
        let turn: Vec<Vec4> = world.iter().zip(joints).map(|(w, j)| (*w * Mat4::from_cols_array(&j.inverse_bind)).row(1)).collect();
        let mesh = self.document.meshes.first()?;
        let set = mesh.skin.first()?;
        let heights = mesh.positions.iter().zip(set.joints.iter().zip(&set.weights)).map(|(p, (j, w))| {
            let p = Vec3::from(*p).extend(1.0);
            j.iter().zip(w).map(|(j, w)| turn[*j as usize].dot(p) * w).sum::<f32>()
        });
        heights.min_by(f32::total_cmp)
    }
}
