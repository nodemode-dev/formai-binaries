/// A colour as the app's tokens give it: sRGB-encoded, each channel 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub [f32; 3]);

impl Rgb {
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Rgb([r, g, b])
    }

    pub const fn bytes(r: u8, g: u8, b: u8) -> Self {
        Rgb([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
    }

    /// `#rrggbb`, `#rgb`, with or without the hash, as a CSS token gives it.
    pub fn hex(text: &str) -> Option<Self> {
        let t = text.trim().trim_start_matches('#');
        let digit = |i: usize| u8::from_str_radix(t.get(i..i + 1)?, 16).ok();
        let pair = |i: usize| u8::from_str_radix(t.get(i..i + 2)?, 16).ok();
        match t.len() {
            3 => Some(Rgb::bytes(digit(0)? * 17, digit(1)? * 17, digit(2)? * 17)),
            6 => Some(Rgb::bytes(pair(0)?, pair(2)?, pair(4)?)),
            _ => None,
        }
    }

    pub fn linear(self) -> [f32; 3] {
        self.0.map(|c| {
            let c = c.clamp(0.0, 1.0);
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    }

    pub fn scaled(self, k: f32) -> [f32; 3] {
        self.linear().map(|c| c * k)
    }
}
