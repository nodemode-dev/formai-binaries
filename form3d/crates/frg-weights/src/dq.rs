use frg_core::Document;

use crate::layers::{commit, compose_blend, stacked};
use crate::ops::{bad, Fail};
use crate::topo::Topo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dab {
    Replace,
    Add,
    Subtract,
    Scale,
}

impl Dab {
    pub fn parse(text: &str) -> Option<Dab> {
        match text {
            "replace" => Some(Dab::Replace),
            "add" => Some(Dab::Add),
            "subtract" => Some(Dab::Subtract),
            "scale" => Some(Dab::Scale),
            _ => None,
        }
    }

    fn apply(self, w: f32, value: f32, f: f32) -> f32 {
        let out = match self {
            Dab::Replace => w + (value - w) * f,
            Dab::Add => w + value * f,
            Dab::Subtract => w - value * f,
            Dab::Scale => w * (1.0 + (value - 1.0) * f),
        };
        out.clamp(0.0, 1.0)
    }
}

pub enum Op {
    Paint { indices: Vec<u32>, falloff: Vec<f32>, value: f32, dab: Dab },
    Flood { value: f32, dab: Dab },
    Smooth { iterations: usize, strength: f32 },
    Gradient { from: [f32; 3], to: [f32; 3], value_from: f32, value_to: f32 },
    Clear,
}

pub fn edit(doc: &mut Document, mi: usize, op: Op) -> Result<(usize, Vec<String>), Fail> {
    let mut warnings = Vec::new();
    let mut st = stacked(doc, mi, &mut warnings)?;
    let n = st.vertices;
    let active = if st.layers.is_empty() { None } else { usize::try_from(st.active).ok() };
    if matches!(op, Op::Clear) {
        let had = match active {
            Some(k) => st.layers[k].blend.take().is_some(),
            None => st.blend_base.take().is_some(),
        };
        commit(doc, mi, st);
        return Ok((usize::from(had), warnings));
    }
    let below = match active {
        Some(k) => compose_blend(&st.blend_base, &st.layers[..k], n),
        None => None,
    };
    let zeros = vec![0.0f32; n];
    let floor: &[f32] = match active {
        Some(_) => below.as_deref().unwrap_or(&zeros),
        None => &zeros,
    };
    let (mut cur, painted): (Vec<f32>, Vec<bool>) = match active {
        Some(k) => match &st.layers[k].blend {
            Some(b) => (b.iter().enumerate().map(|(v, d)| if d.is_finite() { *d } else { floor[v] }).collect(), b.iter().map(|d| d.is_finite()).collect()),
            None => (floor.to_vec(), vec![false; n]),
        },
        None => (st.blend_base.clone().unwrap_or_else(|| zeros.clone()), vec![true; n]),
    };
    let mut touch = vec![false; n];
    let mesh = &doc.meshes[mi];
    match op {
        Op::Paint { indices, falloff, value, dab } => {
            if let Some(i) = indices.iter().find(|i| **i as usize >= n) {
                return Err(bad(format!("vertex {i} is outside mesh {mi}")));
            }
            let topo = Topo::build(mesh);
            for (a, i) in indices.iter().enumerate() {
                let f = falloff.get(a).copied().unwrap_or(1.0).clamp(0.0, 1.0);
                if f <= 0.0 {
                    continue;
                }
                for v in topo.members(*i) {
                    cur[v as usize] = dab.apply(cur[v as usize], value, f);
                    touch[v as usize] = true;
                }
            }
        }
        Op::Flood { value, dab } => {
            for v in 0..n {
                cur[v] = dab.apply(cur[v], value, 1.0);
                touch[v] = true;
            }
        }
        Op::Smooth { iterations, strength } => {
            let topo = Topo::build(mesh);
            for _ in 0..iterations {
                let mut next = cur.clone();
                for (v, slot) in next.iter_mut().enumerate() {
                    let r = topo.rep[v] as usize;
                    let nb = &topo.nbr[r];
                    if nb.is_empty() {
                        continue;
                    }
                    let avg = nb.iter().map(|u| cur[*u as usize]).sum::<f32>() / nb.len() as f32;
                    *slot = (cur[r] + (avg - cur[r]) * strength).clamp(0.0, 1.0);
                }
                cur = next;
            }
            touch.copy_from_slice(&painted);
        }
        Op::Gradient { from, to, value_from, value_to } => {
            let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
            let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
            if len2 <= 1e-18 {
                return Err(bad("the gradient needs two different points"));
            }
            for (v, p) in mesh.positions.iter().enumerate() {
                let t = (((p[0] - from[0]) * d[0] + (p[1] - from[1]) * d[1] + (p[2] - from[2]) * d[2]) / len2).clamp(0.0, 1.0);
                cur[v] = (value_from + (value_to - value_from) * t).clamp(0.0, 1.0);
                touch[v] = true;
            }
        }
        Op::Clear => {}
    }
    let mut changed = 0usize;
    match active {
        Some(k) => {
            let target = st.layers[k].blend.get_or_insert_with(|| vec![f32::NAN; n]);
            for v in 0..n {
                if touch[v] && (target[v].is_nan() || target[v] != cur[v]) {
                    target[v] = cur[v];
                    changed += 1;
                }
            }
        }
        None => {
            let target = st.blend_base.get_or_insert_with(|| vec![0.0; n]);
            for v in 0..n {
                if touch[v] && target[v] != cur[v] {
                    target[v] = cur[v];
                    changed += 1;
                }
            }
        }
    }
    commit(doc, mi, st);
    Ok((changed, warnings))
}
