use glam::{Mat4, Quat, Vec3};
use serde::Serialize;

use crate::{Channel, Ease, FigMesh, FigTrack, Figure, JointMap, SpringShape};

#[derive(Debug, Clone)]
pub struct Pose {
    pub world: Vec<Mat4>,
    pub skin: Vec<Mat4>,
    pub morphs: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RestPose {
    A,
    T,
    Other,
}

fn span(times: &[f32], t: f32) -> (usize, usize, f32) {
    let after = times.partition_point(|x| *x <= t);
    if after == 0 {
        return (0, 0, 0.0);
    }
    if after >= times.len() {
        return (times.len() - 1, times.len() - 1, 0.0);
    }
    let (a, b) = (times[after - 1], times[after]);
    (after - 1, after, if b > a { (t - a) / (b - a) } else { 0.0 })
}

fn hermite(s: f32, dt: f32) -> [f32; 4] {
    let (s2, s3) = (s * s, s * s * s);
    [2.0 * s3 - 3.0 * s2 + 1.0, (s3 - 2.0 * s2 + s) * dt, -2.0 * s3 + 3.0 * s2, (s3 - s2) * dt]
}

impl FigTrack {
    pub fn at(&self, t: f32) -> [f32; 4] {
        let turn = self.channel == Channel::Turn;
        if self.times.is_empty() || self.values.is_empty() {
            return if turn { [0.0, 0.0, 0.0, 1.0] } else { [0.0; 4] };
        }
        let (a, b, s) = span(&self.times, t);
        let get = |i: usize| self.values.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let out = match self.ease {
            Ease::Step => get(a),
            Ease::Linear if turn => Quat::from_array(get(a)).slerp(Quat::from_array(get(b)), s).to_array(),
            Ease::Linear => std::array::from_fn(|k| get(a)[k] + (get(b)[k] - get(a)[k]) * s),
            Ease::Cubic => {
                let h = hermite(s, self.times[b] - self.times[a]);
                let (p0, m0, p1, m1) = (get(a * 3 + 1), get(a * 3 + 2), get(b * 3 + 1), get(b * 3));
                std::array::from_fn(|k| h[0] * p0[k] + h[1] * m0[k] + h[2] * p1[k] + h[3] * m1[k])
            }
        };
        if turn {
            let q = Quat::from_array(out);
            if q.length_squared() > 1e-12 { q.normalize().to_array() } else { [0.0, 0.0, 0.0, 1.0] }
        } else {
            out
        }
    }
}

impl FigMesh {
    pub fn posed(&self, pose: &Pose, mesh: usize) -> Vec<[f32; 3]> {
        let mut at = self.positions.clone();
        let given = pose.morphs.get(mesh).map(Vec::as_slice).unwrap_or(&[]);
        for (k, m) in self.morphs.iter().enumerate() {
            let w = given.get(k).copied().unwrap_or(0.0);
            if w != 0.0 {
                for (v, d) in m.vertices.iter().zip(&m.deltas) {
                    for c in 0..3 {
                        at[*v as usize][c] += d[c] * w;
                    }
                }
            }
        }
        if self.skinned() {
            for (v, p) in at.iter_mut().enumerate() {
                let from = Vec3::from(*p);
                let (mut sum, mut total) = (Vec3::ZERO, 0.0);
                for (j, w) in self.influences(v) {
                    if let Some(m) = pose.skin.get(j) {
                        sum += m.transform_point3(from) * w;
                        total += w;
                    }
                }
                if total > 1e-6 {
                    *p = (sum / total).to_array();
                }
            }
        }
        at
    }
}

impl Figure {
    fn chain(&self, locals: &[Mat4]) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(locals.len());
        for (i, l) in locals.iter().enumerate() {
            out.push(self.joints[i].parent.filter(|p| *p < i).map_or(*l, |p| out[p] * *l));
        }
        out
    }

    pub fn rest_world(&self) -> Vec<Mat4> {
        let locals: Vec<Mat4> = self.joints.iter().map(|j| Mat4::from_scale_rotation_translation(Vec3::from(j.scale), Quat::from_array(j.rotation), Vec3::from(j.translation))).collect();
        self.chain(&locals)
    }

    pub fn inverse_bind(&self) -> Vec<Mat4> {
        self.rest_world().iter().map(|m| if m.determinant().abs() > 1e-20 { m.inverse() } else { Mat4::IDENTITY }).collect()
    }

