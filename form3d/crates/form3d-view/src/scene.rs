use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use frg_core::Document;
use glam::{Mat4, Vec3};

use crate::color::Rgb;
use crate::look::Shading;
use crate::ribbon::Fibres;
use crate::mesh::{Bounds, MeshData};
use crate::rig::{ReadyRig, Rig, RigMesh, StrandsRig};
use crate::texture::{TextureData, TextureId, TextureSet};
use crate::{Error, Result};

pub type ObjectId = u32;
pub type StrandsId = u32;

/// A physically based surface: base colour, metalness, roughness, dielectric reflectance (0.5 is 4 percent),
/// emission, and an optional UV checker mixed into the base colour to inspect a layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub base_color: Rgb,
    pub metallic: f32,
    pub roughness: f32,
    pub reflectance: f32,
    pub emissive: Rgb,
    pub emissive_strength: f32,
    pub uv_checker: f32,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            base_color: Rgb::bytes(200, 200, 204),
            metallic: 0.0,
            roughness: 0.55,
            reflectance: 0.5,
            emissive: Rgb::new(0.0, 0.0, 0.0),
            emissive_strength: 0.0,
            uv_checker: 0.0,
        }
    }
}

/// How a skinned object is deformed. Every method is frg-drive's own evaluation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkinMethod {
    Linear,
    DualQuaternion,
    Blended,
    DeltaMush { iterations: usize, step: f32 },
}

impl SkinMethod {
    fn request(self, mesh: usize) -> frg_drive::preview::Request<'static> {
        let (method, iterations, step) = match self {
            SkinMethod::Linear => ("lbs", 0, 0.0),
            SkinMethod::DualQuaternion => ("dqs", 0, 0.0),
            SkinMethod::Blended => ("blended", 0, 0.0),
            SkinMethod::DeltaMush { iterations, step } => ("delta_mush", iterations, step),
        };
        frg_drive::preview::Request { mesh, method, iterations, step, compare: false }
    }
}

/// The document mesh a skinned object shows, and how it is deformed.
#[derive(Clone, Debug)]
pub struct SkinBinding {
    pub document: Arc<Document>,
    pub mesh: usize,
    pub method: SkinMethod,
}

/// A run of an object's triangles with a material and pictures of its own, for a mesh made of several materials that
/// is still one object: one shape, one rig, one thing under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    /// The first triangle and how many follow it.
    pub first: u32,
    pub count: u32,
    pub material: Material,
    pub textures: TextureSet,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub name: String,
    pub mesh: Arc<MeshData>,
    pub transform: Mat4,
    pub material: Material,
    pub visible: bool,
    pub pickable: bool,
    pub skin: Option<SkinBinding>,
    /// Linear RGBA per vertex, multiplying the material's base colour (alpha scales its gloss); None is white.
    pub colors: Option<Arc<Vec<[f32; 4]>>>,
    /// How the object is shaded: the standard look or a skin, eye or toon preview.
    pub shading: Shading,
    /// What `set_rig` moves; `mesh` is then the shape at rest and `positions` the shape shown.
    pub(crate) rig: Option<Rig>,
    /// When the whole mesh or its look last changed.
    pub(crate) revision: u64,
    /// When the shape alone last changed: a pose, or positions set whole.
    pub(crate) reshaped: u64,
    /// The pictures it wears through its own texture coordinates, set by `Scene::set_textures`.
    pub textures: Option<TextureSet>,
    /// The runs of triangles drawn, each in its own material, set by `Scene::set_patches`. While there are any,
    /// `material` and `textures` are not used.
    pub patches: Arc<Vec<Patch>>,
    /// When the pictures last changed.
    pub(crate) dressed: u64,
}

impl Object {
    /// The box round the object as shown; round a rigged object it is a little loose and costs nothing per vertex.
    pub fn world_bounds(&self) -> Option<Bounds> {
        let shown = self.rig.as_ref().filter(|r| r.live).map_or_else(|| self.mesh.bounds(), Rig::bounds);
        shown.map(|b| b.transformed(&self.transform))
    }

