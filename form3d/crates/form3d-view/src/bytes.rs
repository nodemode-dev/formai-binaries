use glam::{Mat4, Vec4};

#[derive(Default)]
pub(crate) struct Bytes(pub Vec<u8>);

impl Bytes {
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn vec4(&mut self, v: Vec4) -> &mut Self {
        for x in v.to_array() {
            self.f32(x);
        }
        self
    }

    pub fn rgb(&mut self, c: [f32; 3], w: f32) -> &mut Self {
        self.vec4(Vec4::new(c[0], c[1], c[2], w))
    }

    pub fn mat4(&mut self, m: &Mat4) -> &mut Self {
        for x in m.to_cols_array() {
            self.f32(x);
        }
        self
    }

    pub fn pad_to(&mut self, size: usize) -> &mut Self {
        self.0.resize(size.max(self.0.len()), 0);
        self
    }
}

pub(crate) fn floats<const N: usize>(items: &[[f32; N]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(items.len() * N * 4);
    for item in items {
        for x in item {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    out
}

pub(crate) fn words(items: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(items.len() * 4);
    for x in items {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}
