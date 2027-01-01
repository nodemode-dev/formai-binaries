use frg_groom::{Groom, Scalp};
use serde::{Deserialize, Serialize};

/// The hair mesh, or a bust where hair, skin and clothes are one mesh: positions in the head frame (metres),
/// triangles, and a colour per vertex (linear RGBA) when there is one.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub positions: &'a [[f32; 3]],
    pub triangles: &'a [[u32; 3]],
    pub colours: Option<&'a [[f32; 4]]>,
}

/// The parts of a head that grow hair of their own. Hair belongs to where it grows, not to where it hangs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Head,
    Moustache,
    Beard,
    Stubble,
    Brows,
}

impl Zone {
    pub const ALL: [Zone; 5] = [Zone::Head, Zone::Moustache, Zone::Beard, Zone::Stubble, Zone::Brows];

    /// The byte of this zone in `zones` and `Params::painted`.
    pub fn byte(self) -> u8 {
        self as u8 + 1
    }

    pub fn from_byte(b: u8) -> Option<Zone> {
        Zone::ALL.get(b.checked_sub(1)? as usize).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Zone::Head => "head",
            Zone::Moustache => "moustache",
            Zone::Beard => "beard",
            Zone::Stubble => "stubble",
            Zone::Brows => "brows",
        }
    }
}

/// How the groom is made: the strands asked for over every zone; the points a path is traced with before it is
/// resampled to a guide; how much each lock gathers (0 to 1); fine waviness (0 to 1); how much hair goes inside the
/// volume (0 on the outside only, 1 evenly); the zones to make (none: every zone found); a zone byte per source
/// vertex (0 not hair, 1 to 5 in `Zone` order, 255 no opinion); and the seed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub strands: usize,
    pub points: usize,
    pub clump: f32,
    pub frizz: f32,
    pub inner_fill: f32,
    pub zones: Vec<Zone>,
    pub painted: Option<Vec<u8>>,
    pub seed: u64,
}

impl Default for Params {
    fn default() -> Self {
        Params { strands: 30_000, points: 96, clump: 0.35, frizz: 0.15, inner_fill: 0.6, zones: Vec::new(), painted: None, seed: 1 }
    }
}

/// One zone's hair: its groom, the scalp its roots are bound to (the head's own for `Zone::Head`, the face's for the
/// rest: see `zone_scalp`) and the strands it grows at full detail.
#[derive(Debug, Clone)]
pub struct Part {
    pub zone: Zone,
    pub groom: Groom,
    pub scalp: Scalp,
    pub strands: usize,
}

/// How close the strands came to the mesh. `outline` is the overlap of the two silhouettes over their union, averaged
/// over twelve directions; `outline_mm` the gap between the two edges, 95th percentile; `direction` the middle angle
/// between strands and the mesh's flow (degrees); `skin` the strands that pass more than 1 mm into the skin and
/// `skin_before` the same before they were pushed out; `air` the share of strand length outside the hair; `mixed` the
/// share of strands that leave their own lock; `off_scalp` the roots that are not on the scalp.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Quality {
    pub outline: f32,
    pub outline_mm: f32,
    pub coverage: f32,
    pub direction: f32,
    pub skin: usize,
    pub skin_before: usize,
    pub air: f32,
    pub mixed: f32,
    pub off_scalp: usize,
}

/// The result: `groom` is the head hair (the first zone made when there is none), `parts` every zone with its own
/// scalp, `zones` the strands of each, `coverage` the share of the mesh's outside with a strand beside it, and short
/// plain notes on anything that was estimated.
#[derive(Debug, Clone)]
pub struct Regroomed {
    pub groom: Groom,
    pub zones: Vec<(Zone, usize)>,
    pub coverage: f32,
    pub notes: Vec<String>,
    pub parts: Vec<Part>,
    pub quality: Quality,
}