    /// The positions as shown, in the object's own space: `mesh`'s, or for a rigged object its pose.
    pub fn positions(&self) -> &[[f32; 3]] {
        self.rig.as_ref().filter(|r| r.live).map_or(&self.mesh.positions, |r| r.positions())
    }
}

/// Hair guides or any other polylines: each strip is drawn as connected segments shaded from `root` to `tip`.
#[derive(Clone, Debug)]
pub struct Strands {
    pub strips: Arc<Vec<Vec<[f32; 3]>>>,
    pub root: Rgb,
    pub tip: Rgb,
    pub opacity: f32,
    pub transform: Mat4,
    pub visible: bool,
    /// Hair fibres drawn as camera-facing strips with their taper and colours instead of `strips` as lines.
    pub fibres: Option<Arc<Fibres>>,
    /// The most triangles the fibres may use (0 for no limit); over it, fibres are thinned evenly and widened.
    pub budget: usize,
    /// What the strands move with after `transform`, without being built again.
    pub rig: Option<StrandsRig>,
    pub(crate) nudged: Vec<u32>,
    pub(crate) revision: u64,
}

const NUDGES_KEPT: usize = 1 << 21;

static SCENES: AtomicU64 = AtomicU64::new(1);

fn scene_uid() -> u64 {
    SCENES.fetch_add(1, Ordering::Relaxed)
}

/// What the viewport draws: objects, strands, the selection and the hovered object. Every scene, a clone
/// included, has its own identity, so a viewport used with several scenes never draws one scene's GPU copies for
/// another's objects.
#[derive(Debug)]
pub struct Scene {
    objects: BTreeMap<ObjectId, Object>,
    strands: BTreeMap<StrandsId, Strands>,
    textures: BTreeMap<TextureId, TextureData>,
    selection: Vec<ObjectId>,
    hover: Option<ObjectId>,
    next: u32,
    clock: u64,
    uid: u64,
}

impl Default for Scene {
    fn default() -> Self {
        Scene { objects: BTreeMap::new(), strands: BTreeMap::new(), textures: BTreeMap::new(), selection: Vec::new(), hover: None, next: 0, clock: 0, uid: scene_uid() }
    }
}

impl Clone for Scene {
    fn clone(&self) -> Self {
        Scene { objects: self.objects.clone(), strands: self.strands.clone(), textures: self.textures.clone(), selection: self.selection.clone(), hover: self.hover, next: self.next, clock: self.clock, uid: scene_uid() }
    }
}

impl Scene {
    pub fn new() -> Scene {
        Scene::default()
    }

    /// This scene's identity, unique in the process.
    pub fn uid(&self) -> u64 {
        self.uid
    }

    /// Sets an object's per-vertex colours (linear RGBA, one per vertex) or clears them. The colour multiplies the
    /// base colour; the alpha scales the surface's gloss (1 leaves it, 0 is fully matte), as for a scalp under hair.
    pub fn set_colors(&mut self, id: ObjectId, colors: Option<Vec<[f32; 4]>>) -> Result<()> {
        self.share_colors(id, colors.map(Arc::new))
    }

    /// The same with colours that someone else holds too; they are not copied.
    pub fn share_colors(&mut self, id: ObjectId, colors: Option<Arc<Vec<[f32; 4]>>>) -> Result<()> {
        let revision = self.tick();
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        if let Some(c) = &colors {
            if c.len() != object.mesh.positions.len() {
                return Err(Error::Scene(format!("{} colours for an object of {} vertices", c.len(), object.mesh.positions.len())));
            }
        }
        object.colors = colors;
        object.revision = revision;
        Ok(())
    }

