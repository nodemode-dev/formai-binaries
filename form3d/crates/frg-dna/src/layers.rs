use crate::archive::{f32s, list, string, strings, u16s, u32s, Archive, Result};

/// Three parallel float lists (x, y and z), the format's layout for positions, normals, joint values and deltas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vectors {
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    pub zs: Vec<f32>,
}

impl Vectors {
    pub fn len(&self) -> usize {
        self.xs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.xs.is_empty()
    }

    pub fn get(&self, k: usize) -> Option<[f32; 3]> {
        Some([*self.xs.get(k)?, *self.ys.get(k)?, *self.zs.get(k)?])
    }

    pub fn from_points(points: &[[f32; 3]]) -> Vectors {
        Vectors { xs: points.iter().map(|p| p[0]).collect(), ys: points.iter().map(|p| p[1]).collect(), zs: points.iter().map(|p| p[2]).collect() }
    }

    pub fn points(&self) -> Vec<[f32; 3]> {
        (0..self.len()).filter_map(|k| self.get(k)).collect()
    }

    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        f32s(a, &mut self.xs)?;
        f32s(a, &mut self.ys)?;
        f32s(a, &mut self.zs)?;
        if self.ys.len() != self.xs.len() || self.zs.len() != self.xs.len() {
            return Err("a DNA vector list has x, y and z of different lengths".into());
        }
        Ok(())
    }
}

/// The descriptor layer: name, archetype, gender and age codes, metadata pairs, translation unit (0 centimetres,
/// 1 metres), rotation unit (0 degrees, 1 radians), the coordinate system (the direction of x, y and z: 0 left,
/// 1 right, 2 up, 3 down, 4 front, 5 back), the LOD count and highest LOD, complexity and database name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Descriptor {
    pub name: String,
    pub archetype: u16,
    pub gender: u16,
    pub age: u16,
    pub metadata: Vec<(String, String)>,
    pub translation_unit: u16,
    pub rotation_unit: u16,
    pub coordinate_system: [u16; 3],
    pub lod_count: u16,
    pub max_lod: u16,
    pub complexity: String,
    pub db_name: String,
}

impl Descriptor {
    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        string(a, &mut self.name)?;
        a.u16(&mut self.archetype)?;
        a.u16(&mut self.gender)?;
        a.u16(&mut self.age)?;
        list(a, &mut self.metadata, 8, |a, (k, v)| {
            string(a, k)?;
            string(a, v)
        })?;
        a.u16(&mut self.translation_unit)?;
        a.u16(&mut self.rotation_unit)?;
        for axis in &mut self.coordinate_system {
            a.u16(axis)?;
        }
        a.u16(&mut self.lod_count)?;
        a.u16(&mut self.max_lod)?;
        string(a, &mut self.complexity)?;
        string(a, &mut self.db_name)
    }
}

/// The descriptor extension (from file version 2.7): rotation order (0 xyz, 1 xzy, 2 yxz, 3 yzx, 4 zxy, 5 zyx),
/// the rotation sign per axis (1 positive, -1 negative, stored as u32), and from 2.8 the face winding (0 counter
/// clockwise, 1 clockwise).
#[derive(Debug, Clone, PartialEq)]
pub struct DescriptorExt {
    pub rotation_sequence: u32,
    pub rotation_sign: [u32; 3],
    pub face_winding: u8,
}

impl Default for DescriptorExt {
    fn default() -> DescriptorExt {
        DescriptorExt { rotation_sequence: 0, rotation_sign: [1, 1, 1], face_winding: 0 }
    }
}

impl DescriptorExt {
    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A, winding: bool) -> Result<()> {
        a.u32(&mut self.rotation_sequence)?;
        for s in &mut self.rotation_sign {
            a.u32(s)?;
        }
        if winding {
            a.u8(&mut self.face_winding)?;
        }
        Ok(())
    }
}

/// Which rows belong to each LOD: per LOD an index into `indices`, and the index lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LodMapping {
    pub lods: Vec<u16>,
    pub indices: Vec<Vec<u16>>,
}

impl LodMapping {
    fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        u16s(a, &mut self.lods)?;
        list(a, &mut self.indices, 4, |a, v| u16s(a, v))
    }
}

/// The definition layer: LOD mappings, control, joint, blend shape channel, animated map and mesh names, the mesh
/// to blend shape channel mapping, the joint hierarchy (each joint's parent), and the neutral joint translations and
/// rotations.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Definition {
    pub lod_joint_mapping: LodMapping,
    pub lod_blend_shape_mapping: LodMapping,
    pub lod_animated_map_mapping: LodMapping,
    pub lod_mesh_mapping: LodMapping,
    pub gui_control_names: Vec<String>,
    pub raw_control_names: Vec<String>,
    pub joint_names: Vec<String>,
    pub blend_shape_channel_names: Vec<String>,
    pub animated_map_names: Vec<String>,
    pub mesh_names: Vec<String>,
    pub mesh_blend_shape_channel_from: Vec<u16>,
    pub mesh_blend_shape_channel_to: Vec<u16>,
    pub joint_hierarchy: Vec<u16>,
    pub neutral_joint_translations: Vectors,
    pub neutral_joint_rotations: Vectors,
}

