use serde::{Deserialize, Serialize};

/// A floating-point image, rows top to bottom, channels interleaved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data: Vec<f32>,
}

impl Image {
    pub fn new(width: usize, height: usize, channels: usize) -> Image {
        Image { width, height, channels, data: vec![0.0; width * height * channels] }
    }

    pub fn filled(width: usize, height: usize, value: &[f32]) -> Image {
        let mut data = Vec::with_capacity(width * height * value.len());
        for _ in 0..width * height {
            data.extend_from_slice(value);
        }
        Image { width, height, channels: value.len(), data }
    }

    pub fn from_fn(width: usize, height: usize, channels: usize, f: impl Fn(usize, usize, &mut [f32])) -> Image {
        let mut img = Image::new(width, height, channels);
        for y in 0..height {
            for x in 0..width {
                let i = (y * width + x) * channels;
                f(x, y, &mut img.data[i..i + channels]);
            }
        }
        img
    }

    /// Decodes 8-bit samples into [0, 1], as stored (no transfer function).
    pub fn from_u8(width: usize, height: usize, channels: usize, bytes: &[u8]) -> Option<Image> {
        if channels == 0 || bytes.len() != width * height * channels {
            return None;
        }
        Some(Image { width, height, channels, data: bytes.iter().map(|b| *b as f32 / 255.0).collect() })
    }

    pub fn get(&self, x: usize, y: usize, c: usize) -> f32 {
        self.data[(y * self.width + x) * self.channels + c]
    }

    pub fn set(&mut self, x: usize, y: usize, c: usize, v: f32) {
        self.data[(y * self.width + x) * self.channels + c] = v;
    }

    pub fn pixel(&self, x: usize, y: usize) -> &[f32] {
        let i = (y * self.width + x) * self.channels;
        &self.data[i..i + self.channels]
    }

    pub fn pixel_mut(&mut self, x: usize, y: usize) -> &mut [f32] {
        let i = (y * self.width + x) * self.channels;
        &mut self.data[i..i + self.channels]
    }

    /// The sample at integer coordinates that wrap round the edges (a tile) or clamp to them.
    pub fn at(&self, x: isize, y: isize, c: usize, wrap: bool) -> f32 {
        let (w, h) = (self.width as isize, self.height as isize);
        let (x, y) = if wrap { (x.rem_euclid(w), y.rem_euclid(h)) } else { (x.clamp(0, w - 1), y.clamp(0, h - 1)) };
        self.get(x as usize, y as usize, c)
    }

    /// Bilinear sample at texture coordinates (0 to 1 across the image, pixel centres at half steps).
    pub fn sample(&self, u: f32, v: f32, c: usize, wrap: bool) -> f32 {
        let x = u * self.width as f32 - 0.5;
        let y = v * self.height as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        let a = self.at(x0, y0, c, wrap) * (1.0 - fx) + self.at(x0 + 1, y0, c, wrap) * fx;
        let b = self.at(x0, y0 + 1, c, wrap) * (1.0 - fx) + self.at(x0 + 1, y0 + 1, c, wrap) * fx;
        a * (1.0 - fy) + b * fy
    }

    pub fn channel(&self, c: usize) -> Image {
        let mut out = Image::new(self.width, self.height, 1);
        for (i, v) in out.data.iter_mut().enumerate() {
            *v = self.data[i * self.channels + c];
        }
        out
    }

    /// A separable Gaussian blur of standard deviation `sigma` pixels, wrapping (a tile) or clamping at the edges.
    pub fn blur(&self, sigma: f32, wrap: bool) -> Image {
        if sigma <= 0.0 {
            return self.clone();
        }
        let radius = (3.0 * sigma).ceil() as isize;
        let kernel: Vec<f32> = (-radius..=radius).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let total: f32 = kernel.iter().sum();
        let kernel: Vec<f32> = kernel.iter().map(|k| k / total).collect();
        let (w, h, n) = (self.width, self.height, self.channels);
        let row = w * n;
        let mut out = Image::new(w, h, n);
        if row == 0 || h == 0 {
            return out;
        }
        let held = |i: isize, of: usize| if wrap { i.rem_euclid(of as isize) as usize } else { i.clamp(0, of as isize - 1) as usize };
        let add = |to: &mut [f32], from: &[f32], share: f32| to.iter_mut().zip(from).for_each(|(s, v)| *s += share * v);
        let mut pass = vec![0.0f32; row * h];
        let mut wide = vec![0.0f32; row + 2 * radius as usize * n];
        let columns: Vec<usize> = (-radius..w as isize + radius).map(|x| held(x, w) * n).collect();
        for (to, from) in pass.chunks_exact_mut(row).zip(self.data.chunks_exact(row)) {
            wide.chunks_exact_mut(n).zip(&columns).for_each(|(px, x)| px.copy_from_slice(&from[*x..*x + n]));
            for (k, share) in kernel.iter().enumerate() {
                add(to, &wide[k * n..k * n + row], *share);
            }
        }
        for (y, to) in out.data.chunks_exact_mut(row).enumerate() {
            for (k, share) in kernel.iter().enumerate() {
                let from = held(y as isize + k as isize - radius, h) * row;
                add(to, &pass[from..from + row], *share);
            }
        }
        out
    }

    /// Every sample clamped to [0, 1] and scaled to 8 bits, rounding to nearest.
    pub fn to_u8(&self) -> Vec<u8> {
        self.data.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect()
    }

    /// Every sample clamped to [0, 1] and scaled to 16 bits.
    pub fn to_u16(&self) -> Vec<u16> {
        self.data.iter().map(|v| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16).collect()
    }

    pub fn min_max(&self, c: usize) -> (f32, f32) {
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for i in 0..self.width * self.height {
            let v = self.data[i * self.channels + c];
            lo = lo.min(v);
            hi = hi.max(v);
        }
        (lo, hi)
    }
}

/// A tangent-space normal map (x right, y up, z out, encoded as (n + 1) / 2) from a height field in the same units as
/// `texel` (the size of one pixel), wrapping at the edges when the field is a tile.
pub fn normals_from_height(height: &Image, texel: f32, wrap: bool) -> Image {
    let mut out = Image::new(height.width, height.height, 3);
    for y in 0..height.height {
        for x in 0..height.width {
            let (xi, yi) = (x as isize, y as isize);
            let dx = (height.at(xi + 1, yi, 0, wrap) - height.at(xi - 1, yi, 0, wrap)) / (2.0 * texel);
            let dy = (height.at(xi, yi - 1, 0, wrap) - height.at(xi, yi + 1, 0, wrap)) / (2.0 * texel);
            let len = (dx * dx + dy * dy + 1.0).sqrt();
            let p = out.pixel_mut(x, y);
            p[0] = (-dx / len) * 0.5 + 0.5;
            p[1] = (-dy / len) * 0.5 + 0.5;
            p[2] = (1.0 / len) * 0.5 + 0.5;
        }
    }
    out
}
