use serde::{Deserialize, Serialize};

use crate::image::{Image, Rect};
use crate::tflite::Model;

const SIZE: usize = 128;
const SCORE: f32 = 0.5;
const OVERLAP: f32 = 0.3;

/// A face found in an image: its score, its box (x, y, width, height in pixels) and six keypoints in pixels, in
/// the detector's order: the eye on the image's left, the eye on its right, nose tip, mouth centre, and the ear
/// tragions on the image's left and right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Detection {
    pub score: f32,
    pub bounds: [f32; 4],
    pub keypoints: [[f32; 2]; 6],
}

/// The short-range face detector (MediaPipe's BlazeFace model from the form3d-vision pack, 128 by 128 input) with
/// its anchor layout and decoding: 896 anchors on 16 by 16 cells (2 each) and 8 by 8 cells (6 each), unit size,
/// offsets scaled by 128, sigmoid scores above 0.5, and weighted non-maximum suppression at 0.3 overlap.
#[derive(Debug, Clone)]
pub struct Detector {
    model: Model,
    anchors: Vec<[f32; 2]>,
}

fn anchors() -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(896);
    for (cells, per) in [(16usize, 2usize), (8, 6)] {
        for y in 0..cells {
            for x in 0..cells {
                for _ in 0..per {
                    out.push([(x as f32 + 0.5) / cells as f32, (y as f32 + 0.5) / cells as f32]);
                }
            }
        }
    }
    out
}

fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    let inter = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
    let union = a[2] * a[3] + b[2] * b[3] - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

impl Detector {
    /// Reads the detector model bytes (`face_detection_short_range.tflite`).
    pub fn from_bytes(bytes: &[u8]) -> Result<Detector, String> {
        let model = Model::from_bytes(bytes)?;
        if model.input_shape(0) != Some(&[1, SIZE, SIZE, 3][..]) || model.output_shape(0).map(|s| s.iter().product::<usize>()) != Some(896 * 16) {
            return Err("this is not the short-range face detector (128 by 128 in, 896 by 16 out)".into());
        }
        Ok(Detector { model, anchors: anchors() })
    }

    /// Every face in `image`, best first.
    pub fn detect(&self, image: &Image) -> Result<Vec<Detection>, String> {
        let side = image.width.max(image.height) as f32;
        let frame = Rect { centre: [image.width as f32 * 0.5, image.height as f32 * 0.5], width: side, height: side, rotation: 0.0 };
        let input = image.tensor(&frame, SIZE, -1.0, 1.0);
        let out = self.model.run(&[&input])?;
        let (boxes, scores) = (&out[0], &out[1]);
        let s = SIZE as f32;
        let mut found: Vec<Detection> = Vec::new();
        for (k, a) in self.anchors.iter().enumerate() {
            let score = 1.0 / (1.0 + (-scores[k].clamp(-100.0, 100.0)).exp());
            if score < SCORE {
                continue;
            }
            let r = &boxes[k * 16..(k + 1) * 16];
            let (cx, cy, w, h) = (r[0] / s + a[0], r[1] / s + a[1], r[2] / s, r[3] / s);
            let p0 = frame.to_image(cx - w * 0.5, cy - h * 0.5);
            let p1 = frame.to_image(cx + w * 0.5, cy + h * 0.5);
            let mut keypoints = [[0.0f32; 2]; 6];
            for (j, kp) in keypoints.iter_mut().enumerate() {
                *kp = frame.to_image(r[4 + 2 * j] / s + a[0], r[5 + 2 * j] / s + a[1]);
            }
            found.push(Detection { score, bounds: [p0[0], p0[1], p1[0] - p0[0], p1[1] - p0[1]], keypoints });
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut out = Vec::new();
        while let Some(top) = found.first().cloned() {
            let (group, rest): (Vec<Detection>, Vec<Detection>) = found.into_iter().partition(|d| iou(&d.bounds, &top.bounds) > OVERLAP);
            found = rest;
            let total: f32 = group.iter().map(|d| d.score).sum();
            let mut merged = Detection { score: top.score, bounds: [0.0; 4], keypoints: [[0.0; 2]; 6] };
            for d in &group {
                let w = d.score / total;
                for c in 0..4 {
                    merged.bounds[c] += d.bounds[c] * w;
                }
                for j in 0..6 {
                    merged.keypoints[j][0] += d.keypoints[j][0] * w;
                    merged.keypoints[j][1] += d.keypoints[j][1] * w;
                }
            }
            out.push(merged);
        }
        Ok(out)
    }
}
