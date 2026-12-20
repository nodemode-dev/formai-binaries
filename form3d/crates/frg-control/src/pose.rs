use std::collections::HashMap;

use frg_core::{Clip, Document};
use glam::{Mat3, Mat4, Quat, Vec3};

#[derive(Clone)]
pub struct Pose {
    pub parent: Vec<Option<usize>>,
    pub order: Vec<usize>,
    pub t: Vec<Vec3>,
    pub q: Vec<Quat>,
    pub s: Vec<Vec3>,
    pub w: Vec<Mat4>,
    pub wq: Vec<Quat>,
}

pub fn rot_of(m: &Mat4) -> Quat {
    let x = m.x_axis.truncate().normalize_or_zero();
    let y = m.y_axis.truncate().normalize_or_zero();
    let z = m.z_axis.truncate().normalize_or_zero();
    if x == Vec3::ZERO || y == Vec3::ZERO || z == Vec3::ZERO {
        return Quat::IDENTITY;
    }
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

pub fn rigid(pos: Vec3, rot: Quat) -> Mat4 {
    Mat4::from_rotation_translation(rot, pos)
}

pub fn motion(space: Mat4, p: Vec3, t: Vec3, r: Quat) -> Mat4 {
    space * Mat4::from_translation(p + t) * Mat4::from_quat(r) * Mat4::from_translation(-p)
}

pub fn quat_of(a: [f32; 4]) -> Quat {
    let q = Quat::from_array(a);
    if q.length_squared() > 1e-12 {
        q.normalize()
    } else {
        Quat::IDENTITY
    }
}

impl Pose {
    pub fn new(doc: &Document) -> Pose {
        let n = doc.nodes.len();
        let parent: Vec<Option<usize>> = doc.nodes.iter().map(|x| x.parent.filter(|p| *p < n)).collect();
        let mut order = Vec::with_capacity(n);
        let mut seen = vec![false; n];
        let mut stack: Vec<usize> = (0..n).rev().filter(|i| parent[*i].is_none()).collect();
        while let Some(i) = stack.pop() {
            if seen[i] {
                continue;
            }
            seen[i] = true;
            order.push(i);
            stack.extend(doc.nodes[i].children.iter().rev().copied().filter(|c| *c < n));
        }
        let t = doc.nodes.iter().map(|x| Vec3::from(x.translation)).collect();
        let s = doc.nodes.iter().map(|x| Vec3::from(x.scale)).collect();
        let q = doc.nodes.iter().map(|x| quat_of(x.rotation)).collect();
        let mut p = Pose { parent, order, t, q, s, w: vec![Mat4::IDENTITY; n], wq: vec![Quat::IDENTITY; n] };
        p.fk();
        p
    }

    pub fn fk(&mut self) {
        for k in 0..self.order.len() {
            let i = self.order[k];
            let (pw, pq) = match self.parent[i] {
                Some(p) => (self.w[p], self.wq[p]),
                None => (Mat4::IDENTITY, Quat::IDENTITY),
            };
            self.w[i] = pw * Mat4::from_scale_rotation_translation(self.s[i], self.q[i], self.t[i]);
            self.wq[i] = pq * self.q[i];
        }
    }

    pub fn pos(&self, i: usize) -> Vec3 {
        self.w[i].w_axis.truncate()
    }

    pub fn local_matrix(&self, i: usize) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.s[i], self.q[i], self.t[i])
    }

    fn parent_frame(&self, i: usize) -> (Mat4, Quat) {
        match self.parent[i] {
            Some(p) => (self.w[p], self.wq[p]),
            None => (Mat4::IDENTITY, Quat::IDENTITY),
        }
    }

    pub fn set_world_rot(&mut self, i: usize, rot: Quat) {
        let (pw, pq) = self.parent_frame(i);
        self.q[i] = (pq.inverse() * rot).normalize();
        self.wq[i] = pq * self.q[i];
        self.w[i] = pw * self.local_matrix(i);
    }

    pub fn set_world(&mut self, i: usize, pos: Vec3, rot: Quat) {
        let (pw, pq) = self.parent_frame(i);
        self.q[i] = (pq.inverse() * rot).normalize();
        self.t[i] = pw.inverse().transform_point3(pos);
        self.wq[i] = pq * self.q[i];
        self.w[i] = pw * self.local_matrix(i);
    }

    pub fn apply_clip(&mut self, doc: &Document, clip: &Clip, time: f32) {
        let Some(sk) = doc.skeleton.as_ref() else { return };
        let mut by_name: HashMap<&str, usize> = HashMap::new();
        for j in &sk.joints {
            by_name.entry(j.name.as_str()).or_insert(j.node);
        }
        for track in &clip.tracks {
            let Some(&node) = by_name.get(track.joint.as_str()) else { continue };
            if let Some((q, t)) = frg_anim::sample(track, time) {
                self.q[node] = q;
                if let Some(t) = t {
                    self.t[node] = t;
                }
            }
        }
        for track in &clip.scales {
            let Some(&node) = by_name.get(track.joint.as_str()) else { continue };
            if let Some(s) = frg_anim::sample_scale(track, time) {
                self.s[node] = s;
            }
        }
    }
}
