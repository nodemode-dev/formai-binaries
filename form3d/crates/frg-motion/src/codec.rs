use glam::{Quat, Vec3};

const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
const STEPS: f32 = 32767.0;

pub(crate) struct Writer {
    pub out: Vec<u8>,
}

impl Writer {
    pub fn new(magic: &[u8; 8], format: u32) -> Writer {
        let mut w = Writer { out: magic.to_vec() };
        w.u32(format);
        w
    }

    pub fn u8(&mut self, v: u8) {
        self.out.push(v);
    }

    pub fn u16(&mut self, v: u16) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    pub fn i16(&mut self, v: i16) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    pub fn f32(&mut self, v: f32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    pub fn vec3(&mut self, v: Vec3) {
        for x in v.to_array() {
            self.f32(x);
        }
    }

    pub fn quat(&mut self, q: Quat) {
        for x in q.to_array() {
            self.f32(x);
        }
    }

    pub fn str(&mut self, s: &str) -> Result<(), String> {
        let len = u16::try_from(s.len()).map_err(|_| format!("the name {s} is too long"))?;
        self.u16(len);
        self.out.extend_from_slice(s.as_bytes());
        Ok(())
    }

    pub fn packed(&mut self, q: Quat) {
        self.out.extend_from_slice(&pack_quat(q));
    }
}

pub(crate) struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    what: &'static str,
}

impl<'a> Reader<'a> {
    pub fn open(data: &'a [u8], magic: &[u8; 8], newest: u32, what: &'static str) -> Result<(Reader<'a>, u32), String> {
        if data.len() < 12 || &data[..8] != magic {
            return Err(format!("not a {what} file"));
        }
        let mut r = Reader { data, at: 8, what };
        let format = r.u32()?;
        if format == 0 || format > newest {
            return Err(format!("{what} format {format} is not one this build reads (1 to {newest})"));
        }
        Ok((r, format))
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.data.len()).ok_or_else(|| format!("the {} file ends early", self.what))?;
        let s = &self.data[self.at..end];
        self.at = end;
        Ok(s)
    }

    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn i16(&mut self) -> Result<i16, String> {
        let b = self.take(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    pub fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn f32(&mut self) -> Result<f32, String> {
        let b = self.take(4)?;
        let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if v.is_finite() {
            Ok(v)
        } else {
            Err(format!("the {} file holds a number that is not finite", self.what))
        }
    }

    pub fn vec3(&mut self) -> Result<Vec3, String> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    pub fn quat(&mut self) -> Result<Quat, String> {
        let q = Quat::from_xyzw(self.f32()?, self.f32()?, self.f32()?, self.f32()?);
        if q.length_squared() < 1e-12 {
            return Err(format!("the {} file holds a rotation of length zero", self.what));
        }
        Ok(q.normalize())
    }

    pub fn str(&mut self) -> Result<String, String> {
        let n = self.u16()? as usize;
        let b = self.take(n)?;
        String::from_utf8(b.to_vec()).map_err(|_| format!("the {} file holds a name that is not UTF-8", self.what))
    }

    pub fn packed(&mut self) -> Result<Quat, String> {
        let b = self.take(6)?;
        Ok(unpack_quat([b[0], b[1], b[2], b[3], b[4], b[5]]))
    }

    pub fn end(&self) -> Result<(), String> {
        if self.at == self.data.len() {
            Ok(())
        } else {
            Err(format!("the {} file has {} bytes after its end", self.what, self.data.len() - self.at))
        }
    }
}

fn quantise(c: f32) -> u64 {
    ((c / HALF).clamp(-1.0, 1.0) * 0.5 + 0.5).mul_add(STEPS, 0.5).floor() as u64
}

/// A unit quaternion in 48 bits: the index of the largest component (made positive) in the top two bits, then the
/// other three in order, each scaled from [-1/sqrt 2, 1/sqrt 2] to 15 bits.
pub(crate) fn pack_quat(q: Quat) -> [u8; 6] {
    let q = q.normalize();
    let a = q.to_array();
    let big = (0..4).max_by(|i, j| a[*i].abs().total_cmp(&a[*j].abs()).then(j.cmp(i))).unwrap_or(3);
    let sign = if a[big] < 0.0 { -1.0 } else { 1.0 };
    let mut bits: u64 = (big as u64) << 45;
    let mut shift = 30;
    for (i, c) in a.iter().enumerate() {
        if i == big {
            continue;
        }
        bits |= quantise(c * sign) << shift;
        shift -= 15;
    }
    let b = bits.to_le_bytes();
    [b[0], b[1], b[2], b[3], b[4], b[5]]
}

pub(crate) fn unpack_quat(b: [u8; 6]) -> Quat {
    let bits = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], 0, 0]);
    let big = ((bits >> 45) & 3) as usize;
    let mut a = [0.0f32; 4];
    let mut shift = 30;
    let mut sum = 0.0;
    for (i, slot) in a.iter_mut().enumerate() {
        if i == big {
            continue;
        }
        let v = ((bits >> shift) & 0x7fff) as f32;
        *slot = (v / STEPS * 2.0 - 1.0) * HALF;
        sum += *slot * *slot;
        shift -= 15;
    }
    a[big] = (1.0 - sum).max(0.0).sqrt();
    Quat::from_array(a).normalize()
}
