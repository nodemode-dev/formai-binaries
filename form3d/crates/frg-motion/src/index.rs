use crate::clip::RootMotion;
use crate::codec::{Reader, Writer};

pub const MAGIC: &[u8; 8] = b"F3MIDX\0\0";
pub const FORMAT: u32 = 1;

/// The performer a clip was recorded on, where the library says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Performer {
    Unknown,
    Female,
    Male,
}

/// One clip of a motion library: its name, its file inside the pack, its root motion, category, performer, frame
/// rate, frame count, length in seconds, and the name map file for its skeleton.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub root_motion: RootMotion,
    pub category: String,
    pub performer: Performer,
    pub fps: f32,
    pub frames: u32,
    pub seconds: f32,
    pub map: String,
}

/// A motion library's index (F3MIDX): every clip with its category and length, so an app can list and filter
/// clips without opening them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Index {
    pub entries: Vec<Entry>,
}

impl Index {
    /// The categories in the order they first appear.
    pub fn categories(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.category.as_str()) {
                out.push(&e.category);
            }
        }
        out
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let cats = self.categories();
        let mut w = Writer::new(MAGIC, FORMAT);
        w.u16(u16::try_from(cats.len()).map_err(|_| "too many categories")?);
        for c in &cats {
            w.str(c)?;
        }
        w.u32(u32::try_from(self.entries.len()).map_err(|_| "too many clips")?);
        for e in &self.entries {
            w.str(&e.name)?;
            w.str(&e.path)?;
            w.str(&e.map)?;
            w.u8(e.root_motion.code());
            w.u16(cats.iter().position(|c| *c == e.category).unwrap_or(0) as u16);
            w.u8(match e.performer {
                Performer::Unknown => 0,
                Performer::Female => 1,
                Performer::Male => 2,
            });
            w.f32(e.fps);
            w.u32(e.frames);
            w.f32(e.seconds);
        }
        Ok(w.out)
    }

    pub fn from_bytes(data: &[u8]) -> Result<Index, String> {
        let (mut r, _) = Reader::open(data, MAGIC, FORMAT, "F3MIDX")?;
        let nc = r.u16()? as usize;
        let mut cats = Vec::with_capacity(nc);
        for _ in 0..nc {
            cats.push(r.str()?);
        }
        let n = r.u32()? as usize;
        let mut entries = Vec::with_capacity(n.min(1 << 16));
        for _ in 0..n {
            let name = r.str()?;
            let path = r.str()?;
            let map = r.str()?;
            let root_motion = RootMotion::from_code(r.u8()?).ok_or("unknown root motion")?;
            let category = cats.get(r.u16()? as usize).cloned().ok_or("a clip names a category outside the table")?;
            let performer = match r.u8()? {
                0 => Performer::Unknown,
                1 => Performer::Female,
                2 => Performer::Male,
                k => return Err(format!("unknown performer {k}")),
            };
            let fps = r.f32()?;
            let frames = r.u32()?;
            let seconds = r.f32()?;
            entries.push(Entry { name, path, root_motion, category, performer, fps, frames, seconds, map });
        }
        r.end()?;
        Ok(Index { entries })
    }
}
