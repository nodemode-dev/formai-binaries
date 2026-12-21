use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::image::Image;
use crate::noise::{fbm2, smoothstep};

/// The chart window the masks cover, in chart units: x from -1.2 to 1.2, y from -1.75 to 0.65.
pub const CHART_X: (f32, f32) = (-1.2, 1.2);
pub const CHART_Y: (f32, f32) = (-1.75, 0.65);

/// A face's frame for makeup: the point between the eyes, the subject's left (+x) and up, and the chart unit in metres
/// (the eye spacing is 0.9 units).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FaceFrame {
    pub origin: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub unit_m: f32,
}

impl FaceFrame {
    /// The frame from the two eye centres (left is the subject's left, +x) and the body's up.
    pub fn from_eyes(eye_left: Vec3, eye_right: Vec3, up: Vec3) -> FaceFrame {
        let origin = (eye_left + eye_right) * 0.5;
        let right = (eye_left - eye_right).normalize_or_zero();
        let up = (up - right * up.dot(right)).normalize_or_zero();
        FaceFrame { origin: origin.to_array(), right: right.to_array(), up: up.to_array(), unit_m: (eye_left - eye_right).length() / 0.9 }
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::from(self.right).cross(Vec3::from(self.up))
    }

    /// A point's chart coordinates by frontal projection.
    pub fn chart(&self, p: Vec3) -> Vec2 {
        let d = p - Vec3::from(self.origin);
        Vec2::new(d.dot(Vec3::from(self.right)), d.dot(Vec3::from(self.up))) / self.unit_m.max(1e-6)
    }
}

/// Where the features sit on the chart (the subject's left side for paired features; the right mirrors it).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceChart {
    pub eye: [f32; 2],
    pub eye_half: [f32; 2],
    pub brow_inner: [f32; 2],
    pub brow_outer: [f32; 2],
    pub nose_tip: [f32; 2],
    pub nose_half_width: f32,
    pub mouth: [f32; 2],
    pub mouth_half_width: f32,
    pub upper_lip: f32,
    pub lower_lip: f32,
    pub chin: [f32; 2],
    pub cheek: [f32; 2],
    pub cheekbone: [f32; 2],
    pub jaw: [f32; 2],
    pub temple: [f32; 2],
}

impl Default for FaceChart {
    fn default() -> Self {
        FaceChart {
            eye: [0.45, 0.0],
            eye_half: [0.2, 0.075],
            brow_inner: [0.17, 0.24],
            brow_outer: [0.7, 0.22],
            nose_tip: [0.0, -0.62],
            nose_half_width: 0.17,
            mouth: [0.0, -1.0],
            mouth_half_width: 0.31,
            upper_lip: 0.075,
            lower_lip: 0.095,
            chin: [0.0, -1.5],
            cheek: [0.55, -0.44],
            cheekbone: [0.74, -0.2],
            jaw: [0.78, -1.12],
            temple: [0.88, 0.28],
        }
    }
}

impl FaceChart {
    /// The default layout moved to a face's measured points (each optional, in chart coordinates of the subject's
    /// left side or the midline): the eye, the nose tip, the mouth centre, a mouth corner and the chin. Features not
    /// measured follow the nearest measured ones.
    pub fn fitted(eye: Option<Vec2>, nose_tip: Option<Vec2>, mouth: Option<Vec2>, mouth_corner: Option<Vec2>, chin: Option<Vec2>) -> FaceChart {
        let mut c = FaceChart::default();
        if let Some(e) = eye {
            let s = e.x.abs() / c.eye[0];
            c.eye = [e.x.abs(), e.y];
            c.eye_half = [c.eye_half[0] * s, c.eye_half[1] * s];
            for p in [&mut c.brow_inner, &mut c.brow_outer, &mut c.cheekbone, &mut c.temple] {
                p[0] *= s;
                p[1] += e.y;
            }
        }
        if let Some(n) = nose_tip {
            let dy = n.y - c.nose_tip[1];
            c.nose_tip = [0.0, n.y];
            c.cheek[1] += 0.6 * dy;
        }
        if let Some(m) = mouth {
            let dy = m.y - c.mouth[1];
            c.mouth = [0.0, m.y];
            c.jaw[1] += 0.5 * dy;
        }
        if let Some(k) = mouth_corner {
            c.mouth_half_width = k.x.abs().max(0.1);
        }
        if let Some(ch) = chin {
            c.chin = [0.0, ch.y];
        }
        c
    }
}

