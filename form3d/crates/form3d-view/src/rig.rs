use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use glam::{Mat3, Mat4, Quat, Vec3, Vec4, Vec4Swizzles};

use crate::bytes::{floats, words, Bytes};
use crate::device::Gpu;
use crate::mesh::{Bounds, MeshData};
use crate::scene::{ObjectId, Scene};
use crate::{Error, Result};

const SHADER: &str = include_str!("shaders/rig.wgsl");
const ENTRY: usize = 7;
const GROUP: u32 = 64;
const MAX_GROUPS: u32 = 65_535;
const PARAM_BYTES: u64 = 32;

/// A shape a mesh can take, held as the vertices that move: `deltas` (metres) and `normals` (what the unit normal
/// gains) are parallel to `vertices`. Leave `normals` empty to have them worked out from the moved surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MorphTarget {
    pub name: String,
    pub vertices: Vec<u32>,
    pub deltas: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
}

impl MorphTarget {
    /// From one delta per vertex of the whole mesh, as glTF and frg-core hold them; still vertices are left out.
    pub fn from_dense(name: &str, deltas: &[[f32; 3]], normals: &[[f32; 3]]) -> MorphTarget {
        let with_normals = normals.len() == deltas.len();
        let mut out = MorphTarget { name: name.into(), ..Default::default() };
        for (v, d) in deltas.iter().enumerate() {
            let n = if with_normals { normals[v] } else { [0.0; 3] };
            if d.iter().chain(&n).any(|x| x.abs() > 1e-7) {
                out.vertices.push(v as u32);
                out.deltas.push(*d);
                if with_normals {
                    out.normals.push(n);
                }
            }
        }
        out
    }
}

/// A mesh at rest with what moves it: four joints and weights per vertex, four more where `more` is given, sparse
/// morph targets, and whether the joints blend as dual quaternions (linearly otherwise).
#[derive(Clone, Debug, Default)]
pub struct RigMesh {
    pub mesh: MeshData,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub more: Option<(Vec<[u16; 4]>, Vec<[f32; 4]>)>,
    pub morphs: Arc<Vec<MorphTarget>>,
    pub dual_quaternion: bool,
}

impl RigMesh {
    fn check(&self, mesh: &MeshData) -> Result<()> {
        mesh.check()?;
        let n = mesh.positions.len();
        let same = |what: &str, len: usize| if len == n { Ok(()) } else { Err(Error::Scene(format!("{len} {what} for {n} vertices"))) };
        same("joint sets", self.joints.len())?;
        same("weight sets", self.weights.len())?;
        if let Some((j, w)) = &self.more {
            same("further joint sets", j.len())?;
            same("further weight sets", w.len())?;
        }
        for m in self.morphs.iter() {
            if m.deltas.len() != m.vertices.len() || !(m.normals.is_empty() || m.normals.len() == m.vertices.len()) {
                return Err(Error::Scene(format!("morph {} moves {} vertices with {} deltas and {} normals", m.name, m.vertices.len(), m.deltas.len(), m.normals.len())));
            }
            if let Some(bad) = m.vertices.iter().find(|v| **v as usize >= n) {
                return Err(Error::Scene(format!("morph {} moves vertex {bad}, past the {n} vertices", m.name)));
            }
        }
        Ok(())
    }

    fn influences<'a>(&self, v: usize, out: &'a mut [(u16, f32); 8]) -> &'a [(u16, f32)] {
        let more = self.more.as_ref().map(|(j, w)| (j[v], w[v]));
        let mut count = 0;
        for (joints, weights) in std::iter::once((self.joints[v], self.weights[v])).chain(more) {
            for (j, w) in joints.into_iter().zip(weights).filter(|(_, w)| *w > 0.0 && w.is_finite()) {
                match out[..count].iter_mut().find(|e| e.0 == j) {
                    Some(e) => e.1 += w,
                    None => {
                        out[count] = (j, w);
                        count += 1;
                    }
                }
            }
        }
        let held = &mut out[..count];
        held.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let total: f32 = held.iter().map(|e| e.1).sum();
        held.iter_mut().for_each(|e| e.1 /= total);
        held
    }
}

/// What strands move with, on top of their own transform and without being built again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StrandsRig {
    /// One joint of a rigged object, as `set_rig` last posed it.
    Joint { object: ObjectId, joint: usize },
    /// A transform the app gives.
    Moved(Mat4),
}

