use glam::{DMat3, DMat4, DVec3, DVec4, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::adult::Shape;
use crate::pack::GnmModel;

const EPSILON: f64 = 1e-8;

// The evaluation in this file is a Rust port of GNM's gnm_common.py, gnm_xnp.py, gnm_numpy.py and gnm_landmarks.py,
// Copyright 2026 Google LLC, Apache-2.0, changed (rewritten in Rust, double precision, no pose correctives, the adult
// range check); see NOTICE.md.

/// GNM's parameters: identity and expression coefficients (missing values are zero), one axis-angle rotation in
/// radians per joint in the world-aligned frame (neck, head, left eye, right eye; missing joints are zero), and the
/// root translation in metres.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub identity: Vec<f32>,
    pub expression: Vec<f32>,
    pub rotations: Vec<[f32; 3]>,
    pub translation: [f32; 3],
}

/// An evaluated GNM head in metres: the posed vertices, their area-weighted unit normals over the triangles, the
/// bind-pose vertices (identity and expression applied, before skinning), the bind-pose joints and each joint's
/// posed world transform. Only `GnmModel::evaluate` and `evaluate_with` make one; `GnmHead::evaluate` and
/// `GnmModel::render_mesh` measure it again and refuse one whose vertices were since moved out of the adult range.
#[derive(Debug, Clone, Default)]
pub struct Evaluated {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub bind: Vec<[f32; 3]>,
    pub joints: Vec<[f32; 3]>,
    pub transforms: Vec<Mat4>,
    pub(crate) shape: Shape,
}

/// Rodrigues' formula as GNM writes it: the angle is the norm floored at the square root of 1e-8, so a zero
/// rotation gives the identity.
pub fn axis_angle(r: [f64; 3]) -> DMat3 {
    let v = DVec3::from_array(r);
    let angle = v.length_squared().max(EPSILON).sqrt();
    let a = v / angle;
    let k = DMat3::from_cols(DVec3::new(0.0, a.z, -a.y), DVec3::new(-a.z, 0.0, a.x), DVec3::new(a.y, -a.x, 0.0));
    DMat3::IDENTITY + k * angle.sin() + (k * k) * (1.0 - angle.cos())
}

fn affine(r: DMat3, t: DVec3) -> DMat4 {
    DMat4::from_cols(r.x_axis.extend(0.0), r.y_axis.extend(0.0), r.z_axis.extend(0.0), DVec4::new(t.x, t.y, t.z, 1.0))
}

impl GnmModel {
    fn check(&self, p: &Params) -> Result<(), String> {
        if p.identity.len() > self.identity_dim() {
            return Err(format!("{} identity values for {} components", p.identity.len(), self.identity_dim()));
        }
        if p.expression.len() > self.expression_dim() {
            return Err(format!("{} expression values for {} components", p.expression.len(), self.expression_dim()));
        }
        if p.rotations.len() > self.joint_count() {
            return Err(format!("{} rotations for {} joints", p.rotations.len(), self.joint_count()));
        }
        let finite = p.identity.iter().chain(&p.expression).chain(p.rotations.iter().flatten()).chain(&p.translation).all(|x| x.is_finite());
        if !finite {
            return Err("a GNM parameter is not finite".into());
        }
        self.check_adult(&p.identity)
    }

    pub(crate) fn covers(&self, positions: usize) -> Result<(), String> {
        if positions == self.vertex_count() {
            return Ok(());
        }
        Err(format!("{positions} vertex values for GNM's {} vertices", self.vertex_count()))
    }

    /// The bind-pose vertices: template plus the identity and expression bases at the coefficients given.
    pub(crate) fn bind_pose(&self, identity: &[f32], expression: &[f32]) -> Vec<DVec3> {
        let mut out = self.template.clone();
        for (c, w) in self.identity.iter().zip(identity) {
            if *w != 0.0 {
                c.add_to(&mut out, *w as f64);
            }
        }
        self.add_expression(&mut out, expression);
        out
    }