    pub fn pose(&self, clip: Option<usize>, seconds: f32) -> Pose {
        let mut trs: Vec<(Vec3, Quat, Vec3)> = self.joints.iter().map(|j| (Vec3::from(j.translation), Quat::from_array(j.rotation), Vec3::from(j.scale))).collect();
        let mut morphs: Vec<Vec<f32>> = self.meshes.iter().map(|m| m.morph_rest.clone()).collect();
        if let Some(c) = clip.and_then(|c| self.clips.get(c)) {
            for t in &c.tracks {
                let v = t.at(seconds);
                if let Some(slot) = trs.get_mut(t.joint) {
                    match t.channel {
                        Channel::Move => slot.0 = Vec3::new(v[0], v[1], v[2]),
                        Channel::Turn => slot.1 = Quat::from_array(v),
                        Channel::Size => slot.2 = Vec3::new(v[0], v[1], v[2]),
                    }
                }
            }
            for t in &c.morphs {
                if t.times.is_empty() || t.targets == 0 {
                    continue;
                }
                let (a, b, s) = span(&t.times, seconds);
                let n = t.targets;
                let get = |i: usize| t.values.get(i).copied().unwrap_or(0.0);
                for k in 0..n {
                    let v = match t.ease {
                        Ease::Step => get(a * n + k),
                        Ease::Linear => get(a * n + k) + (get(b * n + k) - get(a * n + k)) * s,
                        Ease::Cubic => {
                            let h = hermite(s, t.times[b] - t.times[a]);
                            h[0] * get((a * 3 + 1) * n + k) + h[1] * get((a * 3 + 2) * n + k) + h[2] * get((b * 3 + 1) * n + k) + h[3] * get(b * 3 * n + k)
                        }
                    };
                    for m in &t.meshes {
                        if let Some(slot) = morphs.get_mut(*m).and_then(|m| m.get_mut(k)) {
                            *slot = v;
                        }
                    }
                }
            }
        }
        let locals: Vec<Mat4> = trs.iter().map(|(t, q, s)| Mat4::from_scale_rotation_translation(*s, *q, *t)).collect();
        let world = self.chain(&locals);
        let skin = world.iter().zip(self.inverse_bind()).map(|(w, b)| *w * b).collect();
        Pose { world, skin, morphs }
    }

    pub fn rest_pose(&self, joints: &JointMap) -> RestPose {
        let world = self.rest_world();
        let at = |n: &str| joints.get(n).and_then(|j| world.get(j)).map(|m| m.w_axis.truncate());
        let mut drop = Vec::new();
        for side in ["left", "right"] {
            if let (Some(a), Some(b)) = (at(&format!("{side}UpperArm")), at(&format!("{side}Hand"))) {
                let d = b - a;
                drop.push((-d.y).atan2(d.x.hypot(d.z)).to_degrees());
            }
        }
        if drop.is_empty() {
            return RestPose::Other;
        }
        let mean = drop.iter().sum::<f32>() / drop.len() as f32;
        match mean {
            m if (-15.0..15.0).contains(&m) => RestPose::T,
            m if (15.0..80.0).contains(&m) => RestPose::A,
            _ => RestPose::Other,
        }
    }

    pub fn turn_and_scale(&mut self, turn: [f32; 4], scale: f32) {
        let q = Quat::from_array(turn);
        let q = if q.length_squared() > 1e-12 && q.is_finite() { q.normalize() } else { Quat::IDENTITY };
        let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let plain = q.dot(Quat::IDENTITY).abs() > 1.0 - 1e-7;
        if plain && s == 1.0 {
            return;
        }
        let m = glam::Mat3::from_quat(q);
        let spin = |v: &mut [f32; 3], k: f32| *v = (m * Vec3::from(*v) * k).to_array();
        for mesh in &mut self.meshes {
            mesh.positions.iter_mut().for_each(|p| spin(p, s));
            mesh.normals.iter_mut().for_each(|p| spin(p, 1.0));
            for t in &mut mesh.tangents {
                let v = m * Vec3::new(t[0], t[1], t[2]);
                *t = [v.x, v.y, v.z, t[3]];
            }
            for morph in &mut mesh.morphs {
                morph.deltas.iter_mut().for_each(|p| spin(p, s));
                morph.normals.iter_mut().for_each(|p| spin(p, 1.0));
            }
        }
        for j in &mut self.joints {
            if j.parent.is_none() {
                spin(&mut j.translation, s);
                j.rotation = (q * Quat::from_array(j.rotation)).to_array();
            } else {
                j.translation = j.translation.map(|v| v * s);
            }
        }
        for t in self.clips.iter_mut().flat_map(|c| &mut c.tracks) {
            let root = self.joints.get(t.joint).is_some_and(|j| j.parent.is_none());
            for v in &mut t.values {
                match t.channel {
                    Channel::Move => {
                        let p = Vec3::new(v[0], v[1], v[2]) * s;
                        let p = if root { m * p } else { p };
                        *v = [p.x, p.y, p.z, 0.0];
                    }
                    Channel::Turn if root => *v = (q * Quat::from_array(*v)).to_array(),
                    _ => {}
                }
            }
        }
        for spring in &mut self.springs {
            for j in &mut spring.joints {
                spin(&mut j.gravity, 1.0);
                j.radius *= s;
            }
        }
        for c in &mut self.colliders {
            match &mut c.shape {
                SpringShape::Sphere { offset, radius, .. } => {
                    *offset = offset.map(|v| v * s);
                    *radius *= s;
                }
                SpringShape::Capsule { offset, tail, radius, .. } => {
                    *offset = offset.map(|v| v * s);
                    *tail = tail.map(|v| v * s);
                    *radius *= s;
                }
                SpringShape::Plane { offset, .. } => *offset = offset.map(|v| v * s),
            }
        }
        self.scale_to_m *= s;
    }

    pub fn set_height(&mut self, metres: f32) -> Result<(), String> {
        let now = self.height();
        if !(0.3..=4.0).contains(&metres) || now <= 1e-6 {
            return Err("Type a height between 0.3 and 4 metres.".into());
        }
        self.turn_and_scale([0.0, 0.0, 0.0, 1.0], metres / now);
        Ok(())
    }
}
