use serde::{Deserialize, Serialize};

use crate::brow::BrowStyle;
use crate::edit::Edit;
use crate::groom::{Curl, Groom, Guide, Tint};
use crate::lash::LashStyle;
use crate::recipe::Recipe;
use crate::scalp::Binding;
use crate::SAMPLES;

/// The first eight bytes of every `.fgroom` file.
pub const MAGIC: &[u8; 8] = b"FGROOM\0\0";
/// The `.fgroom` format this crate reads and writes.
pub const FORMAT: u32 = 1;
const GUIDE_WORDS: usize = 4 + 1 + 10 + 16 + SAMPLES * 3;

/// What a `.fgroom` file carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Hair,
    Brow,
    Lash,
}

/// A `.fgroom` file: a hairstyle recipe and its edits, a brow or lash style, and optionally a solved groom (its
/// guides in the binary `GUID` section). Layout, little-endian: `FGROOM\0\0`, the format (u32), the section count
/// (u32), a table of (tag, offset, length) as 4 bytes and two u32, then the sections, each 4-byte aligned:
/// `META` (UTF-8 JSON, required: `{"format": 1, "file": <this struct without the guides>, "guides": <count>}`) and `GUID` (u32 guide count, u32 stations per guide, then per guide the root
/// triangle as u32, its three barycentric weights, the lock as u32, hold, end, pin, the curl's four values,
/// thickness, gather, stagger, four tints of colour and weight, and the stations, all f32).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GroomFile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub recipe: Option<Recipe>,
    #[serde(default)]
    pub brow: Option<BrowStyle>,
    #[serde(default)]
    pub lash: Option<LashStyle>,
    #[serde(default)]
    pub edits: Vec<Edit>,
    #[serde(default)]
    pub groom: Option<Groom>,
}

#[derive(Serialize, Deserialize)]
struct Meta {
    format: u32,
    file: GroomFile,
    #[serde(default)]
    guides: usize,
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| format!("the file ends at byte {at}"))
}

impl GroomFile {
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let mut meta_file = self.clone();
        let guides = meta_file.groom.as_mut().map(|g| std::mem::take(&mut g.guides)).unwrap_or_default();
        let meta = serde_json::to_vec(&Meta { format: FORMAT, file: meta_file, guides: guides.len() }).map_err(|e| e.to_string())?;
        let mut sections: Vec<([u8; 4], Vec<u8>)> = vec![(*b"META", meta)];
        if !guides.is_empty() {
            let mut g = Vec::with_capacity(8 + guides.len() * GUIDE_WORDS * 4);
            g.extend_from_slice(&(guides.len() as u32).to_le_bytes());
            g.extend_from_slice(&(SAMPLES as u32).to_le_bytes());
            for gd in &guides {
                if gd.points.len() != SAMPLES {
                    return Err(format!("a guide has {} stations, not {SAMPLES}", gd.points.len()));
                }
                let mut f = |x: f32| g.extend_from_slice(&x.to_le_bytes());
                f(f32::from_bits(gd.root.triangle));
                gd.root.bary.iter().for_each(|x| f(*x));
                f(f32::from_bits(gd.lock));
                for x in [gd.hold, gd.end, gd.pin, gd.curl.radius, gd.curl.frequency, gd.curl.phase, gd.curl.ramp, gd.thickness, gd.gather, gd.stagger] {
                    f(x);
                }
                for t in &gd.tint {
                    t.colour.iter().for_each(|x| f(*x));
                    f(t.weight);
                }
                gd.points.iter().flatten().for_each(|x| f(*x));
            }
            sections.push((*b"GUID", g));
        }
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.extend_from_slice(&(sections.len() as u32).to_le_bytes());
        let mut offset = out.len() + 12 * sections.len();
        let mut table = Vec::new();
        for (tag, data) in &sections {
            offset = offset.div_ceil(4) * 4;
            table.extend_from_slice(tag);
            table.extend_from_slice(&(offset as u32).to_le_bytes());
            table.extend_from_slice(&(data.len() as u32).to_le_bytes());
            offset += data.len();
        }
        out.extend_from_slice(&table);
        for (_, data) in &sections {
            while out.len() % 4 != 0 {
                out.push(0);
            }
            out.extend_from_slice(data);
        }
        while out.len() % 4 != 0 {
            out.push(0);
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<GroomFile, String> {
        if bytes.len() < 16 || &bytes[0..8] != MAGIC {
            return Err("not a .fgroom file".into());
        }
        let format = u32_at(bytes, 8)?;
        if format != FORMAT {
            return Err(format!(".fgroom format {format}; this reader knows format {FORMAT}"));
        }
        let count = u32_at(bytes, 12)? as usize;
        if count > 64 {
            return Err(format!("{count} sections is not plausible"));
        }
        let mut meta: Option<&[u8]> = None;
        let mut guid: Option<&[u8]> = None;
        for k in 0..count {
            let at = 16 + 12 * k;
            let tag = bytes.get(at..at + 4).ok_or("the section table is cut short")?;
            let (off, len) = (u32_at(bytes, at + 4)? as usize, u32_at(bytes, at + 8)? as usize);
            let data = bytes.get(off..off.checked_add(len).ok_or("a section is out of range")?).ok_or_else(|| format!("section {} is out of range", String::from_utf8_lossy(tag)))?;
            match tag {
                b"META" => meta = Some(data),
                b"GUID" => guid = Some(data),
                _ => {}
            }
        }
        let meta: Meta = serde_json::from_slice(meta.ok_or("the file has no META section")?).map_err(|e| format!("META: {e}"))?;
        let mut file = meta.file;
        if let Some(g) = guid {
            let n = u32_at(g, 0)? as usize;
            let samples = u32_at(g, 4)? as usize;
            if samples != SAMPLES {
                return Err(format!("guides of {samples} stations; this reader takes {SAMPLES}"));
            }
            if g.len() != 8 + n * GUIDE_WORDS * 4 {
                return Err(format!("GUID holds {} bytes for {n} guides", g.len()));
            }
            let groom = file.groom.get_or_insert_with(|| Groom::new(&file.name));
            groom.guides.clear();
            for i in 0..n {
                let base = 8 + i * GUIDE_WORDS * 4;
                let word = |k: usize| u32::from_le_bytes([g[base + 4 * k], g[base + 4 * k + 1], g[base + 4 * k + 2], g[base + 4 * k + 3]]);
                let f = |k: usize| f32::from_bits(word(k));
                let tint = |k: usize| Tint { colour: [f(k), f(k + 1), f(k + 2)], weight: f(k + 3) };
                let points: Vec<[f32; 3]> = (0..SAMPLES).map(|s| [f(31 + 3 * s), f(32 + 3 * s), f(33 + 3 * s)]).collect();
                groom.guides.push(Guide {
                    root: Binding { triangle: word(0), bary: [f(1), f(2), f(3)] },
                    lock: word(4),
                    hold: f(5),
                    end: f(6),
                    pin: f(7),
                    curl: Curl { radius: f(8), frequency: f(9), phase: f(10), ramp: f(11) },
                    thickness: f(12),
                    gather: f(13),
                    stagger: f(14),
                    tint: [tint(15), tint(19), tint(23), tint(27)],
                    points,
                });
            }
            if meta.guides != n {
                return Err(format!("META names {} guides, GUID holds {n}", meta.guides));
            }
        }
        if let Some(g) = &file.groom {
            g.check()?;
        }
        Ok(file)
    }
}