    fn add_expression(&self, out: &mut [DVec3], expression: &[f32]) {
        for (c, w) in self.expression.iter().zip(expression) {
            if *w != 0.0 {
                c.add_to(out, *w as f64);
            }
        }
    }

    /// The bind-pose joints: template joints plus the joint identity basis at the coefficients given.
    pub(crate) fn joints_bind(&self, identity: &[f32]) -> Vec<DVec3> {
        let j = self.joint_count();
        let mut out = self.joint_template.clone();
        for (k, w) in identity.iter().enumerate().take(self.identity_dim()) {
            if *w == 0.0 {
                continue;
            }
            for (jj, o) in out.iter_mut().enumerate() {
                let d = self.joint_identity[k * j + jj];
                *o += DVec3::new(d[0] as f64, d[1] as f64, d[2] as f64) * (*w as f64);
            }
        }
        out
    }

    /// Each joint's posed world transform, by forward kinematics over the bind-pose joints: the root's local
    /// translation is its position plus `translation`, every other joint's is its offset from its parent, and its
    /// local rotation is its axis-angle rotation.
    pub(crate) fn joint_transforms(&self, joints: &[DVec3], rotations: &[[f32; 3]], translation: [f32; 3]) -> Vec<DMat4> {
        let mut out: Vec<DMat4> = Vec::with_capacity(joints.len());
        for (k, p) in joints.iter().enumerate() {
            let r = rotations.get(k).map_or(DMat3::IDENTITY, |r| axis_angle([r[0] as f64, r[1] as f64, r[2] as f64]));
            let local = match self.parents[k] {
                None => affine(r, *p + DVec3::new(translation[0] as f64, translation[1] as f64, translation[2] as f64)),
                Some(parent) => affine(r, *p - joints[parent]),
            };
            let world = self.parents[k].map_or(local, |parent| out[parent] * local);
            out.push(world);
        }
        out
    }

    /// GNM's linear blend skinning of bind-pose vertices by posed joint transforms.
    pub(crate) fn skin_vertices(&self, bind: &[DVec3], joints: &[DVec3], transforms: &[DMat4]) -> Vec<DVec3> {
        let frames: Vec<(DMat3, DVec3)> = transforms
            .iter()
            .zip(joints)
            .map(|(m, p)| {
                let r = DMat3::from_mat4(*m);
                (r, m.w_axis.truncate() - r * *p)
            })
            .collect();
        bind.iter()
            .zip(&self.skin)
            .map(|(x, influences)| {
                let mut r = DMat3::ZERO;
                let mut t = DVec3::ZERO;
                for (j, w) in influences {
                    let (rj, tj) = &frames[*j as usize];
                    r += *rj * (*w as f64);
                    t += *tj * (*w as f64);
                }
                r * *x + t
            })
            .collect()
    }

    /// Evaluates GNM exactly as its reference implementation does: bind pose, bind-pose joints, forward kinematics,
    /// linear blend skinning. No pose correctives (form3d-gnm does not carry them; frg-gnm's HASHOUT log says why).
    /// An identity outside the adult proportions (`check_adult`) is an error: bring sliders and stored identities
    /// inside with `adult_identity` first.
    pub fn evaluate(&self, p: &Params) -> Result<Evaluated, String> {
        self.evaluate_with(p, &[])
    }

