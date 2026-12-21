use glam::Vec3;

use crate::archive::{list, Archive, Reader, Result, Writer};
use crate::layers::{Behavior, Definition, Descriptor, DescriptorExt, Mesh, Vectors};

/// The warning an app shows, in a pop-out the user accepts, before every MetaHuman import and every DNA export
/// (PLAN_full_scope.md 4.4, the owner's decision 6).
pub const WARNING: &str = "You are importing files made with Epic Games' MetaHuman. Their use is governed by Epic's licence, not ours. You are responsible for having the right to use them, and for anything you make or share with them. Nothing from these files is included in or sent by this app.";

/// The same warning for a DNA export (since 0.15.0): the plan's text with "importing files made with" read as
/// "exporting to files made with", so the pop-out says what the user is doing.
pub const EXPORT_WARNING: &str = "You are exporting to files made with Epic Games' MetaHuman. Their use is governed by Epic's licence, not ours. You are responsible for having the right to use them, and for anything you make or share with them. Nothing from these files is included in or sent by this app.";

/// Proof that the user accepted `WARNING` (an import) or `EXPORT_WARNING` (an export) for one operation. It is made
/// only from the exact warning text the app showed, it is used up by the read or write it allows, and it cannot be
/// copied, so every operation needs the user's acceptance again.
#[derive(Debug)]
pub struct Accepted {
    _private: (),
}

impl Accepted {
    /// The warning text an app shows before an import (`export` false) or an export (`export` true).
    pub fn warning(export: bool) -> &'static str {
        if export {
            EXPORT_WARNING
        } else {
            WARNING
        }
    }

    /// The user accepted the pop-out that showed `shown`; refused unless it is `WARNING` or `EXPORT_WARNING` word
    /// for word.
    pub fn from_warning(shown: &str) -> Result<Accepted> {
        if shown == WARNING || shown == EXPORT_WARNING {
            Ok(Accepted { _private: () })
        } else {
            Err("the warning shown is not the MetaHuman warning; nothing is read or written".into())
        }
    }
}

const fn sid(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

const DESC: u32 = sid(b"desc");
const DEFN: u32 = sid(b"defn");
const BHVR: u32 = sid(b"bhvr");
const GEOM: u32 = sid(b"geom");
const DSCE: u32 = sid(b"dsce");
const CORE: u32 = 0x0001_0001;
const EXT: u32 = 0x0001_0000;
const AVAILABLE: [(&[u8; 4], u16); 6] = [(b"mlbh", 3), (b"rbfb", 4), (b"rbfe", 5), (b"jbmd", 4), (b"twsw", 4), (b"mlbe", 6)];

/// A layer this reader keeps as it found it (machine-learned behaviour, RBF, joint behaviour metadata, twist and
/// swing, or one it does not know): its four-letter id, its layer version and its bytes, written back unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct RawLayer {
    pub id: u32,
    pub version: u32,
    pub bytes: Vec<u8>,
}

impl RawLayer {
    pub fn name(&self) -> String {
        String::from_utf8_lossy(&self.id.to_be_bytes()).into_owned()
    }
}

/// A DNA file of generation 2 (file versions 2.1 to 2.8 read, 2.2 to 2.8 written): the descriptor, its
/// extension, the definition, the behaviour and the geometry decoded, every other layer kept as bytes, and the
/// order the file listed its layers in, so a file read and written at its own version comes back the same.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dna {
    pub generation: u16,
    pub version: u16,
    pub descriptor: Descriptor,
    pub descriptor_ext: Option<DescriptorExt>,
    pub definition: Definition,
    pub behavior: Behavior,
    pub meshes: Vec<Mesh>,
    pub layers: Vec<RawLayer>,
    pub order: Vec<(u32, u32)>,
}

fn behavior_body<A: Archive + ?Sized>(a: &mut A, b: &mut Behavior) -> Result<()> {
    b.controls.serialize(a)?;
    b.joints.serialize(a)?;
    b.blend_shape_channels.serialize(a)?;
    b.animated_maps.serialize(a)
}

fn read_meshes(r: &mut Reader, sized: bool) -> Result<Vec<Mesh>> {
    let mut meshes: Vec<Mesh> = Vec::new();
    let mut n = 0usize;
    r.count(&mut n, 8)?;
    for _ in 0..n {
        let mut mark = 0u32;
        r.u32(&mut mark)?;
        let base = r.pos;
        let mut m = Mesh::default();
        m.serialize_body(r)?;
        let end = if sized { base + mark as usize } else { mark as usize };
        if end < r.pos {
            return Err("a DNA mesh is longer than its recorded size".into());
        }
        r.seek(end)?;
        meshes.push(m);
    }
    Ok(meshes)
}

