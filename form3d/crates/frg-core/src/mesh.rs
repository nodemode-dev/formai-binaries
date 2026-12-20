use glam::Vec3;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkinSet {
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Morph {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material: Option<usize>,
    pub skin: Vec<SkinSet>,
    pub morphs: Vec<Morph>,
    pub morph_weights: Vec<f32>,
}

impl Mesh {
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn skinned(&self) -> bool {
        !self.skin.is_empty()
    }

    pub fn influences(&self) -> usize {
        let mut most = 0;
        for v in 0..self.positions.len() {
            let used = self.skin.iter().map(|s| s.weights.get(v).map_or(0, |w| w.iter().filter(|x| **x > 0.0).count())).sum();
            most = most.max(used);
        }
        most
    }

    pub fn compute_normals(&mut self) {
        let mut acc = vec![Vec3::ZERO; self.positions.len()];
        for tri in self.indices.as_chunks::<3>().0 {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a >= acc.len() || b >= acc.len() || c >= acc.len() {
                continue;
            }
            let (pa, pb, pc) = (Vec3::from(self.positions[a]), Vec3::from(self.positions[b]), Vec3::from(self.positions[c]));
            let n = (pb - pa).cross(pc - pa);
            acc[a] += n;
            acc[b] += n;
            acc[c] += n;
        }
        self.normals = acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array()).collect();
    }

    pub fn normalize_weights(&mut self) {
        let n = self.positions.len();
        for v in 0..n {
            let total: f32 = self.skin.iter().map(|s| s.weights.get(v).map_or(0.0, |w| w.iter().sum::<f32>())).sum();
            if total > 0.0 && (total - 1.0).abs() > 1e-6 {
                for set in self.skin.iter_mut() {
                    if let Some(w) = set.weights.get_mut(v) {
                        for x in w.iter_mut() {
                            *x /= total;
                        }
                    }
                }
            }
        }
    }

    pub fn valid(&self) -> Result<(), String> {
        let n = self.positions.len();
        if self.indices.iter().any(|i| *i as usize >= n) {
            return Err(format!("mesh {} has an index outside its vertices", self.name));
        }
        if !self.normals.is_empty() && self.normals.len() != n {
            return Err(format!("mesh {} has a wrong normal count", self.name));
        }
        if !self.uvs.is_empty() && self.uvs.len() != n {
            return Err(format!("mesh {} has a wrong uv count", self.name));
        }
        for s in &self.skin {
            if s.joints.len() != n || s.weights.len() != n {
                return Err(format!("mesh {} has a wrong skin count", self.name));
            }
        }
        for m in &self.morphs {
            if m.positions.len() != n || (!m.normals.is_empty() && m.normals.len() != n) {
                return Err(format!("mesh {} has a wrong morph target size", self.name));
            }
        }
        Ok(())
    }
}
