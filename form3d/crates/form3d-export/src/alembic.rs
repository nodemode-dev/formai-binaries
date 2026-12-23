use std::collections::BTreeMap;

use crate::curves::Curves;

const EMPTY_DATA: u64 = 0x8000_0000_0000_0000;
const EMPTY_GROUP: u64 = 0;
const DATA_BIT: u64 = 0x8000_0000_0000_0000;

/// The Ogawa container: a 16-byte header (magic, frozen byte, version, the root group's offset), then data and
/// group chunks; a data chunk is its size and bytes, a group its child count and child offsets, a data child marked
/// by the top bit.
struct Ogawa {
    buf: Vec<u8>,
}

impl Ogawa {
    fn new() -> Ogawa {
        let mut buf = b"Ogawa".to_vec();
        buf.push(0xff);
        buf.extend_from_slice(&[0, 1]);
        buf.extend_from_slice(&[0; 8]);
        Ogawa { buf }
    }

    fn data(&mut self, parts: &[&[u8]]) -> u64 {
        let size: usize = parts.iter().map(|p| p.len()).sum();
        if size == 0 {
            return EMPTY_DATA;
        }
        let at = self.buf.len() as u64;
        self.buf.extend_from_slice(&(size as u64).to_le_bytes());
        for p in parts {
            self.buf.extend_from_slice(p);
        }
        at | DATA_BIT
    }

    fn group(&mut self, children: &[u64]) -> u64 {
        if children.is_empty() {
            return EMPTY_GROUP;
        }
        let at = self.buf.len() as u64;
        self.buf.extend_from_slice(&(children.len() as u64).to_le_bytes());
        for c in children {
            self.buf.extend_from_slice(&c.to_le_bytes());
        }
        at
    }

    fn finish(mut self, root: u64) -> Vec<u8> {
        self.buf[8..16].copy_from_slice(&root.to_le_bytes());
        self.buf
    }
}