struct Smooth {
    group: Vec<u32>,
    members: Vec<Vec<u32>>,
    triangles: Vec<Vec<u32>>,
}

impl Smooth {
    fn new(mesh: &MeshData) -> Smooth {
        let mut found: HashMap<([u32; 3], [i8; 3]), u32> = HashMap::with_capacity(mesh.positions.len());
        let mut members: Vec<Vec<u32>> = Vec::new();
        let group: Vec<u32> = mesh
            .positions
            .iter()
            .zip(&mesh.normals)
            .enumerate()
            .map(|(v, (p, n))| {
                let key = (p.map(|x| (x + 0.0).to_bits()), n.map(|x| (x * 24.0).round() as i8));
                let g = *found.entry(key).or_insert_with(|| {
                    members.push(Vec::new());
                    members.len() as u32 - 1
                });
                members[g as usize].push(v as u32);
                g
            })
            .collect();
        let mut triangles = vec![Vec::new(); members.len()];
        for (t, corners) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            for c in corners {
                triangles[group[*c as usize] as usize].push(t as u32);
            }
        }
        Smooth { group, members, triangles }
    }

    fn normals(&self, mesh: &MeshData, morph: &MorphTarget, moved: &mut [Vec3]) -> Vec<(u32, Vec3)> {
        for (v, d) in morph.vertices.iter().zip(&morph.deltas) {
            moved[*v as usize] += Vec3::from(*d);
        }
        let near: HashSet<u32> = morph
            .vertices
            .iter()
            .flat_map(|v| &self.triangles[self.group[*v as usize] as usize])
            .flat_map(|t| &mesh.indices[*t as usize * 3..*t as usize * 3 + 3])
            .map(|v| self.group[*v as usize])
            .collect();
        let mut near: Vec<u32> = near.into_iter().collect();
        near.sort_unstable();
        let mut out = Vec::new();
        for g in near {
            let (mut before, mut after) = (Vec3::ZERO, Vec3::ZERO);
            for t in &self.triangles[g as usize] {
                let at = *t as usize * 3;
                let [a, b, c] = [0, 1, 2].map(|k| mesh.indices[at + k] as usize);
                let rest = [a, b, c].map(|v| Vec3::from(mesh.positions[v]));
                let now = [rest[0] + moved[a], rest[1] + moved[b], rest[2] + moved[c]];
                before += (rest[1] - rest[0]).cross(rest[2] - rest[0]);
                after += (now[1] - now[0]).cross(now[2] - now[0]);
            }
            let (Some(before), Some(after)) = (before.try_normalize(), after.try_normalize()) else { continue };
            let turn = Quat::from_rotation_arc(before, after);
            for v in &self.members[g as usize] {
                let n = Vec3::from(mesh.normals[*v as usize]);
                let d = turn * n - n;
                if d.length_squared() > 1e-10 {
                    out.push((*v, d));
                }
            }
        }
        for v in &morph.vertices {
            moved[*v as usize] = Vec3::ZERO;
        }
        out
    }
}

/// A rigged mesh's fixed part, packed as the compute pass reads it: per vertex the position, its first morph entry,
/// the normal, its morph entry count, the joints two to a word and the weights; then the morph entries (target,
/// position delta, normal delta), gathered by vertex.
#[derive(Debug, Clone)]
pub(crate) struct Skin {
    vertices: usize,
    influences: usize,
    stride: usize,
    words: Vec<u32>,
    joints: usize,
    targets: usize,
    dual: bool,
    boxes: Vec<(Option<usize>, Bounds)>,
    reach: Vec<f32>,
}