/// One soft shape on the chart; lengths in chart units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Shape {
    Ellipse { center: [f32; 2], radii: [f32; 2], angle_deg: f32, feather: f32 },
    Stroke { points: Vec<[f32; 2]>, width: [f32; 2], feather: f32 },
    Lips { center: [f32; 2], half_width: f32, upper: f32, lower: f32, bow: f32, feather: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Add,
    Subtract,
    Multiply,
}

/// A mask as shapes combined in order, optionally mirrored to the other side, with a breakup noise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaskRecipe {
    pub shapes: Vec<(Op, Shape)>,
    pub mirror: bool,
    pub breakup: f32,
    pub breakup_scale: f32,
    pub seed: u32,
}

impl Default for MaskRecipe {
    fn default() -> Self {
        MaskRecipe { shapes: Vec::new(), mirror: true, breakup: 0.0, breakup_scale: 0.08, seed: 3 }
    }
}

fn soft(edge: f32, d: f32, feather: f32) -> f32 {
    let f = feather.max(1e-4);
    1.0 - smoothstep(edge - f, edge + f, d)
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    ((p - (a + ab * t)).length(), t)
}

impl Shape {
    pub fn value(&self, p: Vec2) -> f32 {
        match self {
            Shape::Ellipse { center, radii, angle_deg, feather } => {
                let a = angle_deg.to_radians();
                let d = p - Vec2::from(*center);
                let (u, v) = (d.x * a.cos() + d.y * a.sin(), -d.x * a.sin() + d.y * a.cos());
                let rx = radii[0].max(1e-4);
                let ry = radii[1].max(1e-4);
                let k = ((u / rx).powi(2) + (v / ry).powi(2)).sqrt();
                let scale = 0.5 * (rx + ry);
                soft(1.0, k, feather / scale)
            }
            Shape::Stroke { points, width, feather } => {
                if points.len() < 2 {
                    return 0.0;
                }
                let lengths: Vec<f32> = points.windows(2).map(|w| Vec2::from(w[0]).distance(Vec2::from(w[1]))).collect();
                let total: f32 = lengths.iter().sum::<f32>().max(1e-6);
                let (mut best, mut at, mut run) = (f32::MAX, 0.0, 0.0);
                for (i, w) in points.windows(2).enumerate() {
                    let (d, t) = segment_distance(p, Vec2::from(w[0]), Vec2::from(w[1]));
                    if d < best {
                        best = d;
                        at = (run + t * lengths[i]) / total;
                    }
                    run += lengths[i];
                }
                let half = 0.5 * (width[0] + (width[1] - width[0]) * at);
                soft(half, best, *feather)
            }
            Shape::Lips { center, half_width, upper, lower, bow, feather } => {
                let d = p - Vec2::from(*center);
                let hw = half_width.max(1e-4);
                let x = (d.x / hw).clamp(-1.0, 1.0);
                let across = (1.0 - x * x).max(0.0);
                let bow_dip = bow * (-(d.x / (0.18 * hw)).powi(2)).exp();
                let top = upper * across.powf(0.55) - bow_dip;
                let bottom = -lower * across.powf(0.5);
                let inside_x = soft(hw, d.x.abs(), *feather);
                let inside_y = soft(top, d.y, *feather) * soft(-bottom, -d.y, *feather);
                inside_x * inside_y
            }
        }
    }
}

