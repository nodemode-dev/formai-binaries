/// A bounds-checked view of a FlatBuffers buffer: tables through their vtables, vectors, strings and scalars, every
/// read refused with an error when it would leave the bytes.
#[derive(Clone, Copy)]
pub struct Flat<'a> {
    pub bytes: &'a [u8],
}

#[derive(Clone, Copy, Debug)]
pub struct Table {
    pub pos: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Vector {
    pub start: usize,
    pub len: usize,
}

fn bad(what: &str) -> String {
    format!("the model file is malformed ({what})")
}

impl<'a> Flat<'a> {
    pub fn new(bytes: &'a [u8]) -> Flat<'a> {
        Flat { bytes }
    }

    fn take<const N: usize>(&self, at: usize) -> Result<[u8; N], String> {
        self.bytes.get(at..at.checked_add(N).ok_or_else(|| bad("offset"))?).and_then(|s| s.try_into().ok()).ok_or_else(|| bad("read past the end"))
    }

    pub fn u8_at(&self, at: usize) -> Result<u8, String> {
        Ok(self.take::<1>(at)?[0])
    }

    pub fn u16_at(&self, at: usize) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(at)?))
    }

    pub fn u32_at(&self, at: usize) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(at)?))
    }

    pub fn i32_at(&self, at: usize) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(at)?))
    }

    pub fn u64_at(&self, at: usize) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(at)?))
    }

    pub fn root(&self) -> Result<Table, String> {
        Ok(Table { pos: self.u32_at(0)? as usize })
    }

    /// The absolute position of field `index` of a table, or None when the field is absent.
    pub fn field(&self, t: Table, index: usize) -> Result<Option<usize>, String> {
        let vt = (t.pos as i64 - self.i32_at(t.pos)? as i64).try_into().map_err(|_| bad("vtable"))?;
        let size = self.u16_at(vt)? as usize;
        let slot = 4 + 2 * index;
        if slot + 2 > size {
            return Ok(None);
        }
        let off = self.u16_at(vt + slot)? as usize;
        Ok(if off == 0 { None } else { Some(t.pos + off) })
    }

    fn follow(&self, at: usize) -> Result<usize, String> {
        at.checked_add(self.u32_at(at)? as usize).ok_or_else(|| bad("offset"))
    }

    pub fn table(&self, t: Table, index: usize) -> Result<Option<Table>, String> {
        Ok(match self.field(t, index)? {
            Some(p) => Some(Table { pos: self.follow(p)? }),
            None => None,
        })
    }

    pub fn vector(&self, t: Table, index: usize) -> Result<Option<Vector>, String> {
        Ok(match self.field(t, index)? {
            Some(p) => {
                let v = self.follow(p)?;
                let len = self.u32_at(v)? as usize;
                Some(Vector { start: v + 4, len })
            }
            None => None,
        })
    }

    pub fn table_at(&self, v: Vector, k: usize) -> Result<Table, String> {
        if k >= v.len {
            return Err(bad("vector index"));
        }
        Ok(Table { pos: self.follow(v.start + 4 * k)? })
    }

    pub fn string(&self, t: Table, index: usize) -> Result<String, String> {
        Ok(match self.vector(t, index)? {
            Some(v) => {
                let end = v.start.checked_add(v.len).ok_or_else(|| bad("string"))?;
                String::from_utf8_lossy(self.bytes.get(v.start..end).ok_or_else(|| bad("string"))?).into_owned()
            }
            None => String::new(),
        })
    }

    pub fn i32s(&self, t: Table, index: usize) -> Result<Vec<i32>, String> {
        match self.vector(t, index)? {
            Some(v) => (0..v.len).map(|k| self.i32_at(v.start + 4 * k)).collect(),
            None => Ok(Vec::new()),
        }
    }

    pub fn bytes_of(&self, t: Table, index: usize) -> Result<&'a [u8], String> {
        match self.vector(t, index)? {
            Some(v) => self.bytes.get(v.start..v.start.checked_add(v.len).ok_or_else(|| bad("bytes"))?).ok_or_else(|| bad("bytes")),
            None => Ok(&[]),
        }
    }

    pub fn scalar_u8(&self, t: Table, index: usize, default: u8) -> Result<u8, String> {
        Ok(match self.field(t, index)? {
            Some(p) => self.u8_at(p)?,
            None => default,
        })
    }

    pub fn scalar_i32(&self, t: Table, index: usize, default: i32) -> Result<i32, String> {
        Ok(match self.field(t, index)? {
            Some(p) => self.i32_at(p)?,
            None => default,
        })
    }

    pub fn scalar_u32(&self, t: Table, index: usize, default: u32) -> Result<u32, String> {
        Ok(match self.field(t, index)? {
            Some(p) => self.u32_at(p)?,
            None => default,
        })
    }

    pub fn scalar_u64(&self, t: Table, index: usize, default: u64) -> Result<u64, String> {
        Ok(match self.field(t, index)? {
            Some(p) => self.u64_at(p)?,
            None => default,
        })
    }
}