impl Dna {
    /// Reads a DNA file the user chose, after they accepted the warning for this import.
    pub fn from_bytes(bytes: &[u8], accepted: Accepted) -> Result<Dna> {
        let _ = accepted;
        Dna::read(bytes)
    }

    fn read(bytes: &[u8]) -> Result<Dna> {
        let mut r = Reader::new(bytes);
        if r.take(3)? != b"DNA" {
            return Err("not a DNA file (no DNA signature)".into());
        }
        let mut dna = Dna::default();
        r.u16(&mut dna.generation)?;
        r.u16(&mut dna.version)?;
        if dna.generation != 2 || !(1..=8).contains(&dna.version) {
            return Err(format!("DNA {}.{} is not a version this reader knows (2.1 to 2.8)", dna.generation, dna.version));
        }
        if dna.version == 1 {
            let mut at = [0u32; 8];
            for o in &mut at {
                r.u32(o)?;
            }
            r.seek(at[0] as usize)?;
            dna.descriptor.serialize(&mut r)?;
            r.seek(at[1] as usize)?;
            dna.definition.serialize(&mut r)?;
            r.seek(at[3] as usize)?;
            dna.behavior.controls.serialize(&mut r)?;
            r.seek(at[4] as usize)?;
            dna.behavior.joints.serialize(&mut r)?;
            r.seek(at[5] as usize)?;
            dna.behavior.blend_shape_channels.serialize(&mut r)?;
            r.seek(at[6] as usize)?;
            dna.behavior.animated_maps.serialize(&mut r)?;
            r.seek(at[7] as usize)?;
            dna.meshes = read_meshes(&mut r, false)?;
            dna.order = vec![(DESC, CORE), (DEFN, CORE), (BHVR, CORE), (GEOM, CORE)];
            return Ok(dna);
        }
        let mut entries: Vec<[u32; 4]> = Vec::new();
        list(&mut r, &mut entries, 16, |a, e| {
            for v in e.iter_mut() {
                a.u32(v)?;
            }
            Ok(())
        })?;
        for [id, version, offset, size] in entries {
            let (start, end) = (offset as usize, offset as usize + size as usize);
            if end > bytes.len() {
                return Err(format!("DNA layer {} runs past the end of the file", String::from_utf8_lossy(&id.to_be_bytes())));
            }
            r.seek(start)?;
            match (id, version) {
                (DESC, CORE) => dna.descriptor.serialize(&mut r)?,
                (DEFN, CORE) => dna.definition.serialize(&mut r)?,
                (BHVR, CORE) => behavior_body(&mut r, &mut dna.behavior)?,
                (GEOM, CORE) => dna.meshes = read_meshes(&mut r, true)?,
                (DSCE, EXT) => {
                    let mut ext = DescriptorExt::default();
                    ext.serialize(&mut r, dna.version >= 8)?;
                    dna.descriptor_ext = Some(ext);
                }
                _ => dna.layers.push(RawLayer { id, version, bytes: bytes[start..end].to_vec() }),
            }
            if r.pos > end && matches!(id, DESC | DEFN | BHVR | GEOM | DSCE) {
                return Err(format!("DNA layer {} is longer than its recorded size", String::from_utf8_lossy(&id.to_be_bytes())));
            }
            dna.order.push((id, version));
        }
        Ok(dna)
    }

    /// Writes the DNA at file version 2.`version` (2 to 8), after the user accepted the warning for this export.
    /// Layers a version does not have are left out; the core layers and, from 2.7, the descriptor extension are
    /// always written; kept layers go back unchanged, in the order the file had them.
    pub fn to_bytes(&self, version: u16, accepted: Accepted) -> Result<Vec<u8>> {
        let _ = accepted;
        self.write(version)
    }