/// A 128-bit key for a sample (Alembic stores one before every sample's bytes to share repeated samples; readers
/// use it only as an identity): two FNV-1a passes with different offsets, our own choice.
fn key(bytes: &[u8]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (half, seed) in [0xcbf2_9ce4_8422_2325u64, 0x8422_2325_cbf2_9ce4].into_iter().enumerate() {
        let mut h = seed;
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
        out[half * 8..half * 8 + 8].copy_from_slice(&h.to_le_bytes());
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pod {
    Bool = 0,
    U8 = 1,
    I16 = 4,
    I32 = 6,
    F32 = 10,
    F64 = 11,
}

enum Prop {
    Scalar { name: String, pod: Pod, extent: u8, meta: String, bytes: Vec<u8> },
    Array { name: String, pod: Pod, extent: u8, meta: String, bytes: Vec<u8>, count: usize },
    Compound { name: String, meta: String, children: Vec<Prop> },
}

struct Writer {
    o: Ogawa,
    meta: BTreeMap<String, u32>,
    order: Vec<String>,
}

fn push_hint(out: &mut Vec<u8>, v: u32, hint: u32) {
    let b = v.to_le_bytes();
    match hint {
        0 => out.push(b[0]),
        1 => out.extend_from_slice(&b[..2]),
        _ => out.extend_from_slice(&b),
    }
}

impl Writer {
    fn meta_index(&mut self, m: &str) -> u32 {
        if m.is_empty() {
            return 0;
        }
        if m.len() < 256 {
            if let Some(i) = self.meta.get(m) {
                return i + 1;
            }
            if self.meta.len() < 253 {
                let i = self.meta.len() as u32;
                self.meta.insert(m.to_string(), i);
                self.order.push(m.to_string());
                return i + 1;
            }
        }
        255
    }

    fn header(&mut self, out: &mut Vec<u8>, p: &Prop) {
        let (name, meta) = match p {
            Prop::Scalar { name, meta, .. } | Prop::Array { name, meta, .. } | Prop::Compound { name, meta, .. } => (name.clone(), meta.clone()),
        };
        let longest = meta.len().max(name.len()).max(1) as u32;
        let hint = if longest > 255 && longest < 65536 {
            1
        } else if longest >= 65536 {
            2
        } else {
            0
        };
        let index = self.meta_index(&meta);
        let mut info = (hint << 2) & 0xc;
        info |= (index << 20) & 0x0ff0_0000;
        match p {
            Prop::Compound { .. } => push_hint(out, info, 2),
            Prop::Scalar { pod, extent, .. } | Prop::Array { pod, extent, .. } => {
                let (kind, scalar_like) = match p {
                    Prop::Scalar { .. } => (1u32, true),
                    Prop::Array { count, .. } => (2u32, *count == 1),
                    Prop::Compound { .. } => (0, false),
                };
                info |= kind & 0x3;
                info |= u32::from(scalar_like);
                info |= ((*pod as u32) << 4) & 0xf0;
                info |= 0x800;
                info |= ((*extent as u32) << 12) & 0xff000;
                info |= 0x400;
                push_hint(out, info, 2);
                push_hint(out, 1, hint);
            }
        }
        push_hint(out, name.len() as u32, hint);
        out.extend_from_slice(name.as_bytes());
        if index == 255 {
            push_hint(out, meta.len() as u32, hint);
            out.extend_from_slice(meta.as_bytes());
        }
    }

    fn sample(&mut self, bytes: &[u8]) -> u64 {
        let k = key(bytes);
        self.o.data(&[&k, bytes])
    }

    fn property(&mut self, p: &Prop) -> u64 {
        match p {
            Prop::Scalar { bytes, .. } => {
                let d = self.sample(bytes);
                self.o.group(&[d])
            }
            Prop::Array { bytes, .. } => {
                let d = self.sample(bytes);
                self.o.group(&[d, EMPTY_DATA])
            }
            Prop::Compound { children, .. } => self.compound(children),
        }
    }

    fn compound(&mut self, props: &[Prop]) -> u64 {
        if props.is_empty() {
            return EMPTY_GROUP;
        }
        let mut kids: Vec<u64> = props.iter().map(|p| self.property(p)).collect();
        let mut headers = Vec::new();
        for p in props {
            self.header(&mut headers, p);
        }
        kids.push(self.o.data(&[&headers]));
        self.o.group(&kids)
    }

    /// An object: its properties' compound, its children, then the children's headers and 32 bytes of hashes.
    fn object(&mut self, props: &[Prop], children: Vec<(String, String, u64)>) -> u64 {
        let mut kids = vec![self.compound(props)];
        let mut headers = Vec::new();
        for (name, meta, group) in &children {
            kids.push(*group);
            push_hint(&mut headers, name.len() as u32, 2);
            headers.extend_from_slice(name.as_bytes());
            let index = self.meta_index(meta);
            push_hint(&mut headers, index, 0);
            if index == 255 {
                push_hint(&mut headers, meta.len() as u32, 2);
                headers.extend_from_slice(meta.as_bytes());
            }
        }
        let hashes = [key(&headers), key(&kids.iter().flat_map(|k| k.to_le_bytes()).collect::<Vec<u8>>())].concat();
        headers.extend_from_slice(&hashes);
        kids.push(self.o.data(&[&headers]));
        self.o.group(&kids)
    }
}

fn floats(v: impl Iterator<Item = f32>) -> Vec<u8> {
    v.flat_map(|x| x.to_le_bytes()).collect()
}

fn ints(v: impl Iterator<Item = i32>) -> Vec<u8> {
    v.flat_map(|x| x.to_le_bytes()).collect()
}

fn geom_param(name: &str, pod: Pod, extent: u8, scope: &str, interpretation: &str, bytes: Vec<u8>, count: usize) -> Prop {
    let pod_name = match pod {
        Pod::F32 => "float32_t",
        Pod::I16 => "int16_t",
        Pod::I32 => "int32_t",
        Pod::U8 => "uint8_t",
        Pod::F64 => "float64_t",
        Pod::Bool => "bool_t",
    };
    let mut m = vec![("arrayExtent", "1".to_string()), ("geoScope", scope.to_string()), ("isGeomParam", "true".to_string()), ("podExtent", extent.to_string()), ("podName", pod_name.to_string())];
    if !interpretation.is_empty() {
        m.push(("interpretation", interpretation.to_string()));
    }
    m.sort();
    let meta = m.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(";");
    Prop::Array { name: name.into(), pod, extent, meta, bytes, count }
}

/// Library version written into the archive (Alembic's XXYYZZ form): the layout here follows Alembic 1.8's Ogawa
/// files.
pub const LIBRARY_VERSION: i32 = 10800;

/// An Alembic archive (Ogawa) holding one static groom: an `AbcGeom_Xform_v3` named after the curves (identity,
/// inheriting) with one `AbcGeom_Curve_v2` child of linear, non-periodic curves. Standard properties: `P`,
/// `nVertices`, `curveBasisAndType`, `width` per point (the diameter, twice the radius), `uv` per curve (the root's
/// texture coordinate) and `.selfBnds`; in `.arbGeomParams` per point `radius` and `color` (linear RGB), per curve
/// `offsets` (each curve's first point), `lock_id`, `guide` (1 for a guide, 0 for a strand) and `root_uv`.
pub fn alembic(curves: &Curves) -> Result<Vec<u8>, String> {
    curves.check()?;
    if curves.curves.is_empty() {
        return Err("there are no curves to write".into());
    }
    let cs = &curves.curves;
    let points = curves.point_count();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in cs.iter().flat_map(|c| c.points.iter()) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k] as f64);
            hi[k] = hi[k].max(p[k] as f64);
        }
    }
    let bounds: Vec<u8> = lo.iter().chain(hi.iter()).flat_map(|v| v.to_le_bytes()).collect();
    let mut offsets = Vec::with_capacity(cs.len());
    let mut at = 0i32;
    for c in cs {
        offsets.push(at);
        at += c.points.len() as i32;
    }
    let n = cs.len();
    let arb = vec![
        geom_param("radius", Pod::F32, 1, "vtx", "", floats(cs.iter().flat_map(|c| c.radius.iter().copied())), points),
        geom_param("color", Pod::F32, 3, "vtx", "rgb", floats(cs.iter().flat_map(|c| c.color.iter().flatten().copied())), points),
        geom_param("offsets", Pod::I32, 1, "uni", "", ints(offsets.iter().copied()), n),
        geom_param("lock_id", Pod::I32, 1, "uni", "", ints(cs.iter().map(|c| c.lock as i32)), n),
        geom_param("guide", Pod::I32, 1, "uni", "", ints(cs.iter().map(|c| i32::from(c.guide))), n),
        geom_param("root_uv", Pod::F32, 2, "uni", "vector", floats(cs.iter().flat_map(|c| c.root_uv)), n),
    ];
    let geom = vec![
        Prop::Scalar { name: ".selfBnds".into(), pod: Pod::F64, extent: 6, meta: "interpretation=box".into(), bytes: bounds },
        Prop::Array { name: "P".into(), pod: Pod::F32, extent: 3, meta: "geoScope=vtx;interpretation=point".into(), bytes: floats(cs.iter().flat_map(|c| c.points.iter().flatten().copied())), count: points },
        Prop::Array { name: "nVertices".into(), pod: Pod::I32, extent: 1, meta: String::new(), bytes: ints(cs.iter().map(|c| c.points.len() as i32)), count: n },
        Prop::Scalar { name: "curveBasisAndType".into(), pod: Pod::U8, extent: 4, meta: String::new(), bytes: vec![1, 0, 0, 0] },
        geom_param("width", Pod::F32, 1, "vtx", "", floats(cs.iter().flat_map(|c| c.radius.iter().map(|r| r * 2.0))), points),
        geom_param("uv", Pod::F32, 2, "uni", "vector", floats(cs.iter().flat_map(|c| c.root_uv)), n),
        Prop::Compound { name: ".arbGeomParams".into(), meta: String::new(), children: arb },
    ];
    let curve_schema = "schema=AbcGeom_Curve_v2;schemaBaseType=AbcGeom_GeomBase_v1";
    let curve_object = format!("{curve_schema};schemaObjTitle=AbcGeom_Curve_v2:.geom");
    let xform_object = "schema=AbcGeom_Xform_v3;schemaObjTitle=AbcGeom_Xform_v3:.xform";
    let mut w = Writer { o: Ogawa::new(), meta: BTreeMap::new(), order: Vec::new() };
    let version = w.o.data(&[&0i32.to_le_bytes()]);
    let library = w.o.data(&[&LIBRARY_VERSION.to_le_bytes()]);
    let strands = w.object(&[Prop::Compound { name: ".geom".into(), meta: curve_schema.into(), children: geom }], Vec::new());
    let xform = w.object(&[Prop::Compound { name: ".xform".into(), meta: "schema=AbcGeom_Xform_v3".into(), children: vec![Prop::Scalar { name: ".inherits".into(), pod: Pod::Bool, extent: 1, meta: String::new(), bytes: vec![1] }] }], vec![(format!("{}Shape", clean(&curves.name)), curve_object, strands)]);
    let top = w.object(&[], vec![(clean(&curves.name), xform_object.to_string(), xform)]);
    let archive_meta = w.o.data(&[b"_ai_Application=form3d form3d-export"]);
    let mut times = Vec::new();
    times.extend_from_slice(&1u32.to_le_bytes());
    times.extend_from_slice(&1.0f64.to_le_bytes());
    times.extend_from_slice(&1u32.to_le_bytes());
    times.extend_from_slice(&0.0f64.to_le_bytes());
    let sampling = w.o.data(&[&times]);
    w.order.push("form3d=end".into());
    let mut table = Vec::new();
    for m in &w.order {
        table.push(m.len() as u8);
        table.extend_from_slice(m.as_bytes());
    }
    let indexed = w.o.data(&[&table]);
    let root = w.o.group(&[version, library, top, archive_meta, sampling, indexed]);
    Ok(w.o.finish(root))
}

