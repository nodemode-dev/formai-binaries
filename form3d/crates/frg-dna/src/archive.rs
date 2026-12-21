pub type Result<T> = std::result::Result<T, String>;

/// One description of a structure's wire layout serves both directions: a reader fills the value from the bytes,
/// a writer emits it. Every number is big-endian; every list is a u32 count and its elements.
pub trait Archive {
    fn reading(&self) -> bool;
    fn u8(&mut self, v: &mut u8) -> Result<()>;
    fn u16(&mut self, v: &mut u16) -> Result<()>;
    fn u32(&mut self, v: &mut u32) -> Result<()>;
    fn f32(&mut self, v: &mut f32) -> Result<()>;
    /// A list count; on reading, refused when `min_bytes` per element would run past the end.
    fn count(&mut self, n: &mut usize, min_bytes: usize) -> Result<()>;
    fn position(&self) -> usize;
}

pub fn list<A: Archive + ?Sized, T: Default>(a: &mut A, v: &mut Vec<T>, min_bytes: usize, mut each: impl FnMut(&mut A, &mut T) -> Result<()>) -> Result<()> {
    let mut n = v.len();
    a.count(&mut n, min_bytes)?;
    if a.reading() {
        v.clear();
        v.resize_with(n, T::default);
    }
    for e in v.iter_mut() {
        each(a, e)?;
    }
    Ok(())
}

pub fn u16s<A: Archive + ?Sized>(a: &mut A, v: &mut Vec<u16>) -> Result<()> {
    list(a, v, 2, |a, e| a.u16(e))
}

pub fn u32s<A: Archive + ?Sized>(a: &mut A, v: &mut Vec<u32>) -> Result<()> {
    list(a, v, 4, |a, e| a.u32(e))
}

pub fn f32s<A: Archive + ?Sized>(a: &mut A, v: &mut Vec<f32>) -> Result<()> {
    list(a, v, 4, |a, e| a.f32(e))
}

pub fn string<A: Archive + ?Sized>(a: &mut A, v: &mut String) -> Result<()> {
    let mut bytes = v.as_bytes().to_vec();
    list(a, &mut bytes, 1, |a, e| a.u8(e))?;
    if a.reading() {
        *v = String::from_utf8(bytes).map_err(|_| "a DNA string is not UTF-8")?;
    }
    Ok(())
}

pub fn strings<A: Archive + ?Sized>(a: &mut A, v: &mut Vec<String>) -> Result<()> {
    list(a, v, 4, |a, e| string(a, e))
}

pub struct Reader<'a> {
    pub bytes: &'a [u8],
    pub pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, pos: 0 }
    }

    pub fn seek(&mut self, pos: usize) -> Result<()> {
        if pos > self.bytes.len() {
            return Err(format!("a DNA offset ({pos}) points past the end of the file ({})", self.bytes.len()));
        }
        self.pos = pos;
        Ok(())
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|e| *e <= self.bytes.len()).ok_or("the DNA file ends early")?;
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let s = self.take(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(s);
        Ok(out)
    }
}

impl Archive for Reader<'_> {
    fn reading(&self) -> bool {
        true
    }
    fn u8(&mut self, v: &mut u8) -> Result<()> {
        *v = self.array::<1>()?[0];
        Ok(())
    }
    fn u16(&mut self, v: &mut u16) -> Result<()> {
        *v = u16::from_be_bytes(self.array()?);
        Ok(())
    }
    fn u32(&mut self, v: &mut u32) -> Result<()> {
        *v = u32::from_be_bytes(self.array()?);
        Ok(())
    }
    fn f32(&mut self, v: &mut f32) -> Result<()> {
        *v = f32::from_be_bytes(self.array()?);
        Ok(())
    }
    fn count(&mut self, n: &mut usize, min_bytes: usize) -> Result<()> {
        let c = u32::from_be_bytes(self.array()?) as usize;
        if c.saturating_mul(min_bytes) > self.bytes.len() - self.pos {
            return Err(format!("a DNA list of {c} entries runs past the end of the file"));
        }
        *n = c;
        Ok(())
    }
    fn position(&self) -> usize {
        self.pos
    }
}

#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn patch_u32(&mut self, at: usize, v: u32) {
        self.bytes[at..at + 4].copy_from_slice(&v.to_be_bytes());
    }
}

impl Archive for Writer {
    fn reading(&self) -> bool {
        false
    }
    fn u8(&mut self, v: &mut u8) -> Result<()> {
        self.bytes.push(*v);
        Ok(())
    }
    fn u16(&mut self, v: &mut u16) -> Result<()> {
        self.bytes.extend_from_slice(&v.to_be_bytes());
        Ok(())
    }
    fn u32(&mut self, v: &mut u32) -> Result<()> {
        self.bytes.extend_from_slice(&v.to_be_bytes());
        Ok(())
    }
    fn f32(&mut self, v: &mut f32) -> Result<()> {
        self.bytes.extend_from_slice(&v.to_be_bytes());
        Ok(())
    }
    fn count(&mut self, n: &mut usize, _min_bytes: usize) -> Result<()> {
        let c = u32::try_from(*n).map_err(|_| "a list is too long for DNA")?;
        self.bytes.extend_from_slice(&c.to_be_bytes());
        Ok(())
    }
    fn position(&self) -> usize {
        self.bytes.len()
    }
}
