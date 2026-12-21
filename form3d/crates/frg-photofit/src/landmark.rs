use serde::{Deserialize, Serialize};

use crate::detect::Detection;
use crate::image::{Image, Rect};
use crate::tflite::Model;

const SIZE: usize = 192;
pub const POINTS: usize = 468;
const SCALE: f32 = 1.5;
const EYE_A: usize = 33;
const EYE_B: usize = 263;

/// The 468 face mesh landmarks of one face: x and y in image pixels, z relative depth in the same pixel scale
/// (smaller is nearer the camera), the face's presence score (0..1), the region the model looked at and the model that
/// found them (`Landmarker::digest`; empty when it is not known).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Landmarks {
    pub points: Vec<[f32; 3]>,
    pub presence: f32,
    pub region: Rect,
    #[serde(default)]
    pub model: String,
}

/// The face landmark model (MediaPipe's face mesh model from the form3d-vision pack, 192 by 192 input, 468 points
/// and a presence score). The region comes from a detection (box centre, turned so the eyes are level, the longer
/// side times 1.5), and `refine` runs it again on the region the first landmarks give.
#[derive(Debug, Clone)]
pub struct Landmarker {
    model: Model,
    digest: String,
}

fn turn(a: [f32; 2], b: [f32; 2]) -> f32 {
    (b[1] - a[1]).atan2(b[0] - a[0])
}

/// The region the landmark model reads for a detection.
pub fn region_from_detection(d: &Detection) -> Rect {
    let centre = [d.bounds[0] + d.bounds[2] * 0.5, d.bounds[1] + d.bounds[3] * 0.5];
    let side = d.bounds[2].max(d.bounds[3]) * SCALE;
    Rect { centre, width: side, height: side, rotation: turn(d.keypoints[0], d.keypoints[1]) }
}

/// The region for landmarks already found: turned by the outer eye corners, the points' box in that frame, the
/// longer side times 1.5.
pub fn region_from_points(points: &[[f32; 3]]) -> Rect {
    let rotation = turn([points[EYE_A][0], points[EYE_A][1]], [points[EYE_B][0], points[EYE_B][1]]);
    let (s, c) = rotation.sin_cos();
    let local: Vec<[f32; 2]> = points.iter().map(|p| [p[0] * c + p[1] * s, -p[0] * s + p[1] * c]).collect();
    let lo = local.iter().fold([f32::INFINITY; 2], |m, p| [m[0].min(p[0]), m[1].min(p[1])]);
    let hi = local.iter().fold([f32::NEG_INFINITY; 2], |m, p| [m[0].max(p[0]), m[1].max(p[1])]);
    let (lx, ly) = ((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5);
    let side = (hi[0] - lo[0]).max(hi[1] - lo[1]) * SCALE;
    Rect { centre: [lx * c - ly * s, lx * s + ly * c], width: side, height: side, rotation }
}

impl Landmarker {
    /// Reads the landmark model bytes (`face_landmark.tflite`).
    pub fn from_bytes(bytes: &[u8]) -> Result<Landmarker, String> {
        let model = Model::from_bytes(bytes)?;
        if model.input_shape(0) != Some(&[1, SIZE, SIZE, 3][..]) || model.output_shape(0).map(|s| s.iter().product::<usize>()) != Some(POINTS * 3) {
            return Err("this is not the face landmark model (192 by 192 in, 468 points out)".into());
        }
        Ok(Landmarker { model, digest: frg_body::digest(bytes) })
    }

    /// The digest of the model file (`frg_body::digest`), which every `Landmarks` it finds carries.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// The landmarks inside `region` of `image`.
    pub fn run(&self, image: &Image, region: &Rect) -> Result<Landmarks, String> {
        let input = image.tensor(region, SIZE, 0.0, 1.0);
        let out = self.model.run(&[&input])?;
        let s = SIZE as f32;
        let points = out[0]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| {
                let q = region.to_image(p[0] / s, p[1] / s);
                [q[0], q[1], p[2] / s * region.width]
            })
            .collect();
        let presence = 1.0 / (1.0 + (-out[1][0]).exp());
        Ok(Landmarks { points, presence, region: *region, model: self.digest.clone() })
    }

    /// The landmarks of a detected face: a pass on the detection's region, then `refine` passes on the region
    /// the previous landmarks give.
    pub fn landmarks(&self, image: &Image, detection: &Detection, refine: usize) -> Result<Landmarks, String> {
        let mut found = self.run(image, &region_from_detection(detection))?;
        for _ in 0..refine {
            found = self.run(image, &region_from_points(&found.points))?;
        }
        Ok(found)
    }
}