    fn write(&self, version: u16) -> Result<Vec<u8>> {
        if !(2..=8).contains(&version) {
            return Err(format!("DNA 2.{version} cannot be written (2.2 to 2.8)"));
        }
        let available = |id: u32| -> bool {
            match id {
                DSCE => version >= 7,
                DESC | DEFN | BHVR | GEOM => true,
                other => AVAILABLE.iter().find(|(n, _)| sid(n) == other).is_none_or(|(_, v)| version >= *v),
            }
        };
        let mut order: Vec<(u32, u32)> = self.order.iter().copied().filter(|(id, _)| available(*id)).collect();
        for need in [(DESC, CORE), (DEFN, CORE), (BHVR, CORE), (GEOM, CORE)] {
            if !order.contains(&need) {
                order.push(need);
            }
        }
        if version >= 7 && !order.contains(&(DSCE, EXT)) {
            order.push((DSCE, EXT));
        }
        let mut w = Writer::default();
        w.bytes.extend_from_slice(b"DNA");
        let (mut generation, mut minor) = (2u16, version);
        w.u16(&mut generation)?;
        w.u16(&mut minor)?;
        let mut count = order.len();
        w.count(&mut count, 16)?;
        let table = w.position();
        for (id, v) in &order {
            let (mut id, mut v) = (*id, *v);
            w.u32(&mut id)?;
            w.u32(&mut v)?;
            w.u32(&mut 0)?;
            w.u32(&mut 0)?;
        }
        let mut copy = self.clone();
        for (k, (id, v)) in order.iter().enumerate() {
            let start = w.position();
            match (*id, *v) {
                (DESC, CORE) => copy.descriptor.serialize(&mut w)?,
                (DEFN, CORE) => copy.definition.serialize(&mut w)?,
                (BHVR, CORE) => behavior_body(&mut w, &mut copy.behavior)?,
                (GEOM, CORE) => {
                    let mut n = copy.meshes.len();
                    w.count(&mut n, 8)?;
                    for m in &mut copy.meshes {
                        let mark = w.position();
                        w.u32(&mut 0)?;
                        let base = w.position();
                        m.serialize_body(&mut w)?;
                        let size = u32::try_from(w.position() - base).map_err(|_| "a mesh is too large for DNA")?;
                        w.patch_u32(mark, size);
                    }
                }
                (DSCE, EXT) => copy.descriptor_ext.get_or_insert_with(DescriptorExt::default).serialize(&mut w, version >= 8)?,
                _ => {
                    let raw = self.layers.iter().find(|l| l.id == *id && l.version == *v).ok_or("a kept layer is missing its bytes")?;
                    w.bytes.extend_from_slice(&raw.bytes);
                }
            }
            let end = w.position();
            let at = table + 16 * k;
            w.patch_u32(at + 8, u32::try_from(start).map_err(|_| "the DNA file is too large")?);
            w.patch_u32(at + 12, u32::try_from(end - start).map_err(|_| "a DNA layer is too large")?);
        }
        Ok(w.bytes)
    }
}

/// How the DNA's own axes and units map onto the form3d body frame (metres, x to the subject's left, y up, z to
/// the front). The DNA names each of its axes by direction as seen from in front of the character: right is the
/// viewer's right, which is the character's left, our plus x.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub axes: [Vec3; 3],
    pub metres_per_unit: f32,
}

fn direction(code: u16) -> Result<Vec3> {
    Ok(match code {
        0 => Vec3::NEG_X,
        1 => Vec3::X,
        2 => Vec3::Y,
        3 => Vec3::NEG_Y,
        4 => Vec3::Z,
        5 => Vec3::NEG_Z,
        other => return Err(format!("DNA axis direction {other} is unknown")),
    })
}

impl Frame {
    pub fn to_ours(&self, p: [f32; 3]) -> [f32; 3] {
        ((self.axes[0] * p[0] + self.axes[1] * p[1] + self.axes[2] * p[2]) * self.metres_per_unit).to_array()
    }

    pub fn from_ours(&self, q: [f32; 3]) -> [f32; 3] {
        let v = Vec3::from(q) / self.metres_per_unit;
        [v.dot(self.axes[0]), v.dot(self.axes[1]), v.dot(self.axes[2])]
    }
}

impl Dna {
    /// The DNA's frame, from its descriptor (coordinate system and translation unit).
    pub fn frame(&self) -> Result<Frame> {
        let axes = [direction(self.descriptor.coordinate_system[0])?, direction(self.descriptor.coordinate_system[1])?, direction(self.descriptor.coordinate_system[2])?];
        if axes[0].cross(axes[1]).abs() != axes[2].abs() {
            return Err("the DNA coordinate system does not name three different axes".into());
        }
        let metres_per_unit = match self.descriptor.translation_unit {
            0 => 0.01,
            1 => 1.0,
            other => return Err(format!("DNA translation unit {other} is unknown")),
        };
        Ok(Frame { axes, metres_per_unit })
    }

