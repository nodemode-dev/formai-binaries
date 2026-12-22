use frg_core::{Document, Joint, Mesh, Node, SkinSet, Skeleton, Units};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::pack::BodyModel;
use crate::pose::{self, Local, Pose};
use crate::shape::{Rest, Shape};

const PLANT_LIMIT: f32 = 0.26;

/// How a body is evaluated. `height_m` pins the rest height (floor to crown) exactly; without it the model's own
/// size is kept. `correctives` runs MHR's pose corrective network and is off unless an app turns it on (since
/// 0.17.0; the method may be covered by third-party patents, see `CORRECTIVES_WARNING`). In a record it is
/// `mhr_correctives_opt_in`: records of 0.16.0 and earlier wrote `correctives: true` from the old default, so that
/// name is no longer read and they load as off. `ground` puts the lowest vertex of the posed body on y = 0; `plant_feet` also rolls the
/// whole body about the pelvis so both soles touch the floor in the asymmetric presets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Options {
    #[serde(default)]
    pub height_m: Option<f32>,
    #[serde(default, rename = "mhr_correctives_opt_in")]
    pub correctives: bool,
    #[serde(default = "yes")]
    pub ground: bool,
    #[serde(default = "yes")]
    pub plant_feet: bool,
}

fn yes() -> bool {
    true
}

/// The text an app shows once per session when a person turns MHR's pose correctives on.
pub const CORRECTIVES_WARNING: &str = "MHR pose correctives may be covered by third-party patents. Turn them on only if you have the right to use them.";

impl Default for Options {
    fn default() -> Self {
        Options { height_m: None, correctives: false, ground: true, plant_feet: true }
    }
}

impl Options {
    /// These options with MHR's pose correctives switched on or off. An app calls it with `true` only after a
    /// person chose the setting and was shown `CORRECTIVES_WARNING`.
    pub fn with_correctives(self, on: bool) -> Options {
        Options { correctives: on, ..self }
    }
}

/// An evaluated body in metres, Y up: welded positions and normals with triangle indices, each joint's world
/// matrix, and the local matrices that pose the document `BodyModel::rigged` gives to the same place (without the
/// correctives, which are a rest-space shape).
#[derive(Debug, Clone, Default)]
pub struct Evaluated {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub joints: Vec<Mat4>,
    pub locals: Vec<Mat4>,
    pub scale: f32,
    pub height_m: f32,
    pub roll: f32,
}

/// A mesh split at texture seams, for a renderer: one vertex per (position, texture coordinate) pair.
#[derive(Debug, Clone, Default)]
pub struct RenderMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

fn matrix(l: &Local) -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::splat(l.s), l.r, l.t)
}

fn normals(positions: &[Vec3], triangles: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for t in triangles {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        acc[a] += n;
        acc[b] += n;
        acc[c] += n;
    }
    acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array()).collect()
}

struct Standing {
    base: Vec<Local>,
    shaped: Vec<Local>,
    doc: Document,
    positions: Vec<Vec3>,
}

impl BodyModel {
    fn extent(&self, positions: &[Vec3]) -> (f32, f32) {
        let floor = positions.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let crown = self.crown.iter().map(|i| positions[*i as usize].y).fold(f32::NEG_INFINITY, f32::max);
        (floor, (crown - floor).max(1e-6))
    }

    fn standing(&self, shape: &Shape, rest: &Rest) -> Standing {
        let base = pose::rest_locals(self, rest);
        let mut shaped = base.clone();
        let m = self.mesh_vertices;
        let mesh = Mesh { name: self.name.clone(), positions: rest.positions[..m].iter().map(|p| p.to_array()).collect(), skin: self.skin_sets(m, |i| i), ..Default::default() };
        let doc = self.document(mesh, &base);
        let mut positions = rest.positions[..m].to_vec();
        if self.transform.is_some() && !shape.parameters.is_empty() {
            let params = self.parameter_vector(&[&shape.parameters]);
            pose::apply_parameters(self, &mut shaped, &params);
            let mats: Vec<Mat4> = shaped.iter().map(matrix).collect();
            positions = frg_drive::lbs(&doc, &mats).into_iter().next().unwrap_or_default().into_iter().map(Vec3::from).collect();
        }
        Standing { base, shaped, doc, positions }
    }

