use std::collections::BTreeMap;

use frg_body::{BodyModel, Evaluated, Options, Pose, Shape};
use frg_core::{Document, Morph};
use frg_face::{EyeFrame, EYE_CHANNELS};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::controls::{tables, Control};
use crate::head::{landmarks, Head, Landmark};
use crate::jaw::{JawEdit, JawMotion, JawRig};

const EXPRESSION_GROUP: &str = "expression";

/// What the face does on top of the body's shape and pose: control values by id (0..1; opposed pairs net out),
/// the jaw edit on the neutral face, each eye's direction in degrees (yaw toward the character's left, pitch up;
/// index 0 is the left eye), and an extra rest opening of the jaw by its joint in degrees (skinned, so the body's
/// pose correctives see it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceInput {
    pub expression: BTreeMap<String, f32>,
    pub jaw: JawEdit,
    pub gaze: Option<[[f32; 2]; 2]>,
    pub jaw_joint_deg: f32,
}

/// A face rig on a frg-body base: our named controls over MHR's 72-shape expression basis, the jaw edits, the eye
/// joints the gaze turns, and the mapping from the eye motion generator's channels. On a base without an expression
/// basis (MPFB2) the jaw edits and the gaze work and the controls report that the base has no expressions.
#[derive(Debug, Clone)]
pub struct FaceRig {
    pub head: Head,
    pub landmarks: Vec<Landmark>,
    pub jaw: JawRig,
    terms: Vec<Vec<(usize, f32)>>,
    index: BTreeMap<String, usize>,
    opposed: Vec<(usize, usize)>,
    by_component: BTreeMap<String, usize>,
    eyes: [Option<usize>; 2],
    eye_rest: [Quat; 2],
    jaw_rest: Quat,
}

fn rest_rotations(model: &BodyModel) -> Result<Vec<Quat>, String> {
    let opts = Options { height_m: None, correctives: false, ground: false, plant_feet: false };
    let e = model.evaluate(&Shape::default(), &Pose::default(), &opts)?;
    Ok(e.joints.iter().map(|m| m.to_scale_rotation_translation().1.normalize()).collect())
}

impl FaceRig {
    pub fn new(model: &BodyModel) -> Result<FaceRig, String> {
        let head = Head::new(model)?;
        let marks = landmarks(model, &head)?;
        let jaw = JawRig::new(model, &head, &marks)?;
        let t = tables();
        let by_component: BTreeMap<String, usize> = model.components.iter().enumerate().filter(|(_, c)| c.group == EXPRESSION_GROUP).map(|(i, c)| (c.name.clone(), i)).collect();
        let mut terms = Vec::with_capacity(t.controls.len());
        let mut index = BTreeMap::new();
        for (k, c) in t.controls.iter().enumerate() {
            index.insert(c.id.clone(), k);
            terms.push(c.mhr.iter().filter_map(|(name, w)| by_component.get(name).map(|i| (*i, *w))).collect());
        }
        let opposed = t.opposed.iter().filter_map(|(a, b)| Some((*index.get(a)?, *index.get(b)?))).collect();
        let rot = rest_rotations(model)?;
        let eye = |name: &str| model.joint(name).filter(|j| model.descends_from(*j, model.role("head").and_then(|r| r.first().copied()).unwrap_or(usize::MAX)));
        let eyes = [eye("l_eye"), eye("r_eye")];
        let eye_rest = [eyes[0].map_or(Quat::IDENTITY, |j| rot[j]), eyes[1].map_or(Quat::IDENTITY, |j| rot[j])];
        let jaw_rest = jaw.joint.map_or(Quat::IDENTITY, |j| rot[j]);
        Ok(FaceRig { head, landmarks: marks, jaw, terms, index, opposed, by_component, eyes, eye_rest, jaw_rest })
    }

    /// Whether the base has an expression basis the controls drive.
    pub fn has_expressions(&self) -> bool {
        !self.by_component.is_empty()
    }