impl Definition {
    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        self.lod_joint_mapping.serialize(a)?;
        self.lod_blend_shape_mapping.serialize(a)?;
        self.lod_animated_map_mapping.serialize(a)?;
        self.lod_mesh_mapping.serialize(a)?;
        strings(a, &mut self.gui_control_names)?;
        strings(a, &mut self.raw_control_names)?;
        strings(a, &mut self.joint_names)?;
        strings(a, &mut self.blend_shape_channel_names)?;
        strings(a, &mut self.animated_map_names)?;
        strings(a, &mut self.mesh_names)?;
        u16s(a, &mut self.mesh_blend_shape_channel_from)?;
        u16s(a, &mut self.mesh_blend_shape_channel_to)?;
        u16s(a, &mut self.joint_hierarchy)?;
        self.neutral_joint_translations.serialize(a)?;
        self.neutral_joint_rotations.serialize(a)
    }
}

/// A piecewise linear table from inputs to outputs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConditionalTable {
    pub input_indices: Vec<u16>,
    pub output_indices: Vec<u16>,
    pub from_values: Vec<f32>,
    pub to_values: Vec<f32>,
    pub slope_values: Vec<f32>,
    pub cut_values: Vec<f32>,
}

impl ConditionalTable {
    fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        u16s(a, &mut self.input_indices)?;
        u16s(a, &mut self.output_indices)?;
        f32s(a, &mut self.from_values)?;
        f32s(a, &mut self.to_values)?;
        f32s(a, &mut self.slope_values)?;
        f32s(a, &mut self.cut_values)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PsdMatrix {
    pub rows: Vec<u16>,
    pub columns: Vec<u16>,
    pub values: Vec<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Controls {
    pub psd_count: u16,
    pub conditionals: ConditionalTable,
    pub psds: PsdMatrix,
}

impl Controls {
    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        a.u16(&mut self.psd_count)?;
        self.conditionals.serialize(a)?;
        u16s(a, &mut self.psds.rows)?;
        u16s(a, &mut self.psds.columns)?;
        f32s(a, &mut self.psds.values)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct JointGroup {
    pub lods: Vec<u16>,
    pub input_indices: Vec<u16>,
    pub output_indices: Vec<u16>,
    pub values: Vec<f32>,
    pub joint_indices: Vec<u16>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Joints {
    pub row_count: u16,
    pub col_count: u16,
    pub groups: Vec<JointGroup>,
}

impl Joints {
    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        a.u16(&mut self.row_count)?;
        a.u16(&mut self.col_count)?;
        list(a, &mut self.groups, 20, |a, g| {
            u16s(a, &mut g.lods)?;
            u16s(a, &mut g.input_indices)?;
            u16s(a, &mut g.output_indices)?;
            f32s(a, &mut g.values)?;
            u16s(a, &mut g.joint_indices)
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlendShapeChannels {
    pub lods: Vec<u16>,
    pub input_indices: Vec<u16>,
    pub output_indices: Vec<u16>,
}

impl BlendShapeChannels {
    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        u16s(a, &mut self.lods)?;
        u16s(a, &mut self.input_indices)?;
        u16s(a, &mut self.output_indices)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnimatedMaps {
    pub lods: Vec<u16>,
    pub conditionals: ConditionalTable,
}

impl AnimatedMaps {
    pub(crate) fn serialize<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        u16s(a, &mut self.lods)?;
        self.conditionals.serialize(a)
    }
}

/// The behavior layer: controls, joints, blend shape channels and animated maps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Behavior {
    pub controls: Controls,
    pub joints: Joints,
    pub blend_shape_channels: BlendShapeChannels,
    pub animated_maps: AnimatedMaps,
}

/// One blend shape target of a mesh: sparse deltas, the vertices they move, and its channel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlendShapeTarget {
    pub deltas: Vectors,
    pub vertex_indices: Vec<u32>,
    pub channel: u16,
}

/// One skin weight row: the weights and their joints.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkinWeights {
    pub weights: Vec<f32>,
    pub joint_indices: Vec<u16>,
}

/// One mesh of the geometry layer: positions, texture coordinates and normals, the vertex layouts (each a triple of
/// indices into them), faces as lists of layout indices, the most influences per vertex, skin weights per position
/// and blend shape targets.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vectors,
    pub us: Vec<f32>,
    pub vs: Vec<f32>,
    pub normals: Vectors,
    pub layout_positions: Vec<u32>,
    pub layout_texture_coordinates: Vec<u32>,
    pub layout_normals: Vec<u32>,
    pub faces: Vec<Vec<u32>>,
    pub max_influence_per_vertex: u16,
    pub skin_weights: Vec<SkinWeights>,
    pub blend_shape_targets: Vec<BlendShapeTarget>,
}

impl Mesh {
    pub(crate) fn serialize_body<A: Archive + ?Sized>(&mut self, a: &mut A) -> Result<()> {
        self.positions.serialize(a)?;
        f32s(a, &mut self.us)?;
        f32s(a, &mut self.vs)?;
        self.normals.serialize(a)?;
        u32s(a, &mut self.layout_positions)?;
        u32s(a, &mut self.layout_texture_coordinates)?;
        u32s(a, &mut self.layout_normals)?;
        list(a, &mut self.faces, 4, |a, f| u32s(a, f))?;
        a.u16(&mut self.max_influence_per_vertex)?;
        list(a, &mut self.skin_weights, 8, |a, s| {
            f32s(a, &mut s.weights)?;
            u16s(a, &mut s.joint_indices)
        })?;
        list(a, &mut self.blend_shape_targets, 18, |a, t| {
            t.deltas.serialize(a)?;
            u32s(a, &mut t.vertex_indices)?;
            a.u16(&mut t.channel)
        })
    }
}