    fn scale_for(&self, positions: &[Vec3], opts: &Options) -> Result<(f32, f32, f32), String> {
        let (floor, extent) = self.extent(positions);
        let scale = match opts.height_m {
            Some(h) if h > 0.0 && h.is_finite() => h / extent,
            Some(h) => return Err(format!("height {h} m is not a height")),
            None => self.metres_per_unit,
        };
        Ok((floor, extent, scale))
    }

    fn skin_sets(&self, count: usize, vertex: impl Fn(usize) -> usize) -> Vec<SkinSet> {
        let k = self.influences;
        let sets = k.div_ceil(4);
        let mut out: Vec<SkinSet> = (0..sets).map(|_| SkinSet { joints: vec![[0; 4]; count], weights: vec![[0.0; 4]; count] }).collect();
        for i in 0..count {
            let v = vertex(i);
            for slot in 0..k {
                out[slot / 4].joints[i][slot % 4] = self.skin_joints[v * k + slot];
                out[slot / 4].weights[i][slot % 4] = self.skin_weights[v * k + slot];
            }
        }
        out
    }

    fn document(&self, mesh: Mesh, locals: &[Local]) -> Document {
        let world = pose::world(self, locals);
        let mut nodes = vec![Node { name: self.name.clone(), meshes: vec![0], skinned: true, ..Default::default() }];
        let mut joints = Vec::with_capacity(locals.len());
        for (j, l) in locals.iter().enumerate() {
            let parent = self.parents[j];
            nodes.push(Node {
                name: self.joints[j].clone(),
                parent: parent.map(|p| p + 1),
                translation: l.t.to_array(),
                rotation: l.r.to_array(),
                scale: [l.s; 3],
                ..Default::default()
            });
            let bind = Mat4::from_scale_rotation_translation(Vec3::splat(world[j].s), world[j].r, world[j].p);
            joints.push(Joint { name: self.joints[j].clone(), node: j + 1, parent, inverse_bind: bind.inverse().to_cols_array() });
        }
        for j in 0..locals.len() {
            if let Some(p) = self.parents[j] {
                nodes[p + 1].children.push(j + 1);
            }
        }
        Document {
            name: self.name.clone(),
            source_format: Some("f3body".into()),
            meshes: vec![mesh],
            nodes,
            skeleton: Some(Skeleton { joints }),
            units: Units::named("m", "frg-body").unwrap_or_default(),
            ..Default::default()
        }
    }

    fn posed_locals(&self, rest: &Rest, base: &[Local], shape: &Shape, pose: &Pose) -> Result<Vec<Local>, String> {
        let mut locals = base.to_vec();
        if self.transform.is_some() {
            for name in pose.parameters.keys() {
                if !self.parameters.iter().any(|p| p == name) {
                    return Err(format!("{} has no parameter {name}", self.name));
                }
            }
            let params = self.parameter_vector(&[&shape.parameters, &pose.parameters]);
            pose::apply_parameters(self, &mut locals, &params);
        } else if !pose.parameters.is_empty() {
            return Err(format!("{} takes no model parameters", self.name));
        }
        if let Some(preset) = pose.preset {
            pose::apply_preset(self, rest, &mut locals, preset);
        }
        pose::apply_rotations(self, &mut locals, &pose.rotations)?;
        Ok(locals)
    }

    fn correctives(&self, base: &[Local], posed: &[Local]) -> Option<Vec<Vec3>> {
        let w1 = self.w1.as_ref()?;
        let hidden = w1.apply(&pose::features(self, base, posed));
        let mut out = vec![Vec3::ZERO; self.base.len()];
        for (h, block) in hidden.iter().zip(&self.w2) {
            if *h > 0.0 {
                block.add_to(&mut out, *h);
            }
        }
        Some(out)
    }

    /// Whether this model carries MHR's pose corrective network, so an app can show the opt-in only where it
    /// does something (MPFB2 has none).
    pub fn has_correctives(&self) -> bool {
        self.w1.is_some()
    }

    /// Evaluates a body: shape blend, skeleton from shape, pose (parameters, preset, rotations), pose correctives
    /// when `Options::correctives` is on (off by default), linear blend skinning through frg-drive, normals, the
    /// height pin, grounding and planting.
    pub fn evaluate(&self, shape: &Shape, pose: &Pose, opts: &Options) -> Result<Evaluated, String> {
        self.evaluate_with(shape, pose, opts, &[])
    }

