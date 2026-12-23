use crate::codec::{Reader, Writer};

pub const MAGIC: &[u8; 8] = b"F3MAP\0\0\0";
pub const FORMAT: u32 = 1;

/// The slots a name map can fill, each an ordered chain of joints from the root end. `twist_l` and `twist_r` are a
/// forearm twist joint between the lower arm and the hand, for skeletons that have one.
pub const SLOTS: [&str; 35] = [
    "pelvis", "spine", "neck", "head", "jaw", "eye_l", "eye_r", "clavicle_l", "upperarm_l", "lowerarm_l", "twist_l", "hand_l", "thumb_l", "index_l", "middle_l", "ring_l", "pinky_l", "clavicle_r", "upperarm_r", "lowerarm_r",
    "twist_r", "hand_r", "thumb_r", "index_r", "middle_r", "ring_r", "pinky_r", "thigh_l", "shin_l", "foot_l", "toe_l", "thigh_r", "shin_r", "foot_r", "toe_r",
];

/// The slot whose first joint ends a slot's last segment, where both are mapped.
pub(crate) fn next_slot(slot: &str) -> Option<&'static str> {
    Some(match slot {
        "pelvis" => "spine",
        "spine" => "neck",
        "neck" => "head",
        "clavicle_l" => "upperarm_l",
        "clavicle_r" => "upperarm_r",
        "upperarm_l" => "lowerarm_l",
        "upperarm_r" => "lowerarm_r",
        "lowerarm_l" => "hand_l",
        "lowerarm_r" => "hand_r",
        "twist_l" => "hand_l",
        "twist_r" => "hand_r",
        "hand_l" => "middle_l",
        "hand_r" => "middle_r",
        "thigh_l" => "shin_l",
        "thigh_r" => "shin_r",
        "shin_l" => "foot_l",
        "shin_r" => "foot_r",
        "foot_l" => "toe_l",
        "foot_r" => "toe_r",
        _ => return None,
    })
}

/// A name map for one skeleton: each slot's joints by name, root end first. Maps are data: the Rocketbox map
/// ships in the form3d-motion pack, and the MHR and MPFB2 maps are built in.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NameMap {
    pub skeleton: String,
    pub slots: Vec<(String, Vec<String>)>,
}

const MHR: &[(&str, &[&str])] = &[
    ("pelvis", &["root"]),
    ("spine", &["c_spine0", "c_spine1", "c_spine2", "c_spine3"]),
    ("neck", &["c_neck"]),
    ("head", &["c_head"]),
    ("jaw", &["c_jaw"]),
    ("eye_l", &["l_eye"]),
    ("eye_r", &["r_eye"]),
    ("clavicle_l", &["l_clavicle"]),
    ("upperarm_l", &["l_uparm"]),
    ("lowerarm_l", &["l_lowarm"]),
    ("twist_l", &["l_wrist_twist"]),
    ("hand_l", &["l_wrist"]),
    ("thumb_l", &["l_thumb1", "l_thumb2", "l_thumb3"]),
    ("index_l", &["l_index1", "l_index2", "l_index3"]),
    ("middle_l", &["l_middle1", "l_middle2", "l_middle3"]),
    ("ring_l", &["l_ring1", "l_ring2", "l_ring3"]),
    ("pinky_l", &["l_pinky1", "l_pinky2", "l_pinky3"]),
    ("clavicle_r", &["r_clavicle"]),
    ("upperarm_r", &["r_uparm"]),
    ("lowerarm_r", &["r_lowarm"]),
    ("twist_r", &["r_wrist_twist"]),
    ("hand_r", &["r_wrist"]),
    ("thumb_r", &["r_thumb1", "r_thumb2", "r_thumb3"]),
    ("index_r", &["r_index1", "r_index2", "r_index3"]),
    ("middle_r", &["r_middle1", "r_middle2", "r_middle3"]),
    ("ring_r", &["r_ring1", "r_ring2", "r_ring3"]),
    ("pinky_r", &["r_pinky1", "r_pinky2", "r_pinky3"]),
    ("thigh_l", &["l_upleg"]),
    ("shin_l", &["l_lowleg"]),
    ("foot_l", &["l_foot"]),
    ("toe_l", &["l_ball"]),
    ("thigh_r", &["r_upleg"]),
    ("shin_r", &["r_lowleg"]),
    ("foot_r", &["r_foot"]),
    ("toe_r", &["r_ball"]),
];

const MPFB: &[(&str, &[&str])] = &[
    ("pelvis", &["pelvis"]),
    ("spine", &["spine_01", "spine_02", "spine_03"]),
    ("neck", &["neck_01"]),
    ("head", &["head"]),
    ("clavicle_l", &["clavicle_l"]),
    ("upperarm_l", &["upperarm_l"]),
    ("lowerarm_l", &["lowerarm_l"]),
    ("hand_l", &["hand_l"]),
    ("thumb_l", &["thumb_01_l", "thumb_02_l", "thumb_03_l"]),
    ("index_l", &["index_01_l", "index_02_l", "index_03_l"]),
    ("middle_l", &["middle_01_l", "middle_02_l", "middle_03_l"]),
    ("ring_l", &["ring_01_l", "ring_02_l", "ring_03_l"]),
    ("pinky_l", &["pinky_01_l", "pinky_02_l", "pinky_03_l"]),
    ("clavicle_r", &["clavicle_r"]),
    ("upperarm_r", &["upperarm_r"]),
    ("lowerarm_r", &["lowerarm_r"]),
    ("hand_r", &["hand_r"]),
    ("thumb_r", &["thumb_01_r", "thumb_02_r", "thumb_03_r"]),
    ("index_r", &["index_01_r", "index_02_r", "index_03_r"]),
    ("middle_r", &["middle_01_r", "middle_02_r", "middle_03_r"]),
    ("ring_r", &["ring_01_r", "ring_02_r", "ring_03_r"]),
    ("pinky_r", &["pinky_01_r", "pinky_02_r", "pinky_03_r"]),
    ("thigh_l", &["thigh_l"]),
    ("shin_l", &["calf_l"]),
    ("foot_l", &["foot_l"]),
    ("toe_l", &["ball_l"]),
    ("thigh_r", &["thigh_r"]),
    ("shin_r", &["calf_r"]),
    ("foot_r", &["foot_r"]),
    ("toe_r", &["ball_r"]),
];