impl MaskRecipe {
    /// The mask's value at a chart point.
    pub fn value(&self, p: Vec2) -> f32 {
        let one = |q: Vec2| {
            let mut v = 0.0f32;
            for (op, s) in &self.shapes {
                let s = s.value(q);
                v = match op {
                    Op::Add => v.max(s),
                    Op::Subtract => v * (1.0 - s),
                    Op::Multiply => v * s,
                };
            }
            v
        };
        let mut v = one(p);
        if self.mirror {
            v = v.max(one(Vec2::new(-p.x, p.y)));
        }
        if self.breakup > 0.0 {
            let s = self.breakup_scale.max(1e-3);
            let n = fbm2(p.x / s, p.y / s, 0, 0, 3, 0.5, self.seed);
            v *= 1.0 - self.breakup * smoothstep(0.35, 0.75, n);
        }
        v.clamp(0.0, 1.0)
    }

    /// The mask rendered over the chart window at `size` by `size` pixels.
    pub fn render(&self, size: usize) -> Image {
        Image::from_fn(size, size, 1, |x, y, out| out[0] = self.value(pixel_to_chart(x, y, size)))
    }
}

pub fn pixel_to_chart(x: usize, y: usize, size: usize) -> Vec2 {
    let u = (x as f32 + 0.5) / size as f32;
    let v = (y as f32 + 0.5) / size as f32;
    Vec2::new(CHART_X.0 + u * (CHART_X.1 - CHART_X.0), CHART_Y.1 - v * (CHART_Y.1 - CHART_Y.0))
}

/// A chart point's texture coordinates in a mask image (u right, v down).
pub fn chart_to_uv(p: Vec2) -> (f32, f32) {
    ((p.x - CHART_X.0) / (CHART_X.1 - CHART_X.0), (CHART_Y.1 - p.y) / (CHART_Y.1 - CHART_Y.0))
}

/// The kinds of makeup with built-in masks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Foundation,
    Concealer,
    Blush,
    Contour,
    Highlight,
    Bronzer,
    Eyeshadow,
    Eyeliner,
    BrowTint,
    Lipstick,
    LipGloss,
}

pub const KINDS: [Kind; 11] = [Kind::Foundation, Kind::Concealer, Kind::Blush, Kind::Contour, Kind::Highlight, Kind::Bronzer, Kind::Eyeshadow, Kind::Eyeliner, Kind::BrowTint, Kind::Lipstick, Kind::LipGloss];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Foundation => "foundation",
            Kind::Concealer => "concealer",
            Kind::Blush => "blush",
            Kind::Contour => "contour",
            Kind::Highlight => "highlight",
            Kind::Bronzer => "bronzer",
            Kind::Eyeshadow => "eyeshadow",
            Kind::Eyeliner => "eyeliner",
            Kind::BrowTint => "brow_tint",
            Kind::Lipstick => "lipstick",
            Kind::LipGloss => "lip_gloss",
        }
    }
}

fn eye_opening(c: &FaceChart, grow: f32) -> Shape {
    Shape::Ellipse { center: c.eye, radii: [c.eye_half[0] * (1.0 + grow), c.eye_half[1] * (1.0 + 2.5 * grow)], angle_deg: 4.0, feather: 0.025 }
}

fn lips(c: &FaceChart, grow: f32, feather: f32) -> Shape {
    Shape::Lips { center: c.mouth, half_width: c.mouth_half_width * (1.0 + grow), upper: c.upper_lip * (1.0 + grow), lower: c.lower_lip * (1.0 + grow), bow: 0.018, feather }
}

fn brow(c: &FaceChart, widths: [f32; 2], feather: f32) -> Shape {
    let mid = [0.5 * (c.brow_inner[0] + c.brow_outer[0]) + 0.04, c.brow_inner[1] + 0.05];
    Shape::Stroke { points: vec![c.brow_inner, mid, c.brow_outer], width: widths, feather }
}