impl Skin {
    fn new(mesh: &MeshData, source: &RigMesh) -> Skin {
        let n = mesh.positions.len();
        let mut room = [(0u16, 0.0f32); 8];
        let (mut influences, mut joints) = (4, 0);
        for v in 0..n {
            let held = source.influences(v, &mut room);
            influences = if held.len() > 4 { 8 } else { influences };
            joints = held.iter().fold(joints, |m, e| m.max(e.0 as usize + 1));
        }
        let stride = 8 + influences / 2 + influences;

        let smooth = source.morphs.iter().any(|m| m.normals.is_empty() && !m.vertices.is_empty()).then(|| Smooth::new(mesh));
        let mut moved = vec![Vec3::ZERO; if smooth.is_some() { n } else { 0 }];
        let mut entries: Vec<(u32, u32, Vec3, Vec3)> = Vec::new();
        for (t, m) in source.morphs.iter().enumerate() {
            let mut of: Vec<(u32, Vec3, Vec3)> = Vec::with_capacity(m.vertices.len());
            for (k, v) in m.vertices.iter().enumerate() {
                of.push((*v, Vec3::from(m.deltas[k]), m.normals.get(k).map_or(Vec3::ZERO, |d| Vec3::from(*d))));
            }
            if let Some(s) = smooth.as_ref().filter(|_| m.normals.is_empty()) {
                of.extend(s.normals(mesh, m, &mut moved).into_iter().map(|(v, d)| (v, Vec3::ZERO, d)));
            }
            of.sort_by_key(|e| e.0);
            for same in of.chunk_by(|a, b| a.0 == b.0) {
                let (p, q) = same.iter().fold((Vec3::ZERO, Vec3::ZERO), |a, e| (a.0 + e.1, a.1 + e.2));
                if p != Vec3::ZERO || q != Vec3::ZERO {
                    entries.push((same[0].0, t as u32, p, q));
                }
            }
        }
        entries.sort_by_key(|e| (e.0, e.1));

        let mut out = Vec::with_capacity(n * stride + entries.len() * ENTRY);
        let mut next = 0;
        let mut of_joint = vec![(Vec3::MAX, Vec3::MIN); joints + 1];
        for v in 0..n {
            let inf = source.influences(v, &mut room);
            let here = Vec3::from(mesh.positions[v]);
            for j in inf.iter().map(|e| e.0 as usize).chain(inf.is_empty().then_some(joints)) {
                of_joint[j] = (of_joint[j].0.min(here), of_joint[j].1.max(here));
            }
            let first = next;
            while entries.get(next).is_some_and(|e| e.0 as usize == v) {
                next += 1;
            }
            out.extend(mesh.positions[v].map(f32::to_bits));
            out.push((n * stride + first * ENTRY) as u32);
            out.extend(mesh.normals[v].map(f32::to_bits));
            out.push((next - first) as u32);
            let joint = |k: usize| inf.get(k).map_or(0, |e| u32::from(e.0));
            out.extend((0..influences / 2).map(|k| joint(2 * k) | joint(2 * k + 1) << 16));
            out.extend((0..influences).map(|k| inf.get(k).map_or(0.0f32, |e| e.1).to_bits()));
        }
        for (_, t, p, q) in &entries {
            out.push(*t);
            out.extend(p.to_array().iter().chain(&q.to_array()).map(|x| x.to_bits()));
        }

        let boxes = of_joint.into_iter().enumerate().filter(|(_, b)| b.0.x <= b.1.x).map(|(j, b)| ((j < joints).then_some(j), Bounds { min: b.0, max: b.1 })).collect();
        let reach = source.morphs.iter().map(|m| m.deltas.iter().map(|d| Vec3::from(*d).length()).fold(0.0, f32::max)).collect();
        Skin { vertices: n, influences, stride, words: out, joints, targets: source.morphs.len(), dual: source.dual_quaternion, boxes, reach }
    }

    fn rows(&self) -> usize {
        if self.dual { 2 } else { 3 }
    }

    fn pose_rows(&self, pose: &Pose) -> Vec<Vec4> {
        let mut out = Vec::with_capacity(self.joints * self.rows() + self.targets.div_ceil(4) + 1);
        for j in 0..self.joints {
            let m = pose.joints.get(j).copied().unwrap_or(Mat4::IDENTITY);
            if self.dual {
                let q = rotation(&m);
                let d = Quat::from_vec4(m.w_axis.truncate().extend(0.0)) * q * 0.5;
                out.extend([Vec4::from(q), Vec4::from(d)]);
            } else {
                out.extend([m.row(0), m.row(1), m.row(2)]);
            }
        }
        let weight = |t: usize| pose.morphs.get(t).copied().unwrap_or(0.0);
        out.extend((0..self.targets.div_ceil(4).max(1)).map(|k| Vec4::from_array([0, 1, 2, 3].map(|c| weight(4 * k + c)))));
        out
    }