    /// Keeps a picture for `set_textures`. It is uploaded once, with its smaller copies, when next drawn.
    pub fn add_texture(&mut self, data: TextureData) -> Result<TextureId> {
        data.check()?;
        let id = self.id();
        self.textures.insert(id, data);
        Ok(id)
    }

    /// Drops a picture, also from the objects that wear it.
    pub fn remove_texture(&mut self, id: TextureId) {
        if self.textures.remove(&id).is_none() {
            return;
        }
        let now = self.tick();
        for o in self.objects.values_mut() {
            if let Some(t) = o.textures.as_mut().filter(|t| t.ids().contains(&Some(id))) {
                t.forget(id);
                o.dressed = now;
            }
            if o.patches.iter().any(|p| p.textures.ids().contains(&Some(id))) {
                Arc::make_mut(&mut o.patches).iter_mut().for_each(|p| p.textures.forget(id));
                o.dressed = now;
            }
        }
    }

    /// Lets go of a picture's own bytes once it has been drawn: the copy on the GPU stays and nothing looks different.
    /// Call it after a frame. A viewport that has not drawn the picture yet shows plain white in its place.
    pub fn drop_pixels(&mut self, id: TextureId) {
        if let Some(t) = self.textures.get_mut(&id) {
            t.rgba = Arc::default();
        }
    }

    pub fn texture(&self, id: TextureId) -> Option<&TextureData> {
        self.textures.get(&id)
    }

    pub fn textures(&self) -> impl Iterator<Item = (TextureId, &TextureData)> {
        self.textures.iter().map(|(k, v)| (*k, v))
    }

    /// Dresses an object in pictures read through its mesh's own texture coordinates; the default set undresses it.
    pub fn set_textures(&mut self, id: ObjectId, set: TextureSet) -> Result<()> {
        if let Some(missing) = set.ids().into_iter().flatten().find(|t| !self.textures.contains_key(t)) {
            return Err(Error::Scene(format!("there is no texture {missing}")));
        }
        let now = self.tick();
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        object.textures = (set != TextureSet::default()).then_some(set);
        object.dressed = now;
        Ok(())
    }

    /// Gives runs of an object's triangles materials and pictures of their own; only those runs are drawn. An empty list
    /// gives the whole object its one material back.
    pub fn set_patches(&mut self, id: ObjectId, patches: Vec<Patch>) -> Result<()> {
        if let Some(missing) = patches.iter().flat_map(|p| p.textures.ids()).flatten().find(|t| !self.textures.contains_key(t)) {
            return Err(Error::Scene(format!("there is no texture {missing}")));
        }
        let now = self.tick();
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        let triangles = object.mesh.triangle_count() as u64;
        if let Some(p) = patches.iter().find(|p| u64::from(p.first) + u64::from(p.count) > triangles) {
            return Err(Error::Scene(format!("a run of {} triangles from {} on an object of {triangles}", p.count, p.first)));
        }
        if *object.patches != patches {
            object.patches = Arc::new(patches);
            object.dressed = now;
        }
        Ok(())
    }

    /// Adds the line of tears along an eyelid's rim, as `MeshData::tear_line` shapes it: almost clear, with the sharp
    /// shine of water. Give a new pose's `tear_line` positions and normals to `set_shape`.
    pub fn add_tear_line(&mut self, name: &str, mesh: MeshData) -> Result<ObjectId> {
        let colors = mesh.uvs.iter().map(|uv| [1.0, 1.0, 1.0, 0.1 * (1.0 - uv[1])]).collect();
        let id = self.add_mesh(name, mesh, Material { base_color: Rgb::bytes(244, 236, 236), roughness: 0.1, ..Default::default() })?;
        self.set_colors(id, Some(colors))?;
        self.set_textures(id, TextureSet { blend: true, double_sided: true, clearcoat: 1.0, ..Default::default() })?;
        self.set_pickable(id, false);
        Ok(id)
    }

