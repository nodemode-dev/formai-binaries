use std::collections::BTreeMap;

use frg_body::{BodyModel, Shape};
use frg_facesolve::{controls, FaceInput, FaceRig};
use frg_pose::{Category, FacePose, SourceFace};
use glam::Vec3;
use serde_json::Value;

/// Pull toward no control at all (L1) and toward small values (L2), so a face uses few, moderate controls.
const SPARSE: f32 = 0.005;
const RIDGE: f32 = 0.012;
const DEPTH_WEIGHT: f32 = 0.35;
const JAW_WEIGHT: f32 = 1.5;
/// Gaze below this many degrees is the source's own rest slack.
const GAZE_REST: f32 = 1.0;
const SWEEPS: usize = 4000;

const EYES: [&str; 2] = ["brow", "lids"];
const MOUTH: [&str; 5] = ["cheek", "lips", "mouth", "chin", "jaw"];
const REVIEWED_MOUTH: [&str; 6] = ["cheek", "lips", "mouth", "chin", "jaw", "nose"];
/// The controls the landmarks can tell apart, by the start of their ids. Rolled or pressed lips, puffed cheeks and a
/// shifted jaw move the landmarks in ways other controls also do, and a fit that may use them trades them against
/// each other. With each, the most it is used: a cartoon face moves further than these bodies' skin does without
/// folding, so a move past the value stays in the residual.
const FITTED: [(&str, f32); 16] = [
    ("brow_", 1.0),
    ("lid_close", 1.0),
    ("lid_widen", 1.0),
    ("lid_tense", 0.9),
    ("cheek_lift", 0.6),
    ("nose_scrunch", 0.6),
    ("nostril_flare", 0.6),
    ("upper_lip_up", 0.6),
    ("lower_lip_down", 0.7),
    ("mouth_corner_", 0.7),
    ("mouth_stretch", 0.6),
    ("mouth_shift", 0.35),
    ("dimple", 0.3),
    ("lip_pucker", 0.8),
    ("lip_funnel", 0.7),
    ("jaw_open", 0.65),
];
/// A lid within this much of shut is shut: the source's lashes close the last of the gap.
const LID_SHUT: f32 = 0.8;
/// Pairs the face rig nets against each other: only the stronger of the two is kept.
const OPPOSED: [(&str, &str); 5] = [("mouth_shift_left", "mouth_shift_right"), ("mouth_corner_up_l", "mouth_corner_down_l"), ("mouth_corner_up_r", "mouth_corner_down_r"), ("lid_close_l", "lid_widen_l"), ("lid_close_r", "lid_widen_r")];

struct Mark {
    name: String,
    vertex: usize,
    scale: f32,
    weight: f32,
}

/// The nearest combination of our face controls for a source face: a non-negative least squares over the landmark
/// moves, each a fraction of its own region on both faces.
pub struct Fit {
    marks: Vec<Mark>,
    ids: Vec<&'static str>,
    groups: Vec<&'static str>,
    /// Per control, its effect on every mark (three axes each) and the jaw's opening.
    columns: Vec<Vec<f32>>,
    most: Vec<f32>,
    weights: Vec<f32>,
    jaw_open_deg: f32,
}

pub fn scopes() -> BTreeMap<String, Vec<&'static str>> {
    let of = |groups: &[&str]| controls().iter().filter(|c| groups.contains(&c.group.as_str())).map(|c| c.id.as_str()).collect::<Vec<_>>();
    BTreeMap::from([("eyes".to_string(), of(&EYES)), ("mouth".to_string(), of(&MOUTH))])
}

