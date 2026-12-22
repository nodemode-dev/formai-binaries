use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use frg_face::{EyeFrame, EYE_CHANNELS};
use frg_facesolve::{Basis, Face, FaceInput, Head, Landmark};
use glam::Vec3;
use serde::Deserialize;

use crate::eval::Params;
use crate::geom::{neck_plane, smoothstep};
use crate::openxr::OpenXrToHead;
use crate::pack::GnmModel;

const CONTROLS: &str = include_str!("../data/controls.json");
const MARKER_COUNT: usize = 23;
/// The furthest any identity coefficient goes in a slider, a sculpt or a fit (GNM's typical range is -3 to 3). Inside
/// it `GnmModel::adult_identity` also keeps the head's proportions adult.
pub const IDENTITY_LIMIT: f32 = 3.0;
/// Height above the neck cut, in metres, where the face mask starts to rise, and over which it reaches 1.
pub const MASK_START_M: f64 = 0.012;
pub const MASK_BAND_M: f64 = 0.04;

#[derive(Debug, Deserialize)]
struct ControlFile {
    controls: BTreeMap<String, Vec<(String, f32)>>,
    unmapped: Vec<String>,
}

fn read_table() -> Result<ControlFile, String> {
    serde_json::from_str(CONTROLS).map_err(|e| format!("frg-gnm's control table cannot be read: {e}"))
}

fn table() -> &'static ControlFile {
    static TABLE: OnceLock<ControlFile> = OnceLock::new();
    TABLE.get_or_init(|| read_table().unwrap_or(ControlFile { controls: BTreeMap::new(), unmapped: Vec::new() }))
}

/// Each frg-facesolve face control as weights on the OpenXR-named GNM expressions (form3d's table).
pub fn control_openxr(id: &str) -> Option<&'static [(String, f32)]> {
    table().controls.get(id).map(|v| v.as_slice())
}

/// The face controls GNM's OpenXR expressions do not cover (nostril flare and narrow, nasolabial fold).
pub fn unmapped_controls() -> &'static [String] {
    &table().unmapped
}

fn nearest(points: &[(u32, Vec3)], at: Vec3) -> Option<u32> {
    points.iter().min_by(|a, b| a.1.distance_squared(at).total_cmp(&b.1.distance_squared(at))).map(|p| p.0)
}

impl GnmModel {
    /// The face mask: 1 on the head and its parts, falling smoothly to 0 toward the open bottom of the neck (from
    /// 12 mm above the neck plane over 40 mm), so sculpting and layers leave the neck join alone.
    pub fn face_mask(&self) -> Result<Vec<f32>, String> {
        let template = self.template();
        let (c, n) = neck_plane(self, &template)?;
        Ok(template.iter().map(|p| smoothstep(((Vec3::from(*p).as_dvec3() - c).dot(n) - MASK_START_M) / MASK_BAND_M) as f32).collect())
    }