    fn vec3(&self, at: usize) -> Vec3 {
        Vec3::from_array([0, 1, 2].map(|k| f32::from_bits(self.words[at + k])))
    }

    /// The compute pass's arithmetic on the CPU, step for step.
    fn solve(&self, pose: &Pose, with_normals: bool) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let rows = self.pose_rows(pose);
        let weights_at = self.joints * self.rows();
        let morphing = pose.morphs.iter().any(|w| *w != 0.0);
        let mut positions = Vec::with_capacity(self.vertices);
        let mut normals = Vec::with_capacity(if with_normals { self.vertices } else { 0 });
        for v in 0..self.vertices {
            let at = v * self.stride;
            let (mut p, mut n) = (self.vec3(at), self.vec3(at + 4));
            if morphing {
                let rest = n;
                let (first, count) = (self.words[at + 3] as usize, self.words[at + 7] as usize);
                for e in (0..count).map(|k| first + k * ENTRY) {
                    let t = self.words[e] as usize;
                    let w = rows[weights_at + t / 4][t % 4];
                    if w != 0.0 {
                        p += self.vec3(e + 1) * w;
                        n += self.vec3(e + 4) * w;
                    }
                }
                n = n.try_normalize().unwrap_or(rest);
            }
            let (mut a, mut b, mut c) = (Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
            let mut pivot = Vec4::ZERO;
            let from = at + 8 + self.influences / 2;
            let mut held = false;
            for k in 0..self.influences {
                let mut w = f32::from_bits(self.words[from + k]);
                if w <= 0.0 {
                    break;
                }
                held = true;
                let j = (self.words[at + 8 + k / 2] >> ((k % 2) * 16) & 0xffff) as usize * self.rows();
                let r = rows[j];
                if self.dual {
                    if k == 0 {
                        pivot = r;
                    }
                    if pivot.dot(r) < 0.0 {
                        w = -w;
                    }
                } else {
                    c += rows[j + 2] * w;
                }
                a += r * w;
                b += rows[j + 1] * w;
            }
            if held && self.dual {
                let l = a.length();
                if l > 1e-9 {
                    let (q, d) = (a / l, b / l);
                    let turn = Quat::from_vec4(q);
                    p = turn * p + 2.0 * (q.w * d.xyz() - d.w * q.xyz() + q.xyz().cross(d.xyz()));
                    n = turn * n;
                }
            } else if held {
                let h = p.extend(1.0);
                p = Vec3::new(a.dot(h), b.dot(h), c.dot(h));
                n = Vec3::new(a.xyz().dot(n), b.xyz().dot(n), c.xyz().dot(n)).try_normalize().unwrap_or(n);
            }
            positions.push(p.to_array());
            if with_normals {
                normals.push(n.to_array());
            }
        }
        (positions, normals)
    }
}

fn rotation(m: &Mat4) -> Quat {
    let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis].map(|a| a.truncate().normalize_or_zero());
    if x == Vec3::ZERO || y == Vec3::ZERO || z == Vec3::ZERO {
        return Quat::IDENTITY;
    }
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

#[derive(Debug)]
struct Pose {
    joints: Arc<Vec<Mat4>>,
    morphs: Vec<f32>,
    posed: OnceLock<Vec<[f32; 3]>>,
}

/// A rigged mesh packed for the graphics card, which is nearly all the work of `Scene::add_rigged`. It can be made on
/// any thread, kept, and given to several scenes with `Scene::add_ready`, which then share it.
#[derive(Clone, Debug)]
pub struct ReadyRig {
    mesh: Arc<MeshData>,
    skin: Arc<Skin>,
}

impl ReadyRig {
    pub fn new(mut source: RigMesh) -> Result<ReadyRig> {
        let mesh = Arc::new(std::mem::take(&mut source.mesh));
        ReadyRig::over(mesh, &source)
    }

    /// The joints, weights and morphs of `source` over a mesh that someone else holds too. Its own is not looked at.
    pub fn over(mut mesh: Arc<MeshData>, source: &RigMesh) -> Result<ReadyRig> {
        source.check(&mesh)?;
        if mesh.normals.len() != mesh.positions.len() {
            Arc::make_mut(&mut mesh).compute_normals();
        }
        let skin = Arc::new(Skin::new(&mesh, source));
        Ok(ReadyRig { mesh, skin })
    }