impl Fit {
    pub fn new(model: &BodyModel) -> Result<Fit, String> {
        let rig = FaceRig::new(model)?;
        let shape = Shape::default();
        let rest = model.rest(&shape).positions;
        let delta = |id: &str| -> Result<Vec<Vec3>, String> {
            let input = FaceInput { expression: BTreeMap::from([(id.to_string(), 1.0)]), ..Default::default() };
            Ok(rig.offsets(model, &shape, &input, None)?.1)
        };
        let landmark = |n: &str| rig.landmarks.iter().find(|l| l.name == n).map(|l| l.vertex as usize).ok_or_else(|| format!("the head has no landmark {n}"));
        let skin = landmark("nose_tip")?;
        let near = |p: Vec3| -> usize {
            (0..rest.len())
                .filter(|v| rig.head.mask[*v] > 0.5 && (rest[*v].z - p.z).abs() < rig.head.height * 0.08)
                .min_by(|a, b| (rest[*a] - p).truncate().length().total_cmp(&(rest[*b] - p).truncate().length()))
                .unwrap_or(skin)
        };
        let peak = |d: &[Vec3], score: &dyn Fn(usize, Vec3) -> f32| (0..d.len()).max_by(|a, b| score(*a, d[*a]).total_cmp(&score(*b, d[*b]))).unwrap_or(skin);
        let mut marks: Vec<Mark> = Vec::new();
        let (left, right) = (landmark("mouth_l")?, landmark("mouth_r")?);
        let half = (rest[left].x - rest[right].x) * 0.5;
        let mut lids = Vec::new();
        for s in ["l", "r"] {
            let inner = peak(&delta(&format!("brow_inner_up_{s}"))?, &|_, d| d.y);
            let outer = peak(&delta(&format!("brow_outer_up_{s}"))?, &|_, d| d.y);
            let mid = near((rest[inner] + rest[outer]) * 0.5);
            let close = delta(&format!("lid_close_{s}"))?;
            let upper = peak(&close, &|_, d| -d.y);
            let opening = -close[upper].y;
            let level = rest[upper].y - opening * 0.5;
            let lower = peak(&delta(&format!("lid_tense_{s}"))?, &|v, d| if rest[v].y < level { d.y } else { -1.0 });
            let gap = rest[mid].y - rest[upper].y;
            println!("mhr {s}: brow gap {gap:.2} cm, lid opening {opening:.2} cm, half mouth {half:.2} cm; brow inner {:?} mid {:?} outer {:?} lids {:?} {:?}", rest[inner], rest[mid], rest[outer], rest[upper], rest[lower]);
            for (n, v) in [("brow_inner", inner), ("brow_mid", mid), ("brow_outer", outer)] {
                marks.push(Mark { name: format!("{n}_{s}"), vertex: v, scale: gap, weight: 1.0 });
            }
            for (n, v) in [("lid_upper", upper), ("lid_lower", lower)] {
                marks.push(Mark { name: format!("{n}_{s}"), vertex: v, scale: opening, weight: 1.2 });
            }
            lids.push(opening);
            let corner = landmark(&format!("mouth_{s}"))?;
            marks.push(Mark { name: format!("mouth_corner_{s}"), vertex: corner, scale: half, weight: 1.4 });
            for (n, lip) in [("lip_upper_side", "lip_upper"), ("lip_lower_side", "lip_lower")] {
                let v = near(rest[landmark(lip)?].lerp(rest[corner], 0.5));
                marks.push(Mark { name: format!("{n}_{s}"), vertex: v, scale: half, weight: 0.8 });
            }
            marks.push(Mark { name: format!("cheek_{s}"), vertex: landmark(&format!("cheek_{s}"))?, scale: half, weight: 0.5 });
            marks.push(Mark { name: format!("nostril_{s}"), vertex: landmark(&format!("nostril_{s}"))?, scale: half, weight: 0.4 });
        }
        for (n, l, w) in [("lip_upper", "lip_upper", 1.0), ("lip_lower", "lip_lower", 1.0), ("chin", "chin", 0.5)] {
            marks.push(Mark { name: n.into(), vertex: landmark(l)?, scale: half, weight: w });
        }
        let open = FaceInput { expression: BTreeMap::from([("jaw_open".to_string(), 1.0)]), ..Default::default() };
        let motion = rig.jaw_motion(model, &shape, &open, None)?;
        let jaw_open_deg = motion.motion.to_scale_rotation_translation().1.to_scaled_axis().length().to_degrees();
        println!("mhr jaw_open 1.0 turns the jaw {jaw_open_deg:.1} degrees");
        let mut weights = Vec::new();
        for m in &marks {
            let side = m.name.starts_with("lid");
            weights.extend([if side { 0.0 } else { m.weight }, m.weight, if side { 0.0 } else { m.weight * DEPTH_WEIGHT }]);
        }
        weights.push(JAW_WEIGHT);
        let (mut ids, mut groups, mut columns, mut most) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for c in rig.controls() {
            let Some((_, top)) = FITTED.iter().find(|f| c.id.starts_with(f.0)) else { continue };
            most.push(*top);
            let d = delta(&c.id)?;
            let mut col: Vec<f32> = marks.iter().flat_map(|m| (d[m.vertex] / m.scale).to_array()).collect();
            col.push(if c.id == "jaw_open" { 1.0 } else { 0.0 });
            ids.push(c.id.as_str());
            groups.push(c.group.as_str());
            columns.push(col);
        }
        Ok(Fit { marks, ids, groups, columns, most, weights, jaw_open_deg })
    }