    /// Sets how an object is shaded (a skin's or a tiled material's per-vertex values must match its vertex count).
    pub fn set_shading(&mut self, id: ObjectId, shading: Shading) -> Result<()> {
        let revision = self.tick();
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        if let Shading::Skin(s) = &shading {
            if s.params.as_ref().is_some_and(|p| p.len() != object.mesh.positions.len()) {
                return Err(Error::Scene(format!("skin parameters for {} vertices on an object of {}", s.params.as_ref().map_or(0, |p| p.len()), object.mesh.positions.len())));
            }
        }
        if let Shading::Maps(m) = &shading {
            let n = object.mesh.positions.len();
            if m.rest.len() != n || m.shares.len() != n {
                return Err(Error::Scene(format!("a material's rest frame for {} vertices on an object of {n}", m.rest.len().min(m.shares.len()))));
            }
        }
        object.shading = shading;
        object.revision = revision;
        Ok(())
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    pub fn add_mesh(&mut self, name: &str, mesh: MeshData, material: Material) -> Result<ObjectId> {
        mesh.check()?;
        let mut mesh = mesh;
        if mesh.normals.len() != mesh.positions.len() {
            mesh.compute_normals();
        }
        let (id, revision) = (self.id(), self.tick());
        let object = Object { name: name.into(), mesh: Arc::new(mesh), transform: Mat4::IDENTITY, material, visible: true, pickable: true, skin: None, colors: None, shading: Shading::Standard, rig: None, revision, reshaped: 0, textures: None, patches: Arc::default(), dressed: 0 };
        self.objects.insert(id, object);
        Ok(id)
    }

    /// Adds a mesh that joints and morph targets move on the GPU. It shows its rest shape until `set_rig`.
    pub fn add_rigged(&mut self, name: &str, mesh: RigMesh, material: Material) -> Result<ObjectId> {
        Ok(self.add_ready(name, &ReadyRig::new(mesh)?, material))
    }

    /// Adds a rigged mesh that was made ready before, as `add_rigged` does, without copying it.
    pub fn add_ready(&mut self, name: &str, rig: &ReadyRig, material: Material) -> ObjectId {
        let (id, revision) = (self.id(), self.tick());
        let object = Object { name: name.into(), mesh: rig.mesh().clone(), transform: Mat4::IDENTITY, material, visible: true, pickable: true, skin: None, colors: None, shading: Shading::Standard, rig: Some(Rig::new(rig)), revision, reshaped: 0, textures: None, patches: Arc::default(), dressed: 0 };
        self.objects.insert(id, object);
        id
    }

    /// Poses a rigged object: one matrix per joint (its world matrix times its inverse bind matrix, in the object's
    /// space) and a weight per morph target (missing ones are 0). Nothing per vertex is done here or sent; the same
    /// pose again costs nothing.
    pub fn set_rig(&mut self, id: ObjectId, joints: Arc<Vec<Mat4>>, morphs: &[f32]) -> Result<()> {
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        let rig = object.rig.as_mut().ok_or_else(|| Error::Scene(format!("object {id} is not rigged")))?;
        if rig.set(joints, morphs)? {
            self.clock += 1;
            object.reshaped = self.clock;
        }
        Ok(())
    }

    /// A rigged object's positions as posed, in its own space, from the CPU twin of the GPU's work: for picking,
    /// cloth and exact bounds. Worked out once per pose. None for an object that is not rigged.
    pub fn rigged_positions(&self, id: ObjectId) -> Option<Vec<[f32; 3]>> {
        self.objects.get(&id).filter(|o| o.rig.is_some()).map(|o| o.positions().to_vec())
    }

    /// Adds mesh `mesh` of a form3d document at its rest shape; `pose` deforms it with frg-drive.
    pub fn add_skinned(&mut self, name: &str, document: Arc<Document>, mesh: usize, method: SkinMethod, material: Material) -> Result<ObjectId> {
        let source = document.meshes.get(mesh).ok_or_else(|| Error::Scene(format!("the document has no mesh {mesh}")))?;
        let data = MeshData::from_frg(source);
        let id = self.add_mesh(name, data, material)?;
        if let Some(o) = self.objects.get_mut(&id) {
            o.skin = Some(SkinBinding { document, mesh, method });
        }
        Ok(id)
    }

    /// Poses a skinned object: joint locals (as `frg_drive::rest_locals` gives them) and morph weights, evaluated
    /// by `frg_drive::preview::evaluate`. With `morph` None the document's drivers decide the weights.
    pub fn pose(&mut self, id: ObjectId, locals: &[Mat4], morph: Option<&[f32]>) -> Result<()> {
        let object = self.objects.get(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        let skin = object.skin.clone().ok_or_else(|| Error::Scene(format!("object {id} is not skinned")))?;
        let doc = skin.document.as_ref();
        let mut locals = locals.to_vec();
        let driven;
        let weights: &[f32] = match morph {
            Some(w) => w,
            None => {
                driven = frg_drive::apply(doc, &mut locals);
                driven.get(skin.mesh).map_or(&[], |w| w.as_slice())
            }
        };
        let evaluated = frg_drive::preview::evaluate(doc, &locals, weights, &skin.method.request(skin.mesh)).map_err(Error::Scene)?;
        self.set_shape(id, evaluated.positions, Some(evaluated.normals))
    }

    /// Replaces the positions (and normals, else they are recomputed) of an object with the same vertex count; only
    /// those are uploaded. On a rigged object (live cloth) they show until the next `set_rig`.
    pub fn set_shape(&mut self, id: ObjectId, positions: Vec<[f32; 3]>, normals: Option<Vec<[f32; 3]>>) -> Result<()> {
        let revision = self.tick();
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        if positions.len() != object.mesh.positions.len() {
            return Err(Error::Scene(format!("{} positions for an object of {} vertices", positions.len(), object.mesh.positions.len())));
        }
        let mesh = Arc::make_mut(&mut object.mesh);
        mesh.positions = positions;
        match normals {
            Some(n) if n.len() == mesh.positions.len() => mesh.normals = n,
            _ => mesh.compute_normals(),
        }
        if let Some(rig) = &mut object.rig {
            rig.live = false;
        }
        object.reshaped = revision;
        Ok(())
    }

    pub fn set_mesh(&mut self, id: ObjectId, mesh: MeshData) -> Result<()> {
        mesh.check()?;
        let revision = self.tick();
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        let mut mesh = mesh;
        if mesh.normals.len() != mesh.positions.len() {
            mesh.compute_normals();
        }
        if object.colors.as_ref().is_some_and(|c| c.len() != mesh.positions.len()) {
            object.colors = None;
        }
        if !object.patches.is_empty() && object.mesh.indices.len() != mesh.indices.len() {
            object.patches = Arc::default();
        }
        object.mesh = Arc::new(mesh);
        object.skin = None;
        object.rig = None;
        object.revision = revision;
        Ok(())
    }

    pub fn set_transform(&mut self, id: ObjectId, transform: Mat4) {
        if let Some(o) = self.objects.get_mut(&id) {
            o.transform = transform;
        }
    }

    pub fn set_material(&mut self, id: ObjectId, material: Material) {
        if let Some(o) = self.objects.get_mut(&id) {
            o.material = material;
        }
    }

    pub fn set_visible(&mut self, id: ObjectId, visible: bool) {
        if let Some(o) = self.objects.get_mut(&id) {
            o.visible = visible;
        }
    }

    pub fn set_pickable(&mut self, id: ObjectId, pickable: bool) {
        if let Some(o) = self.objects.get_mut(&id) {
            o.pickable = pickable;
        }
    }

    pub fn remove(&mut self, id: ObjectId) -> Option<Object> {
        self.selection.retain(|s| *s != id);
        if self.hover == Some(id) {
            self.hover = None;
        }
        self.objects.remove(&id)
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.get(&id)
    }

    pub fn objects(&self) -> impl Iterator<Item = (ObjectId, &Object)> {
        self.objects.iter().map(|(k, v)| (*k, v))
    }

    pub fn add_strands(&mut self, strips: Vec<Vec<[f32; 3]>>, root: Rgb, tip: Rgb) -> StrandsId {
        let (id, revision) = (self.id(), self.tick());
        self.strands.insert(id, Strands { strips: Arc::new(strips), root, tip, opacity: 1.0, transform: Mat4::IDENTITY, visible: true, fibres: None, budget: 0, rig: None, nudged: Vec::new(), revision });
        id
    }

    /// Adds hair fibres drawn as camera-facing strips, tapered by their radii and shaded from their colours, under
    /// a triangle budget (0 for none).
    pub fn add_fibres(&mut self, fibres: Fibres, budget: usize) -> Result<StrandsId> {
        fibres.check().map_err(Error::Scene)?;
        let (id, revision) = (self.id(), self.tick());
        let white = Rgb::new(1.0, 1.0, 1.0);
        self.strands.insert(id, Strands { strips: Arc::new(Vec::new()), root: white, tip: white, opacity: 1.0, transform: Mat4::IDENTITY, visible: true, fibres: Some(Arc::new(fibres)), budget, rig: None, nudged: Vec::new(), revision });
        Ok(id)
    }

    /// Replaces the fibres of a fibre strands set (a new pose or groom) and its budget.
    pub fn set_fibres(&mut self, id: StrandsId, fibres: Fibres, budget: usize) -> Result<()> {
        fibres.check().map_err(Error::Scene)?;
        let revision = self.tick();
        let s = self.strands.get_mut(&id).ok_or_else(|| Error::Scene(format!("there are no strands {id}")))?;
        s.fibres = Some(Arc::new(fibres));
        s.budget = budget;
        s.nudged = Vec::new();
        s.revision = revision;
        Ok(())
    }

    /// Moves and colours some fibres of a set where they are, as a brush does on every frame: `which` names them,
    /// `points` and `colors` (None keeps the colours) hold all the points of each, one fibre after the other. Their
    /// number, order and shade stay as they were built, so only these fibres are sent; `set_fibres` makes it exact.
    pub fn nudge_fibres(&mut self, id: StrandsId, which: &[u32], points: &[[f32; 3]], colors: Option<&[[f32; 3]]>) -> Result<()> {
        let revision = self.tick();
        let s = self.strands.get_mut(&id).ok_or_else(|| Error::Scene(format!("there are no strands {id}")))?;
        let f = Arc::make_mut(s.fibres.as_mut().ok_or_else(|| Error::Scene(format!("the strands {id} are not fibres")))?);
        if let Some(w) = which.iter().find(|w| **w as usize >= f.counts.len()) {
            return Err(Error::Scene(format!("there is no fibre {w}")));
        }
        let total: usize = which.iter().map(|w| f.counts[*w as usize] as usize).sum();
        if points.len() != total || colors.is_some_and(|c| c.len() != total) {
            return Err(Error::Scene(format!("{} fibres of {total} points with {} positions", which.len(), points.len())));
        }
        let mut starts = Vec::with_capacity(f.counts.len());
        let mut at = 0usize;
        for c in &f.counts {
            starts.push(at);
            at += *c as usize;
        }
        let mut from = 0usize;
        for w in which {
            let (to, n) = (starts[*w as usize], f.counts[*w as usize] as usize);
            f.points[to..to + n].copy_from_slice(&points[from..from + n]);
            if let Some(c) = colors {
                f.colors[to..to + n].copy_from_slice(&c[from..from + n]);
            }
            from += n;
        }
        if s.nudged.len() + which.len() > NUDGES_KEPT {
            s.nudged = Vec::new();
            s.revision = revision;
        } else {
            s.nudged.extend_from_slice(which);
        }
        Ok(())
    }

    pub fn set_strips(&mut self, id: StrandsId, strips: Vec<Vec<[f32; 3]>>) {
        let revision = self.tick();
        if let Some(s) = self.strands.get_mut(&id) {
            s.strips = Arc::new(strips);
            s.revision = revision;
        }
    }

    /// Changes how strands look or where they sit; the segments are rebuilt on the next frame.
    pub fn set_strands_look(&mut self, id: StrandsId, root: Rgb, tip: Rgb, opacity: f32, transform: Mat4, visible: bool) {
        let revision = self.tick();
        if let Some(s) = self.strands.get_mut(&id) {
            (s.root, s.tip, s.opacity, s.transform, s.visible, s.revision) = (root, tip, opacity, transform, visible, revision);
        }
    }

    /// Makes strands follow a rigged object's joint (they move by the matrix its skin moves by, so build them on the
    /// object at rest, in its own space) or a transform of the app's own; None leaves them where they were built.
    /// Hair fibres are not built again: moving them sends one small matrix.
    pub fn set_strands_rig(&mut self, id: StrandsId, rig: Option<StrandsRig>) -> Result<()> {
        if let Some(StrandsRig::Joint { object, .. }) = rig {
            if self.objects.get(&object).is_none_or(|o| o.rig.is_none()) {
                return Err(Error::Scene(format!("object {object} is not rigged")));
            }
        }
        let s = self.strands.get_mut(&id).ok_or_else(|| Error::Scene(format!("there are no strands {id}")))?;
        s.rig = rig;
        Ok(())
    }

    /// Where a strands set's rig has moved it, on top of its own transform.
    pub fn strands_moved(&self, strands: &Strands) -> Mat4 {
        match strands.rig {
            None => Mat4::IDENTITY,
            Some(StrandsRig::Moved(m)) => m,
            Some(StrandsRig::Joint { object, joint }) => self.objects.get(&object).and_then(|o| Some(o.transform * o.rig.as_ref()?.joint(joint)?)).unwrap_or(Mat4::IDENTITY),
        }
    }

    pub fn remove_strands(&mut self, id: StrandsId) -> Option<Strands> {
        self.strands.remove(&id)
    }

    pub fn strands(&self) -> impl Iterator<Item = (StrandsId, &Strands)> {
        self.strands.iter().map(|(k, v)| (*k, v))
    }

    pub fn select(&mut self, ids: &[ObjectId]) {
        self.selection = ids.iter().copied().filter(|i| self.objects.contains_key(i)).collect();
    }

    pub fn selection(&self) -> &[ObjectId] {
        &self.selection
    }

    pub fn is_selected(&self, id: ObjectId) -> bool {
        self.selection.contains(&id)
    }

    pub fn set_hover(&mut self, id: Option<ObjectId>) {
        self.hover = id.filter(|i| self.objects.contains_key(i));
    }

    pub fn hover(&self) -> Option<ObjectId> {
        self.hover
    }

    /// The box around the visible objects and strands, or around the selection when `selected_only`.
    pub fn bounds(&self, selected_only: bool) -> Option<Bounds> {
        let objects = self.objects.iter().filter(|(id, o)| o.visible && (!selected_only || self.selection.contains(id))).filter_map(|(_, o)| o.world_bounds());
        let strands = self.strands.values().filter(|s| s.visible && !selected_only).filter_map(|s| {
            let fibre_points = s.fibres.as_ref().map_or(&[][..], |f| f.points.as_slice());
            let place = self.strands_moved(s) * s.transform;
            let pts: Vec<[f32; 3]> = s.strips.iter().flatten().chain(fibre_points.iter()).map(|p| place.transform_point3(Vec3::from(*p)).to_array()).collect();
            Bounds::of_points(&pts)
        });
        objects.chain(strands).reduce(Bounds::union)
    }
}