    /// The mesh at rest, with its normals.
    pub fn mesh(&self) -> &Arc<MeshData> {
        &self.mesh
    }

    /// The same rig on a mesh whose points rest elsewhere, for a body that changes its shape: joints, weights and shapes
    /// stay as they are packed. The mesh brings its normals.
    pub fn resting(&self, mesh: Arc<MeshData>) -> Result<ReadyRig> {
        let n = self.skin.vertices;
        if mesh.positions.len() != n || mesh.normals.len() != n {
            return Err(Error::Scene(format!("{} points at rest for a rig of {n}", mesh.positions.len())));
        }
        mesh.check()?;
        let mut skin = (*self.skin).clone();
        let mut of_joint = vec![(Vec3::MAX, Vec3::MIN); skin.joints + 1];
        for (v, row) in skin.words[..n * skin.stride].chunks_exact_mut(skin.stride).enumerate() {
            let here = Vec3::from(mesh.positions[v]);
            row[..3].copy_from_slice(&mesh.positions[v].map(f32::to_bits));
            row[4..7].copy_from_slice(&mesh.normals[v].map(f32::to_bits));
            let (held, weights) = row[8..].split_at(skin.influences / 2);
            let mut any = false;
            for k in (0..skin.influences).filter(|k| f32::from_bits(weights[*k]) > 0.0) {
                let j = (held[k / 2] >> (16 * (k % 2)) & 0xffff) as usize;
                of_joint[j] = (of_joint[j].0.min(here), of_joint[j].1.max(here));
                any = true;
            }
            if !any {
                let j = skin.joints;
                of_joint[j] = (of_joint[j].0.min(here), of_joint[j].1.max(here));
            }
        }
        let joints = skin.joints;
        skin.boxes = of_joint.into_iter().enumerate().filter(|(_, b)| b.0.x <= b.1.x).map(|(j, b)| ((j < joints).then_some(j), Bounds { min: b.0, max: b.1 })).collect();
        Ok(ReadyRig { mesh, skin: Arc::new(skin) })
    }

    /// The same points and rig with other triangles.
    pub fn with_indices(&self, indices: Vec<u32>) -> Result<ReadyRig> {
        let m = &self.mesh;
        let mesh = MeshData { positions: m.positions.clone(), normals: m.normals.clone(), uvs: m.uvs.clone(), indices };
        mesh.check()?;
        Ok(ReadyRig { mesh: Arc::new(mesh), skin: self.skin.clone() })
    }
}

/// An object's rig: the packed mesh, the current pose, and whether the pose (rather than a shape set over it) shows.
#[derive(Clone, Debug)]
pub(crate) struct Rig {
    skin: Arc<Skin>,
    pose: Arc<Pose>,
    pub live: bool,
}

impl Rig {
    pub fn new(ready: &ReadyRig) -> Rig {
        let skin = ready.skin.clone();
        let pose = Pose { joints: Arc::new(vec![Mat4::IDENTITY; skin.joints]), morphs: vec![0.0; skin.targets], posed: OnceLock::new() };
        Rig { skin, pose: Arc::new(pose), live: true }
    }

    /// Takes a pose; false when it is the one already shown.
    pub fn set(&mut self, joints: Arc<Vec<Mat4>>, morphs: &[f32]) -> Result<bool> {
        if joints.len() < self.skin.joints {
            return Err(Error::Scene(format!("{} joints for a mesh that follows {}", joints.len(), self.skin.joints)));
        }
        if morphs.len() > self.skin.targets {
            return Err(Error::Scene(format!("{} morph weights for a mesh of {} morphs", morphs.len(), self.skin.targets)));
        }
        if joints.iter().any(|j| !j.is_finite()) || morphs.iter().any(|w| !w.is_finite()) {
            return Err(Error::Scene("a joint or a morph weight is not a number".into()));
        }
        let same = (Arc::ptr_eq(&joints, &self.pose.joints) || joints == self.pose.joints) && self.pose.morphs == morphs;
        if same && self.live {
            return Ok(false);
        }
        self.pose = Arc::new(Pose { joints, morphs: morphs.to_vec(), posed: OnceLock::new() });
        self.live = true;
        Ok(true)
    }

    pub fn joint(&self, joint: usize) -> Option<Mat4> {
        self.pose.joints.get(joint).copied()
    }

