use frg_core::Document;
use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct Seg {
    pub a: Vec3,
    pub b: Vec3,
    pub joint: u16,
}

pub struct Skel {
    pub names: Vec<String>,
    pub lower: Vec<String>,
    pub parent: Vec<Option<usize>>,
    pub pos: Vec<Vec3>,
    pub depth: Vec<u32>,
    pub segs: Vec<Seg>,
}

pub fn seg_point(a: Vec3, b: Vec3, p: Vec3) -> (f32, f32) {
    let ab = b - a;
    let l2 = ab.length_squared();
    let t = if l2 > 1e-14 { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((p - (a + ab * t)).length(), t)
}

fn face_joint(lower: &str) -> bool {
    (lower.contains("eye") && !lower.contains("lid")) || ["tongue", "teeth"].iter().any(|w| lower.contains(w))
}

impl Skel {
    pub fn from_document(doc: &Document) -> Option<Skel> {
        let sk = doc.skeleton.as_ref()?;
        if sk.joints.is_empty() {
            return None;
        }
        let world = doc.world_matrices();
        let n = sk.joints.len();
        let names: Vec<String> = sk.joints.iter().map(|j| j.name.clone()).collect();
        let lower: Vec<String> = names.iter().map(|s| s.rsplit([':', '|']).next().unwrap_or(s).to_lowercase()).collect();
        let parent: Vec<Option<usize>> = sk.joints.iter().map(|j| j.parent).collect();
        let pos: Vec<Vec3> = sk.joints.iter().map(|j| world.get(j.node).map_or(Vec3::ZERO, |m| m.w_axis.truncate())).collect();
        let mut depth = vec![0u32; n];
        for i in 0..n {
            let mut d = 0;
            let mut at = parent[i];
            while let Some(p) = at {
                d += 1;
                if d > n as u32 {
                    break;
                }
                at = parent[p];
            }
            depth[i] = d;
        }
        let only_root = n == 1;
        let body_joint: Vec<bool> = (0..n).map(|i| (lower[i] != "root" || only_root) && !face_joint(&lower[i])).collect();
        let head_top = doc.rig.position("head_top").map(Vec3::from);
        let mut segs = Vec::new();
        for i in 0..n {
            if !body_joint[i] {
                continue;
            }
            let kids: Vec<usize> = (0..n).filter(|k| parent[*k] == Some(i) && body_joint[*k]).collect();
            for k in &kids {
                segs.push(Seg { a: pos[i], b: pos[*k], joint: i as u16 });
            }
            if kids.is_empty() {
                let tail = match parent[i] {
                    Some(p) => {
                        let factor = if lower[i] == "head" { 2.0 } else { 0.5 };
                        pos[i] + (pos[i] - pos[p]) * factor
                    }
                    None => pos[i] + Vec3::Y * 0.05,
                };
                let tail = if lower[i] == "head" { head_top.unwrap_or(tail) } else { tail };
                segs.push(Seg { a: pos[i], b: tail, joint: i as u16 });
            }
        }
        Some(Skel { names, lower, parent, pos, depth, segs })
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        let want = name.to_lowercase();
        self.lower.iter().position(|n| *n == want)
    }

    pub fn nearest_joint(&self, p: Vec3) -> usize {
        let ds: Vec<(f32, usize)> = self.segs.iter().map(|s| (seg_point(s.a, s.b, p).0, s.joint as usize)).collect();
        let dmin = ds.iter().map(|d| d.0).fold(f32::INFINITY, f32::min);
        if !dmin.is_finite() {
            return 0;
        }
        let mut best = (f32::INFINITY, 0usize);
        for (d, j) in ds {
            if d <= dmin * 1.03 + 1e-3 {
                let own = (self.pos[j] - p).length();
                if own < best.0 {
                    best = (own, j);
                }
            }
        }
        best.1
    }
}