/// The groom attribute convention's version that `alembic_groom` writes (`groom_version_major`, `_minor`).
pub const GROOM_VERSION: [i16; 2] = [1, 5];

/// How `alembic_groom` writes positions and widths: `units_per_metre` (100 for centimetres, the convention's unit
/// and its 1 cm width fallback's) and `z_up` (turn our Y-up frame a quarter turn about X, so +Y becomes +Z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroomUnits {
    pub units_per_metre: f32,
    pub z_up: bool,
}

impl Default for GroomUnits {
    fn default() -> Self {
        GroomUnits { units_per_metre: 100.0, z_up: true }
    }
}

/// An Alembic archive of a static groom in the public groom attribute convention game-engine groom importers read
/// (documented by Epic Games as "Alembic for Grooms"): an `AbcGeom_Xform_v3` named after the curves with up to two
/// `AbcGeom_Curve_v2` children, `<name>Guides` (the guide curves) and `<name>Strands` (the rest), each with `P`,
/// `nVertices`, `width` and in `.arbGeomParams` the constant `groom_version_major` and `groom_version_minor`
/// (int16, `GROOM_VERSION`), per curve `groom_guide` (1 or 0), `groom_group_id` (our lock id), `groom_id` (the
/// curve's index in `curves`) and `groom_root_uv`, and per point `groom_color` (linear RGB) and `groom_width` (the
/// diameter); positions and widths in `units`. `alembic` keeps form3d's own layout.
pub fn alembic_groom(curves: &Curves, units: GroomUnits) -> Result<Vec<u8>, String> {
    curves.check()?;
    if curves.curves.is_empty() {
        return Err("there are no curves to write".into());
    }
    if !(units.units_per_metre.is_finite() && units.units_per_metre > 0.0) {
        return Err("units per metre must be a positive number".into());
    }
    let s = units.units_per_metre;
    let place = |p: [f32; 3]| -> [f32; 3] {
        if units.z_up {
            [p[0] * s, -p[2] * s, p[1] * s]
        } else {
            [p[0] * s, p[1] * s, p[2] * s]
        }
    };
    let name = clean(&curves.name);
    let mut w = Writer { o: Ogawa::new(), meta: BTreeMap::new(), order: Vec::new() };
    let version = w.o.data(&[&0i32.to_le_bytes()]);
    let library = w.o.data(&[&LIBRARY_VERSION.to_le_bytes()]);
    let curve_schema = "schema=AbcGeom_Curve_v2;schemaBaseType=AbcGeom_GeomBase_v1";
    let curve_object = format!("{curve_schema};schemaObjTitle=AbcGeom_Curve_v2:.geom");
    let mut children = Vec::new();
    for (guides, suffix) in [(true, "Guides"), (false, "Strands")] {
        let picked: Vec<(usize, &crate::curves::Curve)> = curves.curves.iter().enumerate().filter(|(_, c)| c.guide == guides).collect();
        if picked.is_empty() {
            continue;
        }
        let n = picked.len();
        let points: usize = picked.iter().map(|(_, c)| c.points.len()).sum();
        let pos: Vec<[f32; 3]> = picked.iter().flat_map(|(_, c)| c.points.iter().map(|p| place(*p))).collect();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &pos {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k] as f64);
                hi[k] = hi[k].max(p[k] as f64);
            }
        }
        let bounds: Vec<u8> = lo.iter().chain(hi.iter()).flat_map(|v| v.to_le_bytes()).collect();
        let widths = || floats(picked.iter().flat_map(|(_, c)| c.radius.iter().map(|r| r * 2.0 * s)));
        let arb = vec![
            geom_param("groom_version_major", Pod::I16, 1, "con", "", GROOM_VERSION[0].to_le_bytes().to_vec(), 1),
            geom_param("groom_version_minor", Pod::I16, 1, "con", "", GROOM_VERSION[1].to_le_bytes().to_vec(), 1),
            geom_param("groom_guide", Pod::I32, 1, "uni", "", ints(picked.iter().map(|_| i32::from(guides))), n),
            geom_param("groom_group_id", Pod::I32, 1, "uni", "", ints(picked.iter().map(|(_, c)| c.lock as i32)), n),
            geom_param("groom_id", Pod::I32, 1, "uni", "", ints(picked.iter().map(|(i, _)| *i as i32)), n),
            geom_param("groom_root_uv", Pod::F32, 2, "uni", "vector", floats(picked.iter().flat_map(|(_, c)| c.root_uv)), n),
            geom_param("groom_color", Pod::F32, 3, "vtx", "rgb", floats(picked.iter().flat_map(|(_, c)| c.color.iter().flatten().copied())), points),
            geom_param("groom_width", Pod::F32, 1, "vtx", "", widths(), points),
        ];
        let geom = vec![
            Prop::Scalar { name: ".selfBnds".into(), pod: Pod::F64, extent: 6, meta: "interpretation=box".into(), bytes: bounds },
            Prop::Array { name: "P".into(), pod: Pod::F32, extent: 3, meta: "geoScope=vtx;interpretation=point".into(), bytes: floats(pos.iter().flatten().copied()), count: points },
            Prop::Array { name: "nVertices".into(), pod: Pod::I32, extent: 1, meta: String::new(), bytes: ints(picked.iter().map(|(_, c)| c.points.len() as i32)), count: n },
            Prop::Scalar { name: "curveBasisAndType".into(), pod: Pod::U8, extent: 4, meta: String::new(), bytes: vec![1, 0, 0, 0] },
            geom_param("width", Pod::F32, 1, "vtx", "", widths(), points),
            Prop::Compound { name: ".arbGeomParams".into(), meta: String::new(), children: arb },
        ];
        let object = w.object(&[Prop::Compound { name: ".geom".into(), meta: curve_schema.into(), children: geom }], Vec::new());
        children.push((format!("{name}{suffix}"), curve_object.clone(), object));
    }
    let xform_object = "schema=AbcGeom_Xform_v3;schemaObjTitle=AbcGeom_Xform_v3:.xform";
    let xform = w.object(&[Prop::Compound { name: ".xform".into(), meta: "schema=AbcGeom_Xform_v3".into(), children: vec![Prop::Scalar { name: ".inherits".into(), pod: Pod::Bool, extent: 1, meta: String::new(), bytes: vec![1] }] }], children);
    let top = w.object(&[], vec![(name, xform_object.to_string(), xform)]);
    let archive_meta = w.o.data(&[b"_ai_Application=form3d form3d-export"]);
    let mut times = Vec::new();
    times.extend_from_slice(&1u32.to_le_bytes());
    times.extend_from_slice(&1.0f64.to_le_bytes());
    times.extend_from_slice(&1u32.to_le_bytes());
    times.extend_from_slice(&0.0f64.to_le_bytes());
    let sampling = w.o.data(&[&times]);
    w.order.push("form3d=end".into());
    let mut table = Vec::new();
    for m in &w.order {
        table.push(m.len() as u8);
        table.extend_from_slice(m.as_bytes());
    }
    let indexed = w.o.data(&[&table]);
    let root = w.o.group(&[version, library, top, archive_meta, sampling, indexed]);
    Ok(w.o.finish(root))
}

fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if s.is_empty() {
        "groom".into()
    } else {
        s
    }
}
