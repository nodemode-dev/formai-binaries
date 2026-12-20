use std::collections::BTreeMap;

use frg_core::{Document, Mesh};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const KEY: &str = "face";

pub const LANDMARKS: &[&str] = &[
    "head_top",
    "forehead",
    "brow_l_inner",
    "brow_l_mid",
    "brow_l_outer",
    "brow_r_inner",
    "brow_r_mid",
    "brow_r_outer",
    "eye_l_inner",
    "eye_l_outer",
    "eye_l_upper",
    "eye_l_lower",
    "eye_l_center",
    "eye_r_inner",
    "eye_r_outer",
    "eye_r_upper",
    "eye_r_lower",
    "eye_r_center",
    "nose_bridge",
    "nose_tip",
    "nose_base",
    "nostril_l",
    "nostril_r",
    "cheek_l",
    "cheek_r",
    "mouth_l",
    "mouth_r",
    "mouth_center",
    "lip_upper_mid",
    "lip_lower_mid",
    "lip_upper_l",
    "lip_upper_r",
    "lip_lower_l",
    "lip_lower_r",
    "chin",
    "jaw_l",
    "jaw_r",
    "jaw_pivot_l",
    "jaw_pivot_r",
    "ear_l",
    "ear_r",
];

pub const ROLES: &[&str] = &["skin", "eyeball_l", "eyeball_r", "teeth_upper", "teeth_lower", "tongue", "lashes", "brows", "hair", "other"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub mesh: usize,
    pub component: Option<usize>,
    pub role: String,
    #[serde(default)]
    pub auto: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Landmark {
    pub p: [f32; 3],
    pub confidence: f32,
    pub source: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LookAt {
    #[serde(default)]
    pub target: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FaceState {
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub landmarks: BTreeMap<String, Landmark>,
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub joints: Vec<String>,
    #[serde(default)]
    pub lookat: LookAt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouth: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HeadRegion {
    pub meshes: Vec<usize>,
    pub masks: Vec<Vec<bool>>,
    pub head_joint: Option<usize>,
    pub jaw_joint: Option<usize>,
}

pub fn state(doc: &Document) -> FaceState {
    doc.ext.get(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub fn store(doc: &mut Document, s: &FaceState) {
    if *s == FaceState::default() {
        doc.ext.remove(KEY);
    } else if let Ok(v) = serde_json::to_value(s) {
        doc.ext.insert(KEY.to_string(), v);
    }
}

pub fn set_landmarks(doc: &mut Document, pts: &[(String, [f32; 3], f32, &str)]) {
    let mut s = state(doc);
    for (name, p, confidence, source) in pts {
        if !LANDMARKS.contains(&name.as_str()) || !p.iter().all(|x| x.is_finite()) {
            continue;
        }
        if *source != "user" && s.landmarks.get(name).is_some_and(|l| l.source == "user") {
            continue;
        }
        s.landmarks.insert(name.clone(), Landmark { p: *p, confidence: confidence.clamp(0.0, 1.0), source: (*source).to_string() });
    }
    store(doc, &s);
}

pub fn components(mesh: &Mesh) -> Vec<u32> {
    let n = mesh.positions.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(parent: &mut [u32], mut x: u32) -> u32 {
        while parent[x as usize] != x {
            parent[x as usize] = parent[parent[x as usize] as usize];
            x = parent[x as usize];
        }
        x
    }
    for tri in mesh.indices.as_chunks::<3>().0 {
        let a = find(&mut parent, tri[0]);
        for &t in &tri[1..3] {
            let b = find(&mut parent, t);
            if a != b {
                let (lo, hi) = (a.min(b), a.max(b));
                parent[hi as usize] = lo;
            }
        }
    }
    let mut used = vec![false; n];
    for &i in &mesh.indices {
        used[i as usize] = true;
    }
    let mut ids = vec![u32::MAX; n];
    let mut next = 0u32;
    let mut out = vec![u32::MAX; n];
    for v in 0..n {
        if !used[v] {
            continue;
        }
        let r = find(&mut parent, v as u32) as usize;
        if ids[r] == u32::MAX {
            ids[r] = next;
            next += 1;
        }
        out[v] = ids[r];
    }
    out
}

fn tokens(name: &str) -> String {
    let base = name.rsplit(':').next().unwrap_or(name);
    base.to_lowercase().replace(['_', '.', '-', ' '], "")
}

pub fn find_joint(doc: &Document, want: &str) -> Option<usize> {
    let sk = doc.skeleton.as_ref()?;
    let hit = |name: &str| {
        let t = tokens(name);
        match want {
            "head" => t.ends_with("head") && !t.contains("end"),
            "jaw" => t.contains("jaw") && !t.contains("end") && !t.contains("pivot"),
            "neck" => t.ends_with("neck") || t.ends_with("neck1"),
            _ => t == want,
        }
    };
    let mut best: Option<(usize, usize)> = None;
    for (i, j) in sk.joints.iter().enumerate() {
        if hit(&j.name) {
            let mut depth = 0;
            let mut at = j.parent;
            while let Some(p) = at {
                depth += 1;
                at = sk.joints[p].parent;
            }
            if best.is_none_or(|(_, d)| depth < d) {
                best = Some((i, depth));
            }
        }
    }
    best.map(|(i, _)| i)
}

pub fn subtree(doc: &Document, root: usize) -> Vec<bool> {
    let Some(sk) = doc.skeleton.as_ref() else { return Vec::new() };
    let mut inside = vec![false; sk.joints.len()];
    for (i, flag) in inside.iter_mut().enumerate() {
        let mut at = Some(i);
        let mut guard = 0;
        while let Some(a) = at {
            if a == root {
                *flag = true;
                break;
            }
            at = sk.joints[a].parent;
            guard += 1;
            if guard > sk.joints.len() {
                break;
            }
        }
    }
    inside
}

pub fn head_region(doc: &Document) -> Option<HeadRegion> {
    let s = state(doc);
    let head_joint = find_joint(doc, "head");
    let jaw_joint = find_joint(doc, "jaw");
    let under = head_joint.map(|h| subtree(doc, h)).unwrap_or_default();
    let mut meshes = Vec::new();
    let mut masks: Vec<Vec<bool>> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for part in s.parts.iter().filter(|p| p.role == "skin") {
        let Some(mesh) = doc.meshes.get(part.mesh) else { continue };
        let n = mesh.positions.len();
        let comp = part.component.map(|_| components(mesh));
        let mut mask: Vec<bool> = match (&comp, part.component) {
            (Some(c), Some(k)) => c.iter().map(|x| *x as usize == k).collect(),
            _ => vec![true; n],
        };
        if mesh.skinned() && !under.is_empty() {
            let mut cut = vec![false; n];
            for (v, flag) in cut.iter_mut().enumerate() {
                let mut w = 0.0;
                for set in &mesh.skin {
                    for k in 0..4 {
                        let j = set.joints[v][k] as usize;
                        if set.weights[v][k] > 0.0 && under.get(j).copied().unwrap_or(false) {
                            w += set.weights[v][k];
                        }
                    }
                }
                *flag = w >= 0.5;
            }
            let both: Vec<bool> = mask.iter().zip(&cut).map(|(a, b)| *a && *b).collect();
            if both.iter().any(|x| *x) {
                mask = both;
            }
        }
        if !mask.iter().any(|x| *x) {
            continue;
        }
        if let Some(at) = seen.iter().position(|m| *m == part.mesh) {
            for (a, b) in masks[at].iter_mut().zip(&mask) {
                *a = *a || *b;
            }
        } else {
            seen.push(part.mesh);
            meshes.push(part.mesh);
            masks.push(mask);
        }
    }
    if meshes.is_empty() {
        return None;
    }
    Some(HeadRegion { meshes, masks, head_joint, jaw_joint })
}