    /// The mesh vertices of the shaped body standing at rest, in the model's own units, before the height pin:
    /// the rest shape, with MHR's bone proportion channels applied by skinning when the shape sets any. The
    /// height pin and frg-measure's tapes measure this body.
    pub fn rest_standing(&self, shape: &Shape) -> Result<Vec<Vec3>, String> {
        self.check(shape)?;
        let rest = self.rest(shape);
        Ok(self.standing(shape, &rest).positions)
    }

    /// The standing rest body as a `Rest`: the mesh vertices of `rest_standing` and the joints where its
    /// proportion channels put them (the model's own units, before the height pin).
    pub fn rest_frame(&self, shape: &Shape) -> Result<Rest, String> {
        self.check(shape)?;
        let rest = self.rest(shape);
        let s = self.standing(shape, &rest);
        let joints = pose::world(self, &s.shaped).iter().map(|f| f.p).collect();
        Ok(Rest { positions: s.positions, joints, coefficients: rest.coefficients })
    }

    /// How much wider than the default body of this model the shaped body is where the arms and thighs hang:
    /// the torso's half-width over the shoulder joints' half-spacing, and the thigh's mean radius over the hip
    /// joints' half-spacing, each divided by the default body's (1 is the default, above 1 the limbs need more
    /// abduction to clear the body).
    pub fn clearance(&self, shape: &Shape) -> Result<[f32; 2], String> {
        let (arm, leg) = pose::widths(self, &self.rest_frame(shape)?);
        Ok([arm / self.width_default.0, leg / self.width_default.1])
    }

    /// `evaluate` with extra rest-space offsets per mesh vertex (the model's own units, before the height pin),
    /// added after the shape and before the correctives and skinning, the way a face layer from frg-facesolve
    /// is posed with the body. Offsets do not move the skeleton or the height pin; missing entries add nothing.
    pub fn evaluate_with(&self, shape: &Shape, pose: &Pose, opts: &Options, offsets: &[Vec3]) -> Result<Evaluated, String> {
        self.evaluate_moved(shape, pose, opts, offsets, None)
    }

    /// `evaluate` with rest-space offsets per mesh vertex and per joint (the model's own units, before the
    /// height pin), as an edit layer that changes proportions gives them (frg-layers' `Applied::joints`): both
    /// are added to the shaped rest body before the skeleton is built, so the joints move with the layer, the
    /// skinning bends about the moved joints and the height pin measures the layered body. Missing entries add
    /// nothing; with no offsets it equals `evaluate`.
    pub fn evaluate_layered(&self, shape: &Shape, pose: &Pose, opts: &Options, offsets: &[Vec3], joints: &[Vec3]) -> Result<Evaluated, String> {
        self.evaluate_moved(shape, pose, opts, offsets, Some(joints))
    }