    /// The posed positions, worked out on the CPU the first time a pose is asked for and then kept.
    pub fn positions(&self) -> &[[f32; 3]] {
        self.pose.posed.get_or_init(|| self.skin.solve(&self.pose, false).0)
    }

    /// A box that holds the posed mesh, from a box per joint: a little loose, and it costs nothing per vertex.
    pub fn bounds(&self) -> Option<Bounds> {
        let grow = self.skin.reach.iter().zip(&self.pose.morphs).map(|(r, w)| r * w.abs()).sum::<f32>();
        let all = self
            .skin
            .boxes
            .iter()
            .map(|(joint, b)| {
                let b = Bounds { min: b.min - grow, max: b.max + grow };
                joint.and_then(|j| self.pose.joints.get(j)).map_or(b, |m| b.transformed(m))
            })
            .reduce(Bounds::union)?;
        let round = if self.skin.dual { 0.02 * all.radius() } else { 0.0 };
        Some(Bounds { min: all.min - round, max: all.max + round })
    }
}

/// What position and normal buffers must allow for the rig pass to write them and a check to read them.
pub(crate) fn vertex_usage(gpu: &Gpu) -> wgpu::BufferUsages {
    let usage = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_SRC;
    if gpu.compute() { usage | wgpu::BufferUsages::STORAGE } else { usage }
}

struct GpuRig {
    skin: Arc<Skin>,
    rest: wgpu::Buffer,
    pose: wgpu::Buffer,
    params: wgpu::Buffer,
    into: wgpu::Buffer,
    bind: wgpu::BindGroup,
    groups: (u32, u32),
    waiting: bool,
}

/// Brings the shape of every object up to date: poses go to the GPU as joint matrices and morph weights and a
/// compute pass writes the vertex buffers the draws read; without compute, and for shapes set whole, the vertices
/// are written from here.
pub(crate) struct RigPass {
    pipeline: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
    on_cpu: bool,
    rigs: HashMap<ObjectId, GpuRig>,
    seen: HashMap<ObjectId, (u64, u64)>,
}

impl RigPass {
    pub fn new(gpu: &Gpu) -> RigPass {
        RigPass { pipeline: gpu.compute().then(|| pipeline(gpu)), on_cpu: false, rigs: HashMap::new(), seen: HashMap::new() }
    }

    pub fn clear(&mut self) {
        self.rigs.clear();
        self.seen.clear();
    }

    pub fn keep_on_cpu(&mut self, on: bool) {
        if self.on_cpu != on {
            self.on_cpu = on;
            self.clear();
        }
    }

    pub fn on_gpu(&self) -> bool {
        self.pipeline.is_some() && !self.on_cpu
    }

    /// Uploads what changed since the last frame. `buffers` gives an object's position and normal buffers, already
    /// holding its mesh as of its revision.
    pub fn sync(&mut self, gpu: &Gpu, scene: &Scene, buffers: impl Fn(ObjectId) -> Option<(wgpu::Buffer, wgpu::Buffer)>) {
        self.rigs.retain(|id, _| scene.object(*id).is_some_and(|o| o.rig.is_some()));
        self.seen.retain(|id, _| scene.object(*id).is_some());
        for (id, object) in scene.objects() {
            let key = (object.revision, object.reshaped);
            let rig = object.rig.as_ref().filter(|r| r.live);
            if self.seen.get(&id) == Some(&key) || (rig.is_some() && !object.visible) {
                continue;
            }
            let Some((positions, normals)) = buffers(id) else { continue };
            self.seen.insert(id, key);
            if object.mesh.positions.is_empty() {
                continue;
            }
            let Some(rig) = rig else {
                if object.reshaped > object.revision {
                    gpu.queue().write_buffer(&positions, 0, &floats(&object.mesh.positions));
                    gpu.queue().write_buffer(&normals, 0, &floats(&object.mesh.normals));
                }
                continue;
            };
            if !self.upload(gpu, id, rig, &positions, &normals) {
                let (p, n) = rig.skin.solve(&rig.pose, true);
                gpu.queue().write_buffer(&positions, 0, &floats(&p));
                gpu.queue().write_buffer(&normals, 0, &floats(&n));
            }
        }
    }