    /// Our 23 face markers (frg-facesolve's names) on GNM's template: the midline and paired points from GNM's
    /// head_sparse_68 landmarks, the forehead, chin, cheeks, head top and ears from its vertex groups, all on the
    /// outer skin, the right side by GNM's mirror indices.
    pub fn markers(&self) -> Result<Vec<Landmark>, String> {
        let p = self.template();
        let at = |v: u32| Vec3::from(p[v as usize]);
        let skin: Vec<(u32, Vec3)> = self.group_vertices(&["skin_exterior"])?.into_iter().map(|v| (v, at(v))).collect();
        let lm: Vec<Vec3> = self.landmarks(&p)?.into_iter().map(Vec3::from).collect();
        if lm.len() != 68 {
            return Err("GNM's head_sparse_68 landmarks are missing".into());
        }
        let on_skin = |x: Vec3| nearest(&skin, x).ok_or("GNM has no outer skin");
        let mean = |ids: &[usize]| ids.iter().map(|k| lm[*k]).sum::<Vec3>() / ids.len() as f32;
        let mid: Vec<(u32, Vec3)> = skin.iter().filter(|(_, q)| q.x.abs() < 0.004).copied().collect();
        let front = |lo: f32, hi: f32| mid.iter().filter(|(_, q)| q.y >= lo && q.y <= hi).max_by(|a, b| a.1.z.total_cmp(&b.1.z)).map(|x| x.0);
        let top = skin.iter().max_by(|a, b| a.1.y.total_cmp(&b.1.y)).map(|x| x.0).ok_or("GNM has no head top")?;
        let bridge_y = lm[27].y;
        let forehead = front(bridge_y + 0.025, bridge_y + 0.07).ok_or("no forehead on GNM's midline")?;
        let chin = front(lm[8].y, lm[57].y - 0.012).ok_or("no chin on GNM's midline")?;
        let group_centre = |name: &str| -> Result<u32, String> {
            let vs = self.group_vertices(&[name])?;
            let c = vs.iter().map(|v| at(*v)).sum::<Vec3>() / vs.len().max(1) as f32;
            Ok(on_skin(c)?)
        };
        let ears = self.group_vertices(&["ears"])?;
        let ear = ears.iter().filter(|v| at(**v).x > 0.0).max_by(|a, b| at(**a).x.total_cmp(&at(**b).x)).copied().ok_or("GNM has no left ear")?;
        let mut out: Vec<Landmark> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut push = |name: String, v: u32, out: &mut Vec<Landmark>| {
            if seen.insert(v) {
                out.push(Landmark { name, vertex: v });
            }
        };
        for (name, v) in [
            ("head_top", top),
            ("forehead", forehead),
            ("nose_bridge", on_skin(lm[27])?),
            ("nose_tip", on_skin(lm[30])?),
            ("nose_base", on_skin(lm[33])?),
            ("lip_upper", on_skin(lm[51])?),
            ("mouth", on_skin(mean(&[62, 66]))?),
            ("lip_lower", on_skin(lm[57])?),
            ("chin", chin),
        ] {
            push(name.into(), v, &mut out);
        }
        let left: [(&str, u32); 7] = [
            ("eye", on_skin(mean(&[43, 44, 46, 47]))?),
            ("brow", on_skin(lm[24])?),
            ("cheek", group_centre("left_zygomatic_region")?),
            ("nostril", on_skin(lm[35])?),
            ("mouth", on_skin(lm[54])?),
            ("jaw", on_skin(lm[13])?),
            ("ear", ear),
        ];
        for (name, v) in left {
            push(format!("{name}_l"), v, &mut out);
            push(format!("{name}_r"), self.mirror[v as usize], &mut out);
        }
        if out.len() != MARKER_COUNT {
            return Err(format!("{} of the {MARKER_COUNT} face markers have a vertex of their own on this GNM head", out.len()));
        }
        Ok(out)
    }

    /// The face for frg-facesolve's marker sculpting and precision layer: the face mask as the head mask, our
    /// markers, and GNM's head identity components (`head_000` on) as the basis, unfaded, so the solved coefficients
    /// are GNM identity coefficients (`GnmFace::identity` places them). Model units are metres.
    pub fn face(&self) -> Result<GnmFace, String> {
        let mask = self.face_mask()?;
        let template = self.template();
        let head_joint = self.joint("head").ok_or("GNM has no head joint")?;
        let joint = Vec3::from(self.joint_template()[head_joint]);
        let vertices: Vec<u32> = (0..mask.len() as u32).filter(|v| mask[*v as usize] > 0.0).collect();
        let outer: BTreeSet<u32> = self.group_vertices(&["skin_exterior"])?.into_iter().collect();
        let skin: Vec<u32> = vertices.iter().copied().filter(|v| outer.contains(v) && mask[*v as usize] >= 0.5).collect();
        let top = skin.iter().map(|v| template[*v as usize][1]).fold(f32::NEG_INFINITY, f32::max);
        let mut names = Vec::new();
        let mut columns = Vec::new();
        let mut identity = Vec::new();
        for (k, name) in self.identity_names.iter().enumerate() {
            if !name.starts_with("head_") {
                continue;
            }
            let col: Vec<(u32, Vec3)> = self.identity[k].entries().filter(|(v, _)| mask[*v as usize] > 0.0).map(|(v, d)| (v, Vec3::from(d))).collect();
            if col.is_empty() {
                continue;
            }
            names.push(name.clone());
            columns.push(col);
            identity.push(k);
        }
        let head = Head { mask, vertices, skin, joint, height: (top - joint.y).max(1e-6) };
        let landmarks = self.markers()?;
        Ok(GnmFace { face: Face { head, landmarks, basis: Basis { names, columns, limit: IDENTITY_LIMIT, source: "GNM Head identity (head components)" }, vertices: self.vertex_count() }, identity })
    }
}

/// A GNM head ready for frg-facesolve: the `Face` (head mask, markers, basis) and, per basis column, the GNM
/// identity component it is.
#[derive(Debug, Clone)]
pub struct GnmFace {
    pub face: Face,
    pub identity: Vec<usize>,
}

impl GnmFace {
    /// GNM identity coefficients with the marker solve's coefficients added to `base` (missing values are zero),
    /// brought inside the adult range (`GnmModel::adult_identity`). A precision layer sculpted on the old identity
    /// goes through `GnmModel::adult_layer` with the new one.
    pub fn identity(&self, model: &GnmModel, base: &[f32], coefficients: &[f32]) -> Vec<f32> {
        let mut out: Vec<f32> = (0..model.identity_dim()).map(|k| base.get(k).copied().unwrap_or(0.0)).collect();
        for (k, c) in self.identity.iter().zip(coefficients) {
            if let Some(o) = out.get_mut(*k) {
                *o += *c;
            }
        }
        model.adult_identity(&out)
    }