    fn evaluate_moved(&self, shape: &Shape, pose: &Pose, opts: &Options, offsets: &[Vec3], joints: Option<&[Vec3]>) -> Result<Evaluated, String> {
        self.check(shape)?;
        let mut rest = self.rest(shape);
        if let Some(moved) = joints {
            for (p, x) in rest.positions.iter_mut().zip(offsets) {
                *p += *x;
            }
            for (p, x) in rest.joints.iter_mut().zip(moved) {
                *p += *x;
            }
        }
        let Standing { base, mut doc, positions: standing, .. } = self.standing(shape, &rest);
        if joints.is_none() {
            for (p, x) in doc.meshes[0].positions.iter_mut().zip(offsets) {
                *p = (Vec3::from(*p) + *x).to_array();
            }
        }
        let posed = self.posed_locals(&rest, &base, shape, pose)?;
        let (floor, extent, scale) = self.scale_for(&standing, opts)?;
        if opts.correctives {
            if let Some(d) = self.correctives(&base, &posed) {
                for (p, x) in doc.meshes[0].positions.iter_mut().zip(&d) {
                    *p = (Vec3::from(*p) + *x).to_array();
                }
            }
        }
        let mats: Vec<Mat4> = posed.iter().map(matrix).collect();
        let skinned = frg_drive::lbs(&doc, &mats).into_iter().next().unwrap_or_default();
        let to_metres = Mat4::from_translation(Vec3::new(0.0, -floor * scale, 0.0)) * Mat4::from_scale(Vec3::splat(scale));
        let mut positions: Vec<Vec3> = skinned.iter().map(|p| to_metres.transform_point3(Vec3::from(*p))).collect();
        let frames = pose::world(self, &posed);
        let pelvis = self.role("pelvis").and_then(|r| r.first().copied()).map_or(Vec3::ZERO, |p| to_metres.transform_point3(frames[p].p));
        let mut roll = 0.0f32;
        if opts.ground && opts.plant_feet && pose.preset.is_some_and(|p| p.asymmetric()) && !self.foot_vertices[0].is_empty() && !self.foot_vertices[1].is_empty() {
            for _ in 0..4 {
                let q = Quat::from_rotation_z(roll);
                let lowest = |side: usize| {
                    self.foot_vertices[side]
                        .iter()
                        .map(|i| pelvis + q * (positions[*i as usize] - pelvis))
                        .min_by(|a, b| a.y.total_cmp(&b.y))
                        .unwrap_or(Vec3::ZERO)
                };
                let (l, r) = (lowest(0), lowest(1));
                if (l.x - r.x).abs() < 1e-4 {
                    break;
                }
                roll = (roll + ((r.y - l.y) / (l.x - r.x)).atan()).clamp(-PLANT_LIMIT, PLANT_LIMIT);
            }
        }
        let planted = Mat4::from_translation(pelvis) * Mat4::from_rotation_z(roll) * Mat4::from_translation(-pelvis);
        for p in positions.iter_mut() {
            *p = planted.transform_point3(*p);
        }
        let lift = if opts.ground { -positions.iter().map(|p| p.y).fold(f32::INFINITY, f32::min) } else { 0.0 };
        let lift = if lift.is_finite() { lift } else { 0.0 };
        for p in positions.iter_mut() {
            p.y += lift;
        }
        let place = Mat4::from_translation(Vec3::new(0.0, lift, 0.0)) * planted * Mat4::from_translation(Vec3::new(0.0, -floor * scale, 0.0));
        let locals: Vec<Mat4> = posed
            .iter()
            .enumerate()
            .map(|(j, l)| {
                let metric = Mat4::from_scale_rotation_translation(Vec3::splat(l.s), l.r, l.t * scale);
                if self.parents[j].is_none() {
                    place * metric
                } else {
                    metric
                }
            })
            .collect();
        let mut joints: Vec<Mat4> = Vec::with_capacity(locals.len());
        for (j, l) in locals.iter().enumerate() {
            let w = self.parents[j].map_or(*l, |p| joints[p] * *l);
            joints.push(w);
        }
        Ok(Evaluated {
            normals: normals(&positions, &self.triangles),
            positions: positions.iter().map(|p| p.to_array()).collect(),
            indices: self.triangles.iter().flatten().copied().collect(),
            joints,
            locals,
            scale,
            height_m: extent * scale,
            roll,
        })
    }

    /// The evaluated body split at texture seams, for a renderer.
    pub fn render_mesh(&self, e: &Evaluated) -> RenderMesh {
        RenderMesh {
            positions: self.render.iter().map(|(v, _)| e.positions[*v as usize]).collect(),
            normals: self.render.iter().map(|(v, _)| e.normals[*v as usize]).collect(),
            uvs: self.render.iter().map(|(_, t)| self.uv[*t as usize]).collect(),
            indices: self.render_triangles.iter().flatten().copied().collect(),
        }
    }

    /// A rigged, skinned frg-core document of the shaped body at rest, in metres with its floor at y = 0, split at
    /// texture seams. `Evaluated::locals` of the same shape and options pose it with frg-drive (without correctives).
    pub fn rigged(&self, shape: &Shape, opts: &Options) -> Result<Document, String> {
        self.check(shape)?;
        let rest = self.rest(shape);
        let Standing { shaped: mut base, positions: standing, .. } = self.standing(shape, &rest);
        let (floor, _, scale) = self.scale_for(&standing, opts)?;
        for (j, l) in base.iter_mut().enumerate() {
            l.t *= scale;
            if self.parents[j].is_none() {
                l.t.y -= floor * scale;
            }
        }
        let place = |p: Vec3| Vec3::new(p.x * scale, (p.y - floor) * scale, p.z * scale);
        let positions: Vec<Vec3> = self.render.iter().map(|(v, _)| place(standing[*v as usize])).collect();
        let mut mesh = Mesh {
            name: self.name.clone(),
            positions: positions.iter().map(|p| p.to_array()).collect(),
            uvs: self.render.iter().map(|(_, t)| self.uv[*t as usize]).collect(),
            indices: self.render_triangles.iter().flatten().copied().collect(),
            skin: self.skin_sets(self.render.len(), |i| self.render[i].0 as usize),
            ..Default::default()
        };
        mesh.compute_normals();
        Ok(self.document(mesh, &base))
    }
}