/// The built-in mask of a kind on a chart (our own shapes).
pub fn preset(kind: Kind, c: &FaceChart) -> MaskRecipe {
    let e = c.eye;
    let mut r = MaskRecipe::default();
    let add = |s: Shape| (Op::Add, s);
    let sub = |s: Shape| (Op::Subtract, s);
    r.shapes = match kind {
        Kind::Foundation => vec![
            add(Shape::Ellipse { center: [0.0, 0.5 * (c.chin[1] + 0.55)], radii: [0.98, 0.5 * (0.55 - c.chin[1]) + 0.1], angle_deg: 0.0, feather: 0.14 }),
            sub(eye_opening(c, 0.15)),
            sub(brow(c, [0.1, 0.06], 0.03)),
            sub(lips(c, 0.05, 0.02)),
        ],
        Kind::Concealer => vec![add(Shape::Ellipse { center: [e[0] - 0.02, e[1] - 0.17], radii: [0.21, 0.085], angle_deg: -8.0, feather: 0.07 }), sub(eye_opening(c, 0.1))],
        Kind::Blush => vec![add(Shape::Ellipse { center: c.cheek, radii: [0.25, 0.17], angle_deg: 22.0, feather: 0.16 })],
        Kind::Contour => vec![
            add(Shape::Stroke { points: vec![[c.cheekbone[0] + 0.22, c.cheekbone[1] - 0.12], [c.cheek[0] - 0.02, c.cheek[1] - 0.12]], width: [0.16, 0.06], feather: 0.07 }),
            add(Shape::Stroke { points: vec![[c.temple[0] + 0.05, c.temple[1] + 0.25], [c.temple[0] + 0.02, c.temple[1] - 0.15]], width: [0.14, 0.1], feather: 0.08 }),
            add(Shape::Stroke { points: vec![[c.jaw[0] + 0.12, c.jaw[1] + 0.15], [c.jaw[0] - 0.1, c.jaw[1] - 0.18], [0.3, c.chin[1] + 0.02]], width: [0.12, 0.06], feather: 0.07 }),
        ],
        Kind::Highlight => vec![
            add(Shape::Stroke { points: vec![[c.cheekbone[0] + 0.12, c.cheekbone[1] + 0.02], [c.cheek[0] - 0.05, c.cheek[1] + 0.14]], width: [0.1, 0.05], feather: 0.05 }),
            add(Shape::Stroke { points: vec![[0.0, -0.08], [0.0, c.nose_tip[1] + 0.1]], width: [0.05, 0.07], feather: 0.035 }),
            add(Shape::Ellipse { center: [0.0, c.mouth[1] + c.upper_lip + 0.05], radii: [0.06, 0.03], angle_deg: 0.0, feather: 0.025 }),
            add(Shape::Ellipse { center: [e[0] - 0.24, e[1] - 0.01], radii: [0.035, 0.03], angle_deg: 0.0, feather: 0.02 }),
        ],
        Kind::Bronzer => vec![
            add(Shape::Ellipse { center: [0.62, 0.45], radii: [0.35, 0.22], angle_deg: -30.0, feather: 0.18 }),
            add(Shape::Ellipse { center: [c.cheekbone[0], c.cheekbone[1] - 0.15], radii: [0.28, 0.2], angle_deg: 25.0, feather: 0.18 }),
            add(Shape::Ellipse { center: [0.0, c.nose_tip[1] + 0.12], radii: [0.08, 0.18], angle_deg: 0.0, feather: 0.1 }),
        ],
        Kind::Eyeshadow => vec![add(Shape::Ellipse { center: [e[0] + 0.02, e[1] + 0.07], radii: [c.eye_half[0] * 1.35, 0.15], angle_deg: 6.0, feather: 0.07 }), sub(eye_opening(c, 0.05))],
        Kind::Eyeliner => {
            let (hx, hy) = (c.eye_half[0], c.eye_half[1]);
            let lid = |t: f32| [e[0] + hx * t, e[1] + hy * (1.0 - t * t).max(0.0).sqrt() * 1.05 + 0.006];
            vec![add(Shape::Stroke { points: vec![lid(-0.92), lid(-0.5), lid(0.0), lid(0.5), lid(0.95), [e[0] + hx * 1.35, e[1] + hy * 1.1]], width: [0.012, 0.03], feather: 0.008 })]
        }
        Kind::BrowTint => vec![add(brow(c, [0.09, 0.035], 0.02))],
        Kind::Lipstick => vec![add(lips(c, 0.0, 0.012))],
        Kind::LipGloss => vec![add(Shape::Ellipse { center: [0.0, c.mouth[1] - 0.45 * c.lower_lip], radii: [0.45 * c.mouth_half_width, 0.4 * c.lower_lip], angle_deg: 0.0, feather: 0.03 })],
    };
    if kind == Kind::Foundation || kind == Kind::Bronzer || kind == Kind::Blush {
        r.breakup = 0.15;
    }
    r
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    Normal,
    Multiply,
}

