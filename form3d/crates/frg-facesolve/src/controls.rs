use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const CONTROLS: &str = include_str!("../data/controls.json");
const POSES: &str = include_str!("../data/poses.json");
const CAPTURE: &str = include_str!("../data/capture.json");

/// A face control: our id, its group (brow, lids, gaze, cheek, nose, lips, mouth, chin, jaw), its side (`l` the
/// character's left, `r`, or `c` for the middle), and the MHR expression shapes it drives with their weights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub id: String,
    pub group: String,
    pub side: String,
    pub mhr: Vec<(String, f32)>,
}

#[derive(Debug, Deserialize)]
struct ControlFile {
    controls: Vec<Control>,
    opposed: Vec<(String, String)>,
    eye_channels: BTreeMap<String, Vec<(String, f32)>>,
}

#[derive(Debug, Deserialize)]
struct PoseFile {
    poses: BTreeMap<String, BTreeMap<String, f32>>,
}

#[derive(Debug, Deserialize)]
struct CaptureFile {
    schemes: BTreeMap<String, BTreeMap<String, Vec<(String, f32)>>>,
}

pub(crate) struct Tables {
    pub controls: Vec<Control>,
    pub opposed: Vec<(String, String)>,
    pub eye_channels: BTreeMap<String, Vec<(String, f32)>>,
    pub poses: BTreeMap<String, BTreeMap<String, f32>>,
    pub schemes: BTreeMap<String, BTreeMap<String, Vec<(String, f32)>>>,
}

pub(crate) fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let c: ControlFile = serde_json::from_str(CONTROLS).unwrap_or(ControlFile { controls: Vec::new(), opposed: Vec::new(), eye_channels: BTreeMap::new() });
        let p: PoseFile = serde_json::from_str(POSES).unwrap_or(PoseFile { poses: BTreeMap::new() });
        let s: CaptureFile = serde_json::from_str(CAPTURE).unwrap_or(CaptureFile { schemes: BTreeMap::new() });
        Tables { controls: c.controls, opposed: c.opposed, eye_channels: c.eye_channels, poses: p.poses, schemes: s.schemes }
    })
}

/// Every face control, in table order.
pub fn controls() -> &'static [Control] {
    &tables().controls
}

/// The opposed control pairs that net out before each control is clamped (jaw and mouth sideways, eye left and
/// right, corner up and down, nostril flare and narrow, cheek puff and hollow), for a rig on another expression basis.
pub fn opposed_controls() -> &'static [(String, String)] {
    &tables().opposed
}

/// The eye motion channels' control patterns (`{s}` stands for the side), for a rig on another expression basis.
pub fn eye_channel_controls() -> &'static BTreeMap<String, Vec<(String, f32)>> {
    &tables().eye_channels
}

/// The names of the built-in expression poses.
pub fn pose_names() -> Vec<&'static str> {
    tables().poses.keys().map(|k| k.as_str()).collect()
}

/// A built-in expression pose as control values.
pub fn pose(name: &str) -> Option<BTreeMap<String, f32>> {
    tables().poses.get(name).cloned()
}

/// The capture naming schemes the face rig reads (`arkit`, `facs`).
pub fn capture_schemes() -> Vec<&'static str> {
    tables().schemes.keys().map(|k| k.as_str()).collect()
}

/// The control id on the other side of the face: `_l` and `_r` swap, and so do `left` and `right` inside the id.
pub fn mirror_control(id: &str) -> String {
    let swapped = id.replace("left", "\u{1}").replace("right", "left").replace('\u{1}', "right");
    if let Some(stem) = swapped.strip_suffix("_l") {
        format!("{stem}_r")
    } else if let Some(stem) = swapped.strip_suffix("_r") {
        format!("{stem}_l")
    } else {
        swapped
    }
}

fn side_of(name: &str) -> Option<(&str, &str)> {
    for (suffix, side) in [("_L", "l"), ("_R", "r"), ("L", "l"), ("R", "r")] {
        if let Some(stem) = name.strip_suffix(suffix) {
            return Some((stem, side));
        }
    }
    for (prefix, side) in [("L", "l"), ("R", "r")] {
        if let Some(rest) = name.strip_prefix(prefix) {
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Some((rest, side));
            }
        }
    }
    None
}

/// Converts captured values in a naming scheme into face control values. Names the scheme does not know, or that
/// map to nothing the face rig has (such as a tongue), come back in the second list. A FACS unit takes a side as a
/// suffix or prefix (`AU12L`, `AU12_R`, `L12`) and then drives that side only. `mirror` swaps sides, for a capture
/// whose left and right are the image's rather than the face's.
pub fn from_capture(scheme: &str, values: &BTreeMap<String, f32>, mirror: bool) -> Result<(BTreeMap<String, f32>, Vec<String>), String> {
    let table = tables().schemes.get(scheme).ok_or_else(|| format!("no capture scheme {scheme} (known: {})", capture_schemes().join(", ")))?;
    let mut out: BTreeMap<String, f32> = BTreeMap::new();
    let mut unmapped = Vec::new();
    for (name, value) in values {
        if !value.is_finite() {
            continue;
        }
        let (terms, only) = match table.get(name) {
            Some(t) => (Some(t), None),
            None => match side_of(name) {
                Some((stem, side)) => {
                    let key = if stem.starts_with("AU") || scheme != "facs" { stem.to_string() } else { format!("AU{stem}") };
                    (table.get(&key), Some(side))
                }
                None => (None, None),
            },
        };
        let Some(terms) = terms.filter(|t| !t.is_empty()) else {
            unmapped.push(name.clone());
            continue;
        };
        for (control, w) in terms {
            if let Some(side) = only {
                if !control.ends_with(&format!("_{side}")) {
                    continue;
                }
            }
            let id = if mirror { mirror_control(control) } else { control.clone() };
            let slot = out.entry(id).or_default();
            *slot = (*slot + value * w).clamp(0.0, 1.0);
        }
    }
    Ok((out, unmapped))
}