    /// The marker solve's starting coefficients for GNM identity coefficients.
    pub fn coefficients(&self, identity: &[f32]) -> Vec<f32> {
        self.identity.iter().map(|k| identity.get(*k).copied().unwrap_or(0.0)).collect()
    }
}

/// frg-facesolve's face rig on GNM: the 72 named face controls through form3d's table onto GNM's 68 OpenXR-named
/// expressions, the OpenXR names directly, and the gaze on GNM's eye joints. On `gnm-openxr-head` the OpenXR
/// weights are the expression coefficients; on `gnm-head` they go through `OpenXrToHead`. Jaw edits in
/// millimetres are not GNM's (it has no jaw joint): `jaw_open`, `jaw_forward` and the sideways controls move its
/// jaw through the expressions, with the lower teeth and the tongue.
#[derive(Debug, Clone)]
pub struct GnmRig {
    pub names: Vec<String>,
    convert: Option<OpenXrToHead>,
    dim: usize,
    controls: Vec<(String, Vec<(usize, f32)>)>,
    index: BTreeMap<String, usize>,
    opposed: Vec<(usize, usize)>,
    eyes: [Option<usize>; 2],
    joints: usize,
}

impl GnmRig {
    /// The rig on the OpenXR head.
    pub fn openxr(model: &GnmModel) -> Result<GnmRig, String> {
        if !model.is_openxr() {
            return Err(format!("{} is not the OpenXR head; use GnmRig::head with both variants", model.name));
        }
        GnmRig::build(model, &model.expression_names, None)
    }

    /// The rig on the full head, through the conversion from the OpenXR head's expressions.
    pub fn head(head: &GnmModel, openxr: &GnmModel) -> Result<GnmRig, String> {
        let convert = OpenXrToHead::new(head, openxr, crate::openxr::OPENXR_LAMBDA)?;
        GnmRig::build(head, &openxr.expression_names, Some(convert))
    }

    fn build(model: &GnmModel, names: &[String], convert: Option<OpenXrToHead>) -> Result<GnmRig, String> {
        read_table()?;
        let by_name: BTreeMap<&str, usize> = names.iter().enumerate().map(|(k, n)| (n.as_str(), k)).collect();
        let mut controls = Vec::new();
        let mut index = BTreeMap::new();
        for c in frg_facesolve::controls() {
            let terms: Vec<(usize, f32)> = control_openxr(&c.id).unwrap_or(&[]).iter().filter_map(|(n, w)| by_name.get(n.as_str()).map(|k| (*k, *w))).collect();
            index.insert(c.id.clone(), controls.len());
            controls.push((c.id.clone(), terms));
        }
        let opposed = frg_facesolve::opposed_controls().iter().filter_map(|(a, b)| Some((*index.get(a)?, *index.get(b)?))).collect();
        let eyes = [model.joint("left_eye"), model.joint("right_eye")];
        Ok(GnmRig { names: names.to_vec(), convert, dim: model.expression_dim(), controls, index, opposed, eyes, joints: model.joint_count() })
    }

    /// The controls this rig drives (every control with an OpenXR term).
    pub fn controls(&self) -> Vec<&str> {
        self.controls.iter().filter(|(_, t)| !t.is_empty()).map(|(id, _)| id.as_str()).collect()
    }

    fn values(&self, controls: &BTreeMap<String, f32>) -> Result<Vec<f32>, String> {
        let mut values = vec![0.0f32; self.controls.len()];
        for (id, v) in controls {
            let k = *self.index.get(id).ok_or_else(|| format!("no face control {id}"))?;
            if v.is_finite() {
                values[k] += *v;
            }
        }
        for (a, b) in &self.opposed {
            let net = values[*a] - values[*b];
            values[*a] = net.max(0.0);
            values[*b] = (-net).max(0.0);
        }
        for v in values.iter_mut() {
            *v = v.clamp(0.0, 1.0);
        }
        Ok(values)
    }

    /// OpenXR weights (in the OpenXR head's order) of control values: opposed pairs net out, each control is
    /// clamped to 0..1 and adds its terms. A control this rig cannot drive adds nothing (`undriven` names them), so
    /// every built-in pose of frg-facesolve applies with what GNM has; an unknown id is an error.
    pub fn openxr_weights(&self, controls: &BTreeMap<String, f32>) -> Result<Vec<f32>, String> {
        let mut out = vec![0.0f32; self.names.len()];
        for (v, (_, terms)) in self.values(controls)?.iter().zip(&self.controls) {
            for (e, w) in terms {
                out[*e] += v * w;
            }
        }
        Ok(out)
    }