/// One makeup layer: a colour (linear), how much it covers, how it blends, what it does to the surface, and its mask.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    pub kind: Kind,
    pub color: [f32; 3],
    pub opacity: f32,
    pub blend: Blend,
    pub roughness: Option<f32>,
    pub gloss: f32,
    pub shimmer: f32,
    pub mask: MaskRecipe,
}

impl Default for Layer {
    fn default() -> Self {
        Layer { name: String::new(), kind: Kind::Foundation, color: [0.5, 0.35, 0.28], opacity: 0.5, blend: Blend::Normal, roughness: None, gloss: 0.0, shimmer: 0.0, mask: MaskRecipe::default() }
    }
}

impl Layer {
    /// A layer of a kind with its built-in mask on the chart and our defaults for how that product behaves.
    pub fn of(kind: Kind, color: [f32; 3], opacity: f32, chart: &FaceChart) -> Layer {
        let (blend, roughness, gloss, shimmer) = match kind {
            Kind::Foundation => (Blend::Normal, Some(0.5), 0.0, 0.0),
            Kind::Concealer => (Blend::Normal, Some(0.55), 0.0, 0.0),
            Kind::Blush | Kind::Bronzer | Kind::Contour => (Blend::Multiply, None, 0.0, 0.0),
            Kind::Highlight => (Blend::Normal, Some(0.3), 0.1, 0.6),
            Kind::Eyeshadow => (Blend::Multiply, None, 0.0, 0.2),
            Kind::Eyeliner | Kind::BrowTint => (Blend::Normal, Some(0.45), 0.0, 0.0),
            Kind::Lipstick => (Blend::Normal, Some(0.35), 0.2, 0.0),
            Kind::LipGloss => (Blend::Normal, Some(0.08), 0.9, 0.0),
        };
        Layer { name: kind.name().into(), kind, color, opacity, blend, roughness, gloss, shimmer, mask: preset(kind, chart) }
    }
}

/// The surface terms makeup changes at one point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub albedo: [f32; 3],
    pub roughness: f32,
    pub oil: f32,
    pub shimmer: f32,
}

/// Layers composited in order over a surface, each by its mask value at the point.
pub fn composite(base: Surface, layers: &[(&Layer, f32)]) -> Surface {
    let mut s = base;
    for (layer, mask) in layers {
        let a = (layer.opacity * mask).clamp(0.0, 1.0);
        if a <= 0.0 {
            continue;
        }
        for c in 0..3 {
            s.albedo[c] = match layer.blend {
                Blend::Normal => s.albedo[c] + (layer.color[c] - s.albedo[c]) * a,
                Blend::Multiply => s.albedo[c] * (1.0 + (layer.color[c] - 1.0) * a),
            };
        }
        if let Some(r) = layer.roughness {
            s.roughness += (r - s.roughness) * a;
        }
        s.oil = s.oil.max(layer.gloss * a);
        s.shimmer += (layer.shimmer - s.shimmer) * a * (layer.shimmer > 0.0) as u8 as f32;
    }
    s
}

/// Each layer's mask at mesh points by frontal projection onto the chart, faded on surfaces that turn away from the
/// face's front (so a cheek mask does not land on the ear).
pub fn vertex_masks(layers: &[Layer], frame: &FaceFrame, positions: &[[f32; 3]], normals: &[[f32; 3]]) -> Vec<Vec<f32>> {
    let front = frame.forward();
    layers
        .iter()
        .map(|l| {
            positions
                .iter()
                .zip(normals)
                .map(|(p, n)| {
                    let facing = smoothstep(0.05, 0.45, Vec3::from(*n).dot(front));
                    if facing <= 0.0 {
                        0.0
                    } else {
                        l.mask.value(frame.chart(Vec3::from(*p))) * facing
                    }
                })
                .collect()
        })
        .collect()
}