    /// `evaluate` with rest-space offsets per vertex (metres) added to the bind pose before skinning, so a sculpted
    /// layer (frg-facesolve's precision displacement) rides the joints; missing entries add nothing. A layer that
    /// takes the head outside the adult proportions, alone or together with the identity, is an error
    /// (`check_adult_with`): pass layers through `adult_layer` first.
    pub fn evaluate_with(&self, p: &Params, offsets: &[Vec3]) -> Result<Evaluated, String> {
        self.check(p)?;
        let neutral = self.bind_pose(&p.identity, &[]);
        let mut bind = neutral.clone();
        self.add_expression(&mut bind, &p.expression);
        let shape = self.adult.measured.shape(&neutral, &bind);
        if offsets.iter().any(|o| *o != Vec3::ZERO) {
            self.check_layer(&neutral, &self.adult.measured.shape(&neutral, &neutral), offsets)?;
        }
        for (b, o) in bind.iter_mut().zip(offsets) {
            *b += o.as_dvec3();
        }
        let joints = self.joints_bind(&p.identity);
        let transforms = self.joint_transforms(&joints, &p.rotations, p.translation);
        let posed = self.skin_vertices(&bind, &joints, &transforms);
        let positions: Vec<[f32; 3]> = posed.iter().map(|v| v.as_vec3().to_array()).collect();
        Ok(Evaluated {
            normals: self.normals(&positions)?,
            positions,
            bind: bind.iter().map(|v| v.as_vec3().to_array()).collect(),
            joints: joints.iter().map(|v| v.as_vec3().to_array()).collect(),
            transforms: transforms.iter().map(|m| m.as_mat4()).collect(),
            shape,
        })
    }

    /// Whether an evaluation is still what this model made: adult in its bind pose, and posed from it by turns and
    /// moves alone.
    pub(crate) fn check_evaluated(&self, e: &Evaluated) -> Result<(), String> {
        self.covers(e.positions.len())?;
        self.covers(e.bind.len())?;
        self.adult.measured.check(&e.bind, &e.shape)?;
        let rigid = |m: &Mat4| {
            let r = DMat3::from_mat4(m.as_dmat4());
            (r * r.transpose()).abs_diff_eq(DMat3::IDENTITY, 1e-3)
        };
        if e.joints.len() != self.joint_count() || e.transforms.len() != self.joint_count() || !e.transforms.iter().all(rigid) {
            return Err("this GNM head was not made by GnmModel::evaluate".into());
        }
        let wide = |p: &[f32; 3]| Vec3::from(*p).as_dvec3();
        let (bind, joints): (Vec<DVec3>, Vec<DVec3>) = (e.bind.iter().map(wide).collect(), e.joints.iter().map(wide).collect());
        let transforms: Vec<DMat4> = e.transforms.iter().map(|m| m.as_dmat4()).collect();
        let posed = self.skin_vertices(&bind, &joints, &transforms);
        if posed.iter().zip(&e.positions).all(|(a, b)| a.distance(wide(b)) < 1e-4) {
            return Ok(());
        }
        Err("this GNM head was changed after its evaluation; give the change to GnmModel::evaluate_with".into())
    }

    /// Area-weighted unit vertex normals over the triangles, as GNM computes them (a vertex no triangle uses gets
    /// zero). `positions` must hold one per GNM vertex.
    pub fn normals(&self, positions: &[[f32; 3]]) -> Result<Vec<[f32; 3]>, String> {
        self.covers(positions.len())?;
        let mut acc = vec![Vec3::ZERO; positions.len()];
        for t in self.triangles() {
            let (a, b, c) = (Vec3::from(positions[t[0] as usize]), Vec3::from(positions[t[1] as usize]), Vec3::from(positions[t[2] as usize]));
            let n = (b - a).cross(c - a);
            for v in t {
                acc[v as usize] += n;
            }
        }
        Ok(acc.into_iter().map(|n| (n / n.length().max(1e-8)).to_array()).collect())
    }

    /// The head_sparse_68 landmarks of a set of vertex positions: each a barycentric mix of three vertices.
    /// `positions` must hold one per GNM vertex.
    pub fn landmarks(&self, positions: &[[f32; 3]]) -> Result<Vec<[f32; 3]>, String> {
        self.covers(positions.len())?;
        Ok(self
            .landmarks68
            .iter()
            .map(|row| row.iter().fold(Vec3::ZERO, |s, (v, w)| s + Vec3::from(positions[*v as usize]) * *w).to_array())
            .collect())
    }

    /// The landmark definitions: per landmark, three (vertex, weight) pairs.
    pub fn landmark_weights(&self) -> &[[(u32, f32); 3]] {
        &self.landmarks68
    }
}
