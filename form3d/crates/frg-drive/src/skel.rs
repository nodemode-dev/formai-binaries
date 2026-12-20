use frg_core::Document;
use glam::{Mat3, Mat4, Quat, Vec3};

pub struct Skel {
    pub parent: Vec<Option<usize>>,
    pub names: Vec<String>,
    pub ibm: Vec<Mat4>,
    pub bind: Vec<Mat4>,
    pub rest: Vec<Mat4>,
    pub root: Vec<Mat4>,
    pub order: Vec<usize>,
    pub children: Vec<Vec<usize>>,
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

fn node_world(doc: &Document, node: usize) -> Mat4 {
    let mut chain = Vec::new();
    let mut at = doc.nodes.get(node).and_then(|n| n.parent);
    while let Some(i) = at {
        if chain.len() > doc.nodes.len() {
            break;
        }
        chain.push(i);
        at = doc.nodes[i].parent;
    }
    chain.iter().rev().fold(Mat4::IDENTITY, |acc, i| acc * doc.nodes[*i].local_matrix())
}

impl Skel {
    pub fn new(doc: &Document) -> Option<Skel> {
        let sk = doc.skeleton.as_ref().filter(|s| !s.joints.is_empty())?;
        let n = sk.joints.len();
        let parent: Vec<Option<usize>> = sk.joints.iter().map(|j| j.parent.filter(|p| *p < n)).collect();
        let ibm: Vec<Mat4> = sk.joints.iter().map(|j| Mat4::from_cols_array(&j.inverse_bind)).collect();
        let bind: Vec<Mat4> = ibm.iter().map(|m| m.inverse()).collect();
        let root: Vec<Mat4> = sk.joints.iter().map(|j| if j.parent.is_none() { node_world(doc, j.node) } else { Mat4::IDENTITY }).collect();
        let mut order = Vec::with_capacity(n);
        let mut seen = vec![false; n];
        while order.len() < n {
            let before = order.len();
            for j in 0..n {
                if !seen[j] && parent[j].is_none_or(|p| seen[p]) {
                    seen[j] = true;
                    order.push(j);
                }
            }
            if order.len() == before {
                return None;
            }
        }
        let rest: Vec<Mat4> = (0..n).map(|j| parent[j].map_or(root[j], |p| bind[p]).inverse() * bind[j]).collect();
        let mut children = vec![Vec::new(); n];
        for (j, p) in parent.iter().enumerate() {
            if let Some(p) = p {
                children[*p].push(j);
            }
        }
        Some(Skel { parent, names: sk.joints.iter().map(|j| j.name.clone()).collect(), ibm, bind, rest, root, order, children })
    }

    pub fn len(&self) -> usize {
        self.parent.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parent.is_empty()
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    pub fn frame(&self, j: usize) -> Quat {
        rot_of(&self.parent[j].map_or(self.root[j], |p| self.bind[p]))
    }

    pub fn world(&self, locals: &[Mat4]) -> Vec<Mat4> {
        let mut w = vec![Mat4::IDENTITY; self.len()];
        for &j in &self.order {
            let up = self.parent[j].map_or(self.root[j], |p| w[p]);
            w[j] = up * locals.get(j).copied().unwrap_or(self.rest[j]);
        }
        w
    }

    pub fn skin(&self, locals: &[Mat4]) -> Vec<Mat4> {
        let w = self.world(locals);
        (0..self.len()).map(|j| w[j] * self.ibm[j]).collect()
    }

    pub fn axis(&self, j: usize) -> Vec3 {
        let best = self.children[j].iter().copied().max_by(|a, b| self.rest[*a].w_axis.truncate().length().total_cmp(&self.rest[*b].w_axis.truncate().length()));
        let r0 = rot_of(&self.rest[j]);
        if let Some(c) = best {
            if let Some(d) = self.rest[c].w_axis.truncate().try_normalize() {
                return (r0 * d).normalize();
            }
        }
        self.rest[j].w_axis.truncate().try_normalize().unwrap_or(Vec3::Y)
    }

    pub fn delta(&self, locals: &[Mat4], j: usize) -> Quat {
        let q = rot_of(&locals[j]);
        (q * rot_of(&self.rest[j]).inverse()).normalize()
    }

    pub fn rotate(&self, locals: &mut [Mat4], j: usize, d: Quat) {
        let (s, r, t) = locals[j].to_scale_rotation_translation();
        locals[j] = Mat4::from_scale_rotation_translation(s, (d * r).normalize(), t);
    }
}

pub fn split(q: Quat, axis: Vec3) -> (Quat, Quat) {
    let q = if q.w < 0.0 { -q } else { q };
    let p = axis * Vec3::new(q.x, q.y, q.z).dot(axis);
    let twist = Quat::from_xyzw(p.x, p.y, p.z, q.w);
    let twist = if twist.length_squared() < 1e-12 { Quat::IDENTITY } else { twist.normalize() };
    ((q * twist.conjugate()).normalize(), twist)
}

pub fn signed_angle(q: Quat, axis: Vec3) -> f32 {
    let q = if q.w < 0.0 { -q } else { q };
    (2.0 * Vec3::new(q.x, q.y, q.z).dot(axis).atan2(q.w)).to_degrees()
}

pub fn magnitude(q: Quat) -> f32 {
    let q = if q.w < 0.0 { -q } else { q };
    (2.0 * q.w.clamp(-1.0, 1.0).acos()).to_degrees()
}

pub fn channel_value(delta: Quat, axis: Vec3, channel: &str) -> f32 {
    match channel {
        "twist" => signed_angle(split(delta, axis).1, axis),
        "swing" => magnitude(split(delta, axis).0),
        "x" | "y" | "z" => {
            let (x, y, z) = delta.to_euler(glam::EulerRot::XYZ);
            let v = match channel {
                "x" => x,
                "y" => y,
                _ => z,
            };
            v.to_degrees()
        }
        _ => magnitude(delta),
    }
}

pub fn channel_part(delta: Quat, axis: Vec3, channel: &str) -> Quat {
    match channel {
        "twist" => split(delta, axis).1,
        "swing" => split(delta, axis).0,
        "x" | "y" | "z" => {
            let (x, y, z) = delta.to_euler(glam::EulerRot::XYZ);
            match channel {
                "x" => Quat::from_rotation_x(x),
                "y" => Quat::from_rotation_y(y),
                _ => Quat::from_rotation_z(z),
            }
        }
        _ => delta,
    }
}