/// frg-rig's humanoid with five fingers and three spine joints, the skeleton of the form3d-basemeshes bodies.
const HUMANOID: &[(&str, &[&str])] = &[
    ("pelvis", &["hips"]),
    ("spine", &["spine", "chest", "upperChest"]),
    ("neck", &["neck"]),
    ("head", &["head"]),
    ("jaw", &["jaw"]),
    ("eye_l", &["leftEye"]),
    ("eye_r", &["rightEye"]),
    ("clavicle_l", &["leftShoulder"]),
    ("upperarm_l", &["leftUpperArm"]),
    ("lowerarm_l", &["leftLowerArm"]),
    ("hand_l", &["leftHand"]),
    ("thumb_l", &["leftThumbMetacarpal", "leftThumbProximal", "leftThumbDistal"]),
    ("index_l", &["leftIndexProximal", "leftIndexIntermediate", "leftIndexDistal"]),
    ("middle_l", &["leftMiddleProximal", "leftMiddleIntermediate", "leftMiddleDistal"]),
    ("ring_l", &["leftRingProximal", "leftRingIntermediate", "leftRingDistal"]),
    ("pinky_l", &["leftLittleProximal", "leftLittleIntermediate", "leftLittleDistal"]),
    ("clavicle_r", &["rightShoulder"]),
    ("upperarm_r", &["rightUpperArm"]),
    ("lowerarm_r", &["rightLowerArm"]),
    ("hand_r", &["rightHand"]),
    ("thumb_r", &["rightThumbMetacarpal", "rightThumbProximal", "rightThumbDistal"]),
    ("index_r", &["rightIndexProximal", "rightIndexIntermediate", "rightIndexDistal"]),
    ("middle_r", &["rightMiddleProximal", "rightMiddleIntermediate", "rightMiddleDistal"]),
    ("ring_r", &["rightRingProximal", "rightRingIntermediate", "rightRingDistal"]),
    ("pinky_r", &["rightLittleProximal", "rightLittleIntermediate", "rightLittleDistal"]),
    ("thigh_l", &["leftUpperLeg"]),
    ("shin_l", &["leftLowerLeg"]),
    ("foot_l", &["leftFoot"]),
    ("toe_l", &["leftToes"]),
    ("thigh_r", &["rightUpperLeg"]),
    ("shin_r", &["rightLowerLeg"]),
    ("foot_r", &["rightFoot"]),
    ("toe_r", &["rightToes"]),
];

fn table(name: &str, rows: &[(&str, &[&str])]) -> NameMap {
    NameMap { skeleton: name.to_string(), slots: rows.iter().map(|(s, j)| (s.to_string(), j.iter().map(|x| x.to_string()).collect())).collect() }
}

impl NameMap {
    /// The built-in map of a form3d body base (`mhr`, `mpfb` or one of `frg_pose::BASE_MESHES`), by the base name a
    /// `frg_pose::Skeleton` carries.
    pub fn builtin(base: &str) -> Option<NameMap> {
        match base {
            "mhr" => Some(table("mhr", MHR)),
            "mpfb" => Some(table("mpfb", MPFB)),
            base if frg_pose::BASE_MESHES.contains(&base) => Some(table(base, HUMANOID)),
            _ => None,
        }
    }

    /// A slot's joint names, if mapped.
    pub fn get(&self, slot: &str) -> Option<&[String]> {
        self.slots.iter().find(|(s, _)| s == slot).map(|(_, j)| j.as_slice()).filter(|j| !j.is_empty())
    }

    /// The map as F3MAP bytes (format 1): the skeleton's name, then each slot with its joint names.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let mut w = Writer::new(MAGIC, FORMAT);
        w.str(&self.skeleton)?;
        w.u16(u16::try_from(self.slots.len()).map_err(|_| "too many slots")?);
        for (slot, joints) in &self.slots {
            w.str(slot)?;
            w.u16(u16::try_from(joints.len()).map_err(|_| "too many joints in a slot")?);
            for j in joints {
                w.str(j)?;
            }
        }
        Ok(w.out)
    }

    /// Reads F3MAP bytes. A slot this build does not know is refused, so a map cannot silently miss a joint.
    pub fn from_bytes(data: &[u8]) -> Result<NameMap, String> {
        let (mut r, _) = Reader::open(data, MAGIC, FORMAT, "F3MAP")?;
        let skeleton = r.str()?;
        let n = r.u16()? as usize;
        let mut slots = Vec::with_capacity(n);
        for _ in 0..n {
            let slot = r.str()?;
            if !SLOTS.contains(&slot.as_str()) {
                return Err(format!("the name map names an unknown slot {slot}"));
            }
            let k = r.u16()? as usize;
            let mut joints = Vec::with_capacity(k);
            for _ in 0..k {
                joints.push(r.str()?);
            }
            slots.push((slot, joints));
        }
        r.end()?;
        Ok(NameMap { skeleton, slots })
    }
}