    fn mesh(&self, mesh: usize) -> Result<&Mesh> {
        self.meshes.get(mesh).ok_or_else(|| format!("the DNA has no mesh {mesh}"))
    }

    /// A mesh's neutral positions in the form3d body frame.
    pub fn mesh_positions(&self, mesh: usize) -> Result<Vec<[f32; 3]>> {
        let f = self.frame()?;
        Ok(self.mesh(mesh)?.positions.points().into_iter().map(|p| f.to_ours(p)).collect())
    }

    /// A mesh's faces as triangles of position indices (each face fanned from its first corner), wound counter
    /// clockwise seen from outside in the form3d frame.
    pub fn mesh_triangles(&self, mesh: usize) -> Result<Vec<[u32; 3]>> {
        let m = self.mesh(mesh)?;
        let f = self.frame()?;
        let mirrored = f.axes[0].cross(f.axes[1]).dot(f.axes[2]) < 0.0;
        let clockwise = self.descriptor_ext.as_ref().is_some_and(|e| e.face_winding == 1);
        let mut out = Vec::new();
        for face in &m.faces {
            let corner = |k: usize| -> Result<u32> {
                let layout = *face.get(k).ok_or("a face is too short")? as usize;
                m.layout_positions.get(layout).copied().ok_or_else(|| "a face points past the layouts".to_string())
            };
            for k in 1..face.len().saturating_sub(1) {
                let (a, b, c) = (corner(0)?, corner(k)?, corner(k + 1)?);
                out.push(if clockwise != mirrored { [a, c, b] } else { [a, b, c] });
            }
        }
        Ok(out)
    }

    /// Replaces a mesh's neutral positions with positions in the form3d frame (one per position, same count).
    pub fn set_mesh_positions(&mut self, mesh: usize, positions: &[[f32; 3]]) -> Result<()> {
        let f = self.frame()?;
        let m = self.meshes.get_mut(mesh).ok_or_else(|| format!("the DNA has no mesh {mesh}"))?;
        if positions.len() != m.positions.len() {
            return Err(format!("mesh {mesh} has {} positions, {} were given", m.positions.len(), positions.len()));
        }
        m.positions = Vectors::from_points(&positions.iter().map(|q| f.from_ours(*q)).collect::<Vec<_>>());
        Ok(())
    }

    /// The neutral joint translations (each relative to its parent) in the form3d frame.
    pub fn joint_translations(&self) -> Result<Vec<[f32; 3]>> {
        let f = self.frame()?;
        Ok(self.definition.neutral_joint_translations.points().into_iter().map(|p| f.to_ours(p)).collect())
    }

    /// Replaces the neutral joint translations with ones in the form3d frame (one per joint, same count).
    pub fn set_joint_translations(&mut self, translations: &[[f32; 3]]) -> Result<()> {
        let f = self.frame()?;
        if translations.len() != self.definition.neutral_joint_translations.len() {
            return Err(format!("the DNA has {} joints, {} translations were given", self.definition.neutral_joint_translations.len(), translations.len()));
        }
        self.definition.neutral_joint_translations = Vectors::from_points(&translations.iter().map(|q| f.from_ours(*q)).collect::<Vec<_>>());
        Ok(())
    }

    /// The index of a mesh or joint by name.
    pub fn mesh_index(&self, name: &str) -> Option<usize> {
        self.definition.mesh_names.iter().position(|n| n == name)
    }

    pub fn joint_index(&self, name: &str) -> Option<usize> {
        self.definition.joint_names.iter().position(|n| n == name)
    }
}

/// Exports a neutral identity into a DNA template the user supplied: reads the template, replaces the positions of
/// `mesh` (form3d frame, same count) and, when given, the neutral joint translations, and writes it back at the
/// template's own version (2.2 for a 2.1 template). One acceptance of the warning covers the whole export.
pub fn export_neutral(template: &[u8], accepted: Accepted, mesh: usize, positions: &[[f32; 3]], joints: Option<&[[f32; 3]]>) -> Result<Vec<u8>> {
    let _ = accepted;
    let mut dna = Dna::read(template)?;
    dna.set_mesh_positions(mesh, positions)?;
    if let Some(j) = joints {
        dna.set_joint_translations(j)?;
    }
    dna.write(dna.version.max(2))
}