    fn upload(&mut self, gpu: &Gpu, id: ObjectId, rig: &Rig, positions: &wgpu::Buffer, normals: &wgpu::Buffer) -> bool {
        let Some((_, layout)) = self.pipeline.as_ref().filter(|_| !self.on_cpu) else { return false };
        let skin = &rig.skin;
        let limits = gpu.device().limits();
        let most = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
        if (skin.words.len() as u64 * 4).max(positions.size()) > most {
            return false;
        }
        let rows = skin.pose_rows(&rig.pose);
        let bytes: Vec<u8> = rows.iter().flat_map(|r| r.to_array()).flat_map(f32::to_le_bytes).collect();
        let fresh = self.rigs.get(&id).is_none_or(|g| !Arc::ptr_eq(&g.skin, skin) || g.into != *positions);
        if fresh {
            let make = |label: &str, size: u64, usage: wgpu::BufferUsages| gpu.device().create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let kept = self.rigs.remove(&id).filter(|g| Arc::ptr_eq(&g.skin, skin)).map(|g| g.rest);
            let rest = kept.unwrap_or_else(|| {
                let b = make("form3d-view rig rest", skin.words.len() as u64 * 4, wgpu::BufferUsages::STORAGE);
                gpu.queue().write_buffer(&b, 0, &words(&skin.words));
                b
            });
            let pose = make("form3d-view rig pose", bytes.len() as u64, wgpu::BufferUsages::STORAGE);
            let params = make("form3d-view rig params", PARAM_BYTES, wgpu::BufferUsages::UNIFORM);
            let entries = [(0, &params), (1, &rest), (2, &pose), (3, positions), (4, normals)].map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() });
            let bind = gpu.device().create_bind_group(&wgpu::BindGroupDescriptor { label: Some("form3d-view rig"), layout, entries: &entries });
            let groups = (skin.vertices as u32).div_ceil(GROUP);
            let across = groups.min(MAX_GROUPS.min(limits.max_compute_workgroups_per_dimension));
            self.rigs.insert(id, GpuRig { skin: skin.clone(), rest, pose, params, into: positions.clone(), bind, groups: (across, groups.div_ceil(across)), waiting: false });
        }
        let Some(g) = self.rigs.get_mut(&id) else { return false };
        let mut b = Bytes::default();
        b.u32(skin.vertices as u32)
            .u32(skin.stride as u32)
            .u32(skin.influences as u32)
            .u32(skin.rows() as u32)
            .u32((skin.joints * skin.rows()) as u32)
            .u32(u32::from(skin.dual))
            .u32(u32::from(rig.pose.morphs.iter().any(|w| *w != 0.0)))
            .u32(g.groups.0 * GROUP);
        gpu.queue().write_buffer(&g.params, 0, &b.0);
        gpu.queue().write_buffer(&g.pose, 0, &bytes);
        g.waiting = true;
        true
    }

    /// Records the meshes whose pose changed. `stamps` is asked for even when nothing moved, so a frame's GPU time
    /// starts here.
    pub fn encode(&mut self, encoder: &mut wgpu::CommandEncoder, stamps: Option<wgpu::ComputePassTimestampWrites>) {
        let Some((pipeline, _)) = &self.pipeline else { return };
        if stamps.is_none() && !self.rigs.values().any(|g| g.waiting) {
            return;
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("form3d-view rig"), timestamp_writes: stamps });
        pass.set_pipeline(pipeline);
        for g in self.rigs.values_mut().filter(|g| g.waiting) {
            pass.set_bind_group(0, &g.bind, &[]);
            pass.dispatch_workgroups(g.groups.0, g.groups.1, 1);
            g.waiting = false;
        }
    }
}

fn pipeline(gpu: &Gpu) -> (wgpu::ComputePipeline, wgpu::BindGroupLayout) {
    let device = gpu.device();
    let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    };
    let (read, write) = (wgpu::BufferBindingType::Storage { read_only: true }, wgpu::BufferBindingType::Storage { read_only: false });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("form3d-view rig"),
        entries: &[entry(0, wgpu::BufferBindingType::Uniform), entry(1, read), entry(2, read), entry(3, write), entry(4, write)],
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("form3d-view rig"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("form3d-view rig"),
        layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view rig"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 })),
        module: &module,
        entry_point: Some("cs_rig"),
        compilation_options: Default::default(),
        cache: None,
    });
    (pipeline, layout)
}
