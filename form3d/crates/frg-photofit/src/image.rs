use serde::{Deserialize, Serialize};

/// An image as 8-bit pixels, row-major, top row first, 3 (RGB) or 4 (RGBA, alpha ignored) channels.
#[derive(Debug, Clone, Copy)]
pub struct Image<'a> {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub pixels: &'a [u8],
}

/// A rectangle turned by `rotation` radians about its centre, in image pixels (y down): its x axis runs along
/// (cos r, sin r).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub centre: [f32; 2],
    pub width: f32,
    pub height: f32,
    pub rotation: f32,
}

impl Rect {
    /// A point of the rectangle given in its own unit coordinates (0..1 across, 0..1 down), in image pixels.
    pub fn to_image(&self, u: f32, v: f32) -> [f32; 2] {
        let (lx, ly) = ((u - 0.5) * self.width, (v - 0.5) * self.height);
        let (s, c) = self.rotation.sin_cos();
        [self.centre[0] + lx * c - ly * s, self.centre[1] + lx * s + ly * c]
    }
}

impl<'a> Image<'a> {
    pub fn new(width: usize, height: usize, channels: usize, pixels: &'a [u8]) -> Result<Image<'a>, String> {
        if !(channels == 3 || channels == 4) {
            return Err(format!("{channels} channels; an image has 3 or 4"));
        }
        if width == 0 || height == 0 || pixels.len() != width * height * channels {
            return Err(format!("{} bytes do not make a {width} by {height} image of {channels} channels", pixels.len()));
        }
        Ok(Image { width, height, channels, pixels })
    }

    fn pixel(&self, x: isize, y: isize) -> Option<[f32; 3]> {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return None;
        }
        let k = (y as usize * self.width + x as usize) * self.channels;
        Some([self.pixels[k] as f32, self.pixels[k + 1] as f32, self.pixels[k + 2] as f32])
    }

    /// The colour at a point (pixel centres at half-integers), bilinear, zero outside the image.
    pub fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let mut out = [0.0f32; 3];
        for (dx, dy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
            if let Some(p) = self.pixel(x0 as isize + dx, y0 as isize + dy) {
                for c in 0..3 {
                    out[c] += p[c] * w;
                }
            }
        }
        out
    }

    /// The rectangle resampled into a `size` by `size` RGB tensor (row-major, channels last), each value mapped
    /// from 0..255 to lo..hi.
    pub fn tensor(&self, rect: &Rect, size: usize, lo: f32, hi: f32) -> Vec<f32> {
        let mut out = Vec::with_capacity(size * size * 3);
        let k = (hi - lo) / 255.0;
        for v in 0..size {
            for u in 0..size {
                let p = rect.to_image((u as f32 + 0.5) / size as f32, (v as f32 + 0.5) / size as f32);
                for c in self.sample(p[0], p[1]) {
                    out.push(lo + c * k);
                }
            }
        }
        out
    }
}
