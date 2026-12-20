use frg_core::Document;
use glam::{Mat4, Quat, Vec3};

pub struct Target {
    pub names: Vec<String>,
    pub node_of: Vec<usize>,
    pub joint_of: Vec<Option<usize>>,
    pub parent: Vec<Option<usize>>,
    pub children: Vec<Vec<usize>>,
    pub order: Vec<usize>,
    pub rest_t: Vec<Vec3>,
    pub rest_q: Vec<Quat>,
    pub rest_s: Vec<Vec3>,
    pub rest_wq: Vec<Quat>,
    pub rest_wm: Vec<Mat4>,
}

pub struct Solved {
    pub rot: Vec<Quat>,
    pub hips: Option<Vec3>,
}

impl Target {
    pub fn new(doc: &Document) -> Result<Target, String> {
        let skeleton = doc.skeleton.as_ref().filter(|s| !s.joints.is_empty()).ok_or("the document has no skeleton to animate")?;
        let n = doc.nodes.len();
        let mut joint_of = vec![None; n];
        for (j, joint) in skeleton.joints.iter().enumerate() {
            if joint.node < n && joint_of[joint.node].is_none() {
                joint_of[joint.node] = Some(j);
            }
        }
        let parent: Vec<Option<usize>> = doc.nodes.iter().map(|x| x.parent).collect();
        let children: Vec<Vec<usize>> = doc.nodes.iter().map(|x| x.children.clone()).collect();
        let mut order = Vec::with_capacity(n);
        let mut stack: Vec<usize> = (0..n).rev().filter(|i| parent[*i].is_none()).collect();
        let mut seen = vec![false; n];
        while let Some(i) = stack.pop() {
            if seen[i] {
                continue;
            }
            seen[i] = true;
            order.push(i);
            stack.extend(children[i].iter().rev().copied());
        }
        let rest_t: Vec<Vec3> = doc.nodes.iter().map(|x| Vec3::from(x.translation)).collect();
        let rest_s: Vec<Vec3> = doc.nodes.iter().map(|x| Vec3::from(x.scale)).collect();
        let rest_q: Vec<Quat> = doc
            .nodes
            .iter()
            .map(|x| {
                let q = Quat::from_array(x.rotation);
                if q.length_squared() > 0.0 {
                    q.normalize()
                } else {
                    Quat::IDENTITY
                }
            })
            .collect();
        let mut rest_wq = vec![Quat::IDENTITY; n];
        let mut rest_wm = vec![Mat4::IDENTITY; n];
        for &i in &order {
            let (pq, pm) = parent[i].map(|p| (rest_wq[p], rest_wm[p])).unwrap_or((Quat::IDENTITY, Mat4::IDENTITY));
            rest_wq[i] = pq * rest_q[i];
            rest_wm[i] = pm * Mat4::from_scale_rotation_translation(rest_s[i], rest_q[i], rest_t[i]);
        }
        Ok(Target {
            names: skeleton.joints.iter().map(|j| j.name.clone()).collect(),
            node_of: skeleton.joints.iter().map(|j| j.node).collect(),
            joint_of,
            parent,
            children,
            order,
            rest_t,
            rest_q,
            rest_s,
            rest_wq,
            rest_wm,
        })
    }

    pub fn joint_world_q(&self, joint: usize) -> Quat {
        self.rest_wq[self.node_of[joint]]
    }

    pub fn joint_pos(&self, joint: usize) -> Vec3 {
        self.rest_wm[self.node_of[joint]].w_axis.truncate()
    }

    pub fn solve(&self, desired: &[Option<Quat>], hips: Option<(usize, Vec3)>) -> Solved {
        let n = self.rest_q.len();
        let mut wq = vec![Quat::IDENTITY; n];
        let mut wm = vec![Mat4::IDENTITY; n];
        let mut rot: Vec<Quat> = self.node_of.iter().map(|node| self.rest_q[*node]).collect();
        let mut out_hips = None;
        for &i in &self.order {
            let (pq, pm) = self.parent[i].map(|p| (wq[p], wm[p])).unwrap_or((Quat::IDENTITY, Mat4::IDENTITY));
            let mut q = self.rest_q[i];
            let mut t = self.rest_t[i];
            if let Some(j) = self.joint_of[i] {
                if let Some(d) = desired.get(j).copied().flatten() {
                    q = (pq.inverse() * d).normalize();
                }
                if let Some((_, pos)) = hips.filter(|h| h.0 == j) {
                    t =pm.inverse().transform_point3(pos);
                    out_hips = Some(t);
                }
                rot[j] = q;
            }
            wq[i] = pq * q;
            wm[i] = pm * Mat4::from_scale_rotation_translation(self.rest_s[i], q, t);
        }
        Solved { rot, hips: out_hips }
    }
}