    /// The controls this base can drive (every control whose shapes it has).
    pub fn controls(&self) -> Vec<&'static Control> {
        tables().controls.iter().zip(&self.terms).filter(|(_, t)| !t.is_empty()).map(|(c, _)| c).collect()
    }

    /// The eye joints the gaze turns, left then right.
    pub fn eye_joints(&self) -> [Option<usize>; 2] {
        self.eyes
    }

    /// The expression shape weights (by model component index) of control values, after opposed pairs net out and
    /// each control is clamped to 0..1. Unknown ids are an error; on a base with no expression basis any non-zero
    /// control is.
    pub fn weights(&self, expression: &BTreeMap<String, f32>) -> Result<BTreeMap<usize, f32>, String> {
        let mut values = vec![0.0f32; self.terms.len()];
        for (id, v) in expression {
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
        let mut out: BTreeMap<usize, f32> = BTreeMap::new();
        for (k, v) in values.iter().enumerate() {
            let v = v.clamp(0.0, 1.0);
            if v == 0.0 {
                continue;
            }
            if self.terms[k].is_empty() {
                return Err(format!("this base has no expression shapes for {}", tables().controls[k].id));
            }
            for (c, w) in &self.terms[k] {
                *out.entry(*c).or_default() += v * w;
            }
        }
        Ok(out)
    }

    /// Adds the eye motion generator's channels and directions to a face input: each channel drives the controls
    /// the table names for its side (summed onto what the input already holds, clamped at 1), and the gaze becomes
    /// the frame's eye directions. On a base without expressions only the gaze is set.
    pub fn add_eyes(&self, frame: &EyeFrame, input: &mut FaceInput) {
        input.gaze = Some([[frame.eyes[0].yaw, frame.eyes[0].pitch], [frame.eyes[1].yaw, frame.eyes[1].pitch]]);
        if !self.has_expressions() {
            return;
        }
        let t = tables();
        for (e, side) in [(0usize, "l"), (1usize, "r")] {
            for (k, channel) in EYE_CHANNELS.iter().enumerate() {
                let value = frame.eyes[e].channels[k];
                if value <= 0.0 {
                    continue;
                }
                for (pattern, w) in t.eye_channels.get(*channel).map_or(&[][..], |v| v.as_slice()) {
                    let id = pattern.replace("{s}", side);
                    if self.index.contains_key(&id) {
                        let slot = input.expression.entry(id).or_default();
                        *slot = (*slot + value * w).min(1.0);
                    }
                }
            }
        }
    }

    fn split(&self, shape: &Shape) -> (Shape, BTreeMap<usize, f32>) {
        let mut neutral = shape.clone();
        let mut extra = BTreeMap::new();
        neutral.components.retain(|name, v| match self.by_component.get(name) {
            Some(i) => {
                extra.insert(*i, *v);
                false
            }
            None => true,
        });
        (neutral, extra)
    }

    fn deltas(model: &BodyModel, weights: &BTreeMap<usize, f32>, count: usize) -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; count];
        for (c, w) in weights {
            model.add_component(*c, &mut out, *w);
        }
        out
    }

    /// The rest-space offsets of a face, for `BodyModel::evaluate_with`, with the neutral shape to evaluate them on:
    /// the shape without its expression components (their values join the face's), the face `layer` (a sculpt or
    /// precision layer from this crate, model units) added to the neutral, the jaw edit applied there, and the
    /// expression's deltas carried through the jaw edit, so expressions act on the edited jaw.
    pub fn offsets(&self, model: &BodyModel, shape: &Shape, input: &FaceInput, layer: Option<&[Vec3]>) -> Result<(Shape, Vec<Vec3>), String> {
        model.check(shape)?;
        let (neutral, extra) = self.split(shape);
        let mut weights = self.weights(&input.expression)?;
        for (c, v) in extra {
            *weights.entry(c).or_default() += v;
        }
        let rest = model.rest(&neutral);
        let n = rest.positions.len();
        let mut positions = rest.positions.clone();
        if let Some(l) = layer {
            for (p, d) in positions.iter_mut().zip(l) {
                *p += *d;
            }
        }
        let deltas = Self::deltas(model, &weights, n);
        let carried = self.jaw.apply(&input.jaw, &positions, &rest.joints, &deltas);
        let mut out: Vec<Vec3> = (0..n).map(|v| positions[v] - rest.positions[v] + carried[v]).collect();
        out.truncate(model.vertex_count());
        Ok((neutral, out))
    }

    /// The pose with the face's joint rotations added: each eye joint turned to its gaze (in the head's rest frame,
    /// so it moves with the head) and the jaw joint opened by `jaw_joint_deg`, composed after any rotation the pose
    /// already gives those joints.
    pub fn pose(&self, model: &BodyModel, pose: &Pose, input: &FaceInput) -> Pose {
        let mut out = pose.clone();
        let mut turn = |joint: usize, rest: Quat, world: Quat| {
            let local = (rest.inverse() * world * rest).normalize();
            let name = model.joints[joint].clone();
            let before = out.rotations.get(&name).map_or(Quat::IDENTITY, |q| Quat::from_array(*q).normalize());
            out.rotations.insert(name, (before * local).normalize().to_array());
        };
        if let Some(g) = input.gaze {
            for ((joint, rest), [yaw, pitch]) in self.eyes.iter().zip(self.eye_rest).zip(g) {
                if let Some(j) = joint {
                    if yaw.is_finite() && pitch.is_finite() && (yaw != 0.0 || pitch != 0.0) {
                        turn(*j, rest, Quat::from_rotation_y(yaw.to_radians()) * Quat::from_rotation_x(-pitch.to_radians()));
                    }
                }
            }
        }
        if let Some(j) = self.jaw.joint {
            if input.jaw_joint_deg.is_finite() && input.jaw_joint_deg != 0.0 {
                turn(j, self.jaw_rest, Quat::from_rotation_x(input.jaw_joint_deg.clamp(-5.0, 40.0).to_radians()));
            }
        }
        out
    }

    /// Evaluates the body with the face: the jaw edit on the neutral face, the expression carried through it, the
    /// face layer, then the body's own pose, pose correctives (which see the eye and jaw joint rotations), skinning,
    /// height pin and grounding.
    pub fn evaluate(&self, model: &BodyModel, shape: &Shape, pose: &Pose, opts: &Options, input: &FaceInput, layer: Option<&[Vec3]>) -> Result<Evaluated, String> {
        let (neutral, offsets) = self.offsets(model, shape, input, layer)?;
        let pose = self.pose(model, pose, input);
        model.evaluate_with(&neutral, &pose, opts, &offsets)
    }

    /// The lower jaw's rigid motion for this face: the edit's rigid part and the fit of the expression's jaw controls
    /// (open, forward, sideways) on the edited jaw, in the model's rest space and units.
    pub fn jaw_motion(&self, model: &BodyModel, shape: &Shape, input: &FaceInput, layer: Option<&[Vec3]>) -> Result<JawMotion, String> {
        model.check(shape)?;
        let (neutral, extra) = self.split(shape);
        let jaw_only: BTreeMap<String, f32> = input.expression.iter().filter(|(id, _)| tables().controls.iter().any(|c| &c.id == *id && c.group == "jaw")).map(|(k, v)| (k.clone(), *v)).collect();
        let mut weights = self.weights(&jaw_only)?;
        for (c, v) in extra {
            if model.components[c].name.starts_with("jaw") {
                *weights.entry(c).or_default() += v;
            }
        }
        let rest = model.rest(&neutral);
        let mut positions = rest.positions.clone();
        if let Some(l) = layer {
            for (p, d) in positions.iter_mut().zip(l) {
                *p += *d;
            }
        }
        let deltas = Self::deltas(model, &weights, positions.len());
        let with = self.jaw.apply(&input.jaw, &positions, &rest.joints, &deltas);
        let without = self.jaw.apply(&input.jaw, &positions, &rest.joints, &[]);
        let carried: Vec<Vec3> = with.iter().zip(&without).map(|(a, b)| *a - *b).collect();
        Ok(self.jaw.motion(&input.jaw, &positions, &rest.joints, &carried))
    }

    /// Writes every control this base drives as a morph target on the first mesh of `doc`, a document from
    /// `BodyModel::rigged(shape, opts)`: each target is the control's full-weight deltas carried through the jaw edit
    /// of `input`, in the document's metres. Existing targets of the same name are replaced; the weights are the
    /// input's control values. Returns the number of targets written.
    pub fn write_morphs(&self, model: &BodyModel, shape: &Shape, opts: &Options, input: &FaceInput, doc: &mut Document) -> Result<usize, String> {
        model.check(shape)?;
        let (neutral, _) = self.split(shape);
        let standing = model.rest_standing(shape)?;
        let floor = standing.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let crown = model.crown().iter().map(|i| standing[*i as usize].y).fold(f32::NEG_INFINITY, f32::max);
        let extent = (crown - floor).max(1e-6);
        let scale = match opts.height_m {
            Some(h) if h > 0.0 && h.is_finite() => h / extent,
            Some(h) => return Err(format!("height {h} m is not a height")),
            None => model.metres_per_unit,
        };
        let key = |p: Vec3| [(p.x * scale).to_bits(), ((p.y - floor) * scale).to_bits(), (p.z * scale).to_bits()];
        let mut welded: BTreeMap<[u32; 3], u32> = BTreeMap::new();
        for (v, p) in standing.iter().enumerate() {
            welded.entry(key(*p)).or_insert(v as u32);
        }
        let mesh = doc.meshes.first_mut().ok_or("the document has no mesh")?;
        let map: Vec<Option<u32>> = mesh.positions.iter().map(|p| welded.get(&[p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]).copied()).collect();
        let found = map.iter().filter(|m| m.is_some()).count();
        if found * 10 < map.len() * 9 {
            return Err(format!("the document's mesh does not match this body ({found} of {} vertices found); pass the document from rigged with the same shape and options", map.len()));
        }
        let rest = model.rest(&neutral);
        let mut written = 0;
        for (k, control) in tables().controls.iter().enumerate() {
            if self.terms[k].is_empty() {
                continue;
            }
            let weights: BTreeMap<usize, f32> = self.terms[k].iter().copied().collect();
            let deltas = Self::deltas(model, &weights, rest.positions.len());
            let with = self.jaw.apply(&input.jaw, &rest.positions, &rest.joints, &deltas);
            let without = self.jaw.apply(&input.jaw, &rest.positions, &rest.joints, &[]);
            let positions: Vec<[f32; 3]> = map.iter().map(|m| m.map_or([0.0; 3], |v| ((with[v as usize] - without[v as usize]) * scale).to_array())).collect();
            let weight = input.expression.get(&control.id).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let morph = Morph { name: control.id.clone(), positions, normals: Vec::new() };
            match mesh.morphs.iter().position(|m| m.name == control.id) {
                Some(at) => {
                    mesh.morphs[at] = morph;
                    mesh.morph_weights.resize(mesh.morphs.len(), 0.0);
                    mesh.morph_weights[at] = weight;
                }
                None => {
                    mesh.morphs.push(morph);
                    mesh.morph_weights.resize(mesh.morphs.len() - 1, 0.0);
                    mesh.morph_weights.push(weight);
                }
            }
            written += 1;
        }
        Ok(written)
    }
}