    /// The controls in `controls` that ask for something this rig cannot drive (their value is not zero once opposed
    /// pairs net out), which `openxr_weights`, `expression` and `params` leave out: what an app tells the user a pose
    /// lost. frg-facesolve's `smile` loses `fold_deepen`, `anger` loses `nostril_flare`.
    pub fn undriven(&self, controls: &BTreeMap<String, f32>) -> Result<Vec<&str>, String> {
        Ok(self.values(controls)?.iter().zip(&self.controls).filter(|(v, (_, terms))| **v > 0.0 && terms.is_empty()).map(|(_, (id, _))| id.as_str()).collect())
    }

    /// The model's expression coefficients for OpenXR weights in the OpenXR order.
    pub fn from_openxr(&self, weights: &[f32]) -> Vec<f32> {
        match &self.convert {
            Some(c) => c.convert(weights),
            None => (0..self.dim).map(|k| weights.get(k).copied().unwrap_or(0.0)).collect(),
        }
    }

    /// The model's expression coefficients for OpenXR weights by name (the 68 names, such as `jaw_drop`,
    /// `lip_corner_puller_l`, `tongue_out`).
    pub fn from_openxr_named(&self, weights: &BTreeMap<String, f32>) -> Result<Vec<f32>, String> {
        let mut v = vec![0.0f32; self.names.len()];
        for (name, w) in weights {
            let k = self.names.iter().position(|n| n == name).ok_or_else(|| format!("no OpenXR expression {name}"))?;
            v[k] += *w;
        }
        Ok(self.from_openxr(&v))
    }

    /// The model's expression coefficients for control values (controls the rig cannot drive are left out:
    /// `undriven`).
    pub fn expression(&self, controls: &BTreeMap<String, f32>) -> Result<Vec<f32>, String> {
        Ok(self.from_openxr(&self.openxr_weights(controls)?))
    }

    /// GNM joint rotations for a gaze (per eye yaw toward the character's left and pitch up, degrees, index 0 the
    /// left eye): each eye turns about its own centre in the head's rest frame; the neck and head stay still.
    pub fn rotations(&self, gaze: Option<[[f32; 2]; 2]>) -> Vec<[f32; 3]> {
        let mut out = vec![[0.0f32; 3]; self.joints];
        if let Some(g) = gaze {
            for (side, joint) in self.eyes.iter().enumerate() {
                if let Some(j) = joint {
                    let (yaw, pitch) = (g[side][0].to_radians() as f64, g[side][1].to_radians() as f64);
                    let q = glam::DQuat::from_rotation_y(yaw) * glam::DQuat::from_rotation_x(-pitch);
                    let (axis, angle) = q.to_axis_angle();
                    out[*j] = (axis * angle).as_vec3().to_array();
                }
            }
        }
        out
    }

    /// GNM parameters for a face input: the controls through the rig (those it cannot drive left out: `undriven`), the
    /// gaze on the eye joints, and `identity`. A jaw edit in millimetres or a jaw joint angle is refused (GNM opens its jaw through `jaw_open`).
    pub fn params(&self, identity: &[f32], input: &FaceInput) -> Result<Params, String> {
        if !input.jaw.is_zero() || input.jaw_joint_deg != 0.0 {
            return Err("GNM has no jaw joint: open and move its jaw with the jaw controls".into());
        }
        Ok(Params { identity: identity.to_vec(), expression: self.expression(&input.expression)?, rotations: self.rotations(input.gaze), translation: [0.0; 3] })
    }

    /// Adds a frame of frg-face's eye motion generator to a face input: its twelve channels through frg-facesolve's
    /// eye channel table onto the controls (clamped at 1), and its directions as the gaze.
    pub fn add_eyes(&self, frame: &EyeFrame, input: &mut FaceInput) {
        input.gaze = Some([[frame.eyes[0].yaw, frame.eyes[0].pitch], [frame.eyes[1].yaw, frame.eyes[1].pitch]]);
        let table = frg_facesolve::eye_channel_controls();
        for (e, side) in [(0usize, "l"), (1usize, "r")] {
            for (k, channel) in EYE_CHANNELS.iter().enumerate() {
                let value = frame.eyes[e].channels[k];
                if value <= 0.0 {
                    continue;
                }
                for (pattern, w) in table.get(*channel).map_or(&[][..], |v| v.as_slice()) {
                    let id = pattern.replace("{s}", side);
                    if self.index.get(&id).is_some_and(|c| !self.controls[*c].1.is_empty()) {
                        let slot = input.expression.entry(id).or_default();
                        *slot = (*slot + value * w).min(1.0);
                    }
                }
            }
        }
    }
}