    /// The controls for a source face and the share of its movement they leave. `reviewed` replaces a region's fitted
    /// values with those set by eye (library.json's `reviewed`; an id without a side means both sides).
    pub fn solve(&self, category: Category, face: &SourceFace, reviewed: Option<&Value>) -> (FacePose, f32) {
        let mut want: Vec<f32> = self.marks.iter().flat_map(|m| face.moves.get(&m.name).copied().unwrap_or_default()).collect();
        want.push((face.jaw[0] / self.jaw_open_deg).clamp(0.0, 1.0));
        let mut own: Vec<bool> = self
            .groups
            .iter()
            .map(|g| match category {
                Category::Eyes => EYES.contains(g),
                Category::Mouth => MOUTH.contains(g),
                _ => true,
            })
            .collect();
        let w: Vec<f32> = want
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let eye = self.marks.get(i / 3).is_some_and(|m| m.name.starts_with("brow") || m.name.starts_with("lid"));
                match category {
                    Category::Eyes if !eye => 0.0,
                    Category::Mouth if eye => 0.0,
                    _ => self.weights[i],
                }
            })
            .collect();
        let (first, _) = self.fit(&want, &w, &own);
        let at = |id: &str| self.ids.iter().position(|i| *i == id);
        for (a, b) in OPPOSED {
            if let (Some(a), Some(b)) = (at(a), at(b)) {
                own[if first[a] < first[b] { a } else { b }] = false;
            }
        }
        let (mut x, _) = self.fit(&want, &w, &own);
        for (k, id) in self.ids.iter().enumerate() {
            if id.starts_with("lid_close") && x[k] >= LID_SHUT {
                x[k] = 1.0;
            }
            for (region, groups) in [("eyes", &EYES[..]), ("mouth", &REVIEWED_MOUTH[..])] {
                let Some(Value::Object(set)) = reviewed.map(|r| &r[region]) else { continue };
                if groups.contains(&self.groups[k]) {
                    let both = id.trim_end_matches("_l").trim_end_matches("_r");
                    x[k] = set.get(*id).or_else(|| set.get(both)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                }
            }
        }
        let left: Vec<f32> = want.iter().enumerate().map(|(i, v)| v - self.columns.iter().zip(&x).map(|(col, x)| col[i] * x).sum::<f32>()).collect();
        let size = |v: &[f32]| v.iter().zip(&w).map(|(a, k)| (a * k).powi(2)).sum::<f32>().sqrt();
        let residual = if size(&want) > 1e-3 { size(&left) / size(&want) } else { 0.0 };
        let controls = x.iter().enumerate().filter(|(_, v)| **v >= 0.05).map(|(c, v)| (self.ids[c].to_string(), *v)).collect();
        let both = [(face.gaze[0][0] + face.gaze[1][0]) * 0.5, (face.gaze[0][1] + face.gaze[1][1]) * 0.5];
        let gaze = (category == Category::Full).then(|| if both[0].hypot(both[1]) < GAZE_REST { [[0.0; 2]; 2] } else { [both; 2] });
        (FacePose { controls, gaze }, residual)
    }

    fn fit(&self, want: &[f32], w: &[f32], own: &[bool]) -> (Vec<f32>, Vec<f32>) {
        let n = self.columns.len();
        let mut x = vec![0.0f32; n];
        let mut left = want.to_vec();
        for _ in 0..SWEEPS {
            let mut moved = 0.0f32;
            for c in (0..n).filter(|c| own[*c]) {
                let col = &self.columns[c];
                let (mut g, mut h) = (-SPARSE - RIDGE * x[c], RIDGE);
                for i in 0..col.len() {
                    let k = w[i] * w[i];
                    g += k * col[i] * left[i];
                    h += k * col[i] * col[i];
                }
                let next = (x[c] + g / h).clamp(0.0, self.most[c]);
                let step = next - x[c];
                if step != 0.0 {
                    for (l, a) in left.iter_mut().zip(col) {
                        *l -= a * step;
                    }
                    x[c] = next;
                    moved = moved.max(step.abs());
                }
            }
            if moved < 1e-5 {
                break;
            }
        }
        (x, left)
    }
}
