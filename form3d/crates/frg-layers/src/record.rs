use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::contour::Contour;
use crate::crease::Crease;
use crate::patch::{Breasts, Glutes};
use crate::proportions::Proportions;
use crate::relief::{ArmSection, BackSurface, FootProfile, ShinRelief};
use crate::stack::Layers;

pub const MAGIC: &[u8; 6] = b"F3LAYR";
pub const FORMAT: u16 = 1;
const HEADER: usize = 14;

/// A layer that serialises to bytes: `F3LAYR`, the format (u16), the record's tag (u8), a zero byte, the body's
/// length (u32), then the body as UTF-8 JSON. All integers little endian. Fields a reader does not know are
/// skipped and fields a record leaves out take their neutral defaults, so a newer record of the same format reads.
pub trait Record: Serialize + DeserializeOwned {
    const TAG: u8;
    const NAME: &'static str;

    fn check_record(&self) -> Result<(), String>;

    fn to_bytes(&self) -> Vec<u8> {
        let body = serde_json::to_vec(self).unwrap_or_default();
        let mut out = Vec::with_capacity(HEADER + body.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.push(Self::TAG);
        out.push(0);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let (tag, body) = header(bytes)?;
        if tag != Self::TAG {
            return Err(format!("the record holds {}, not {}", name(tag), Self::NAME));
        }
        let value: Self = serde_json::from_slice(body).map_err(|e| format!("{} record: {e}", Self::NAME))?;
        value.check_record()?;
        Ok(value)
    }
}

/// The tag and body of a record, after checking its magic, format and length.
pub fn header(bytes: &[u8]) -> Result<(u8, &[u8]), String> {
    if bytes.len() < HEADER || &bytes[..6] != MAGIC {
        return Err("not an F3LAYR record".into());
    }
    let format = u16::from_le_bytes([bytes[6], bytes[7]]);
    if format == 0 || format > FORMAT {
        return Err(format!("F3LAYR format {format} is not supported (this build reads format {FORMAT})"));
    }
    let length = u32::from_le_bytes(bytes[10..14].try_into().unwrap_or([0; 4])) as usize;
    let body = bytes.get(HEADER..HEADER.checked_add(length).ok_or("an F3LAYR record is too long")?).ok_or("an F3LAYR record ends early")?;
    Ok((bytes[8], body))
}

/// The name of a record tag.
pub fn name(tag: u8) -> &'static str {
    match tag {
        0 => Layers::NAME,
        1 => Proportions::NAME,
        2 => <Vec<Contour>>::NAME,
        3 => ArmSection::NAME,
        4 => ShinRelief::NAME,
        5 => BackSurface::NAME,
        6 => FootProfile::NAME,
        7 => Breasts::NAME,
        8 => Glutes::NAME,
        9 => Crease::NAME,
        _ => "an unknown record",
    }
}

macro_rules! record {
    ($t:ty, $tag:expr, $name:expr, |$x:ident| $check:expr) => {
        impl Record for $t {
            const TAG: u8 = $tag;
            const NAME: &'static str = $name;

            fn check_record(&self) -> Result<(), String> {
                let $x = self;
                $check
            }
        }
    };
}

record!(Layers, 0, "layers", |x| x.check());
record!(Proportions, 1, "proportions", |x| x.check());
record!(Vec<Contour>, 2, "contours", |x| x.iter().try_for_each(|c| c.check()));
record!(ArmSection, 3, "arm section", |x| x.check());
record!(ShinRelief, 4, "shin relief", |x| x.check());
record!(BackSurface, 5, "back surface", |x| x.check());
record!(FootProfile, 6, "foot profile", |x| x.check());
record!(Breasts, 7, "breasts", |x| x.check());
record!(Glutes, 8, "glutes", |x| x.check());
record!(Crease, 9, "crease clearance", |x| x.check());
