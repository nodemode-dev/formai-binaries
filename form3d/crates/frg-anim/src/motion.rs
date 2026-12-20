use glam::{Mat4, Quat, Vec3};

#[derive(Debug, Clone)]
pub struct SrcJoint {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_t: [f32; 3],
    pub rest_q: [f32; 4],
    pub rest_s: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Motion {
    pub name: String,
    pub source: String,
    pub fps: f32,
    pub joints: Vec<SrcJoint>,
    pub frames: usize,
    pub rotations: Vec<Vec<[f32; 4]>>,
    pub translations: Vec<Vec<[f32; 3]>>,
    pub scales: Vec<Vec<[f32; 3]>>,
}

pub struct World {
    pub rot: Vec<Quat>,
    pub mat: Vec<Mat4>,
}

impl Motion {
    pub fn new(name: &str, source: &str, fps: f32, joints: Vec<SrcJoint>, frames: usize) -> Motion {
        let n = joints.len();
        Motion { name: name.to_string(), source: source.to_string(), fps, joints, frames, rotations: vec![Vec::new(); n], translations: vec![Vec::new(); n], scales: vec![Vec::new(); n] }
    }

    pub fn world(&self, frame: Option<usize>) -> World {
        let n = self.joints.len();
        let mut rot = Vec::with_capacity(n);
        let mut mat: Vec<Mat4> = Vec::with_capacity(n);
        for (i, j) in self.joints.iter().enumerate() {
            let q = frame.and_then(|f| self.rotations[i].get(f)).copied().unwrap_or(j.rest_q);
            let t = frame.and_then(|f| self.translations[i].get(f)).copied().unwrap_or(j.rest_t);
            let q = Quat::from_array(q).normalize();
            let s = frame.and_then(|f| self.scales.get(i).and_then(|v| v.get(f))).copied().unwrap_or(j.rest_s);
            let local = Mat4::from_scale_rotation_translation(Vec3::from(s), q, Vec3::from(t));
            match j.parent.filter(|p| *p < i) {
                Some(p) => {
                    rot.push(rot[p] * q);
                    mat.push(mat[p] * local);
                }
                None => {
                    rot.push(q);
                    mat.push(local);
                }
            }
        }
        World { rot, mat }
    }
}
