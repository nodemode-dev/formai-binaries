use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use frg_core::Document;
use glam::{Mat4, Vec3};

use crate::color::Rgb;
use crate::look::Shading;
use crate::ribbon::Fibres;
use crate::mesh::{Bounds, MeshData};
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
    pub(crate) revision: u64,
}

impl Object {
    pub fn world_bounds(&self) -> Option<Bounds> {
        self.mesh.bounds().map(|b| b.transformed(&self.transform))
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
    pub(crate) revision: u64,
}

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
    selection: Vec<ObjectId>,
    hover: Option<ObjectId>,
    next: u32,
    clock: u64,
    uid: u64,
}

impl Default for Scene {
    fn default() -> Self {
        Scene { objects: BTreeMap::new(), strands: BTreeMap::new(), selection: Vec::new(), hover: None, next: 0, clock: 0, uid: scene_uid() }
    }
}

impl Clone for Scene {
    fn clone(&self) -> Self {
        Scene { objects: self.objects.clone(), strands: self.strands.clone(), selection: self.selection.clone(), hover: self.hover, next: self.next, clock: self.clock, uid: scene_uid() }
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
        let revision = self.tick();
        let object = self.objects.get_mut(&id).ok_or_else(|| Error::Scene(format!("there is no object {id}")))?;
        if let Some(c) = &colors {
            if c.len() != object.mesh.positions.len() {
                return Err(Error::Scene(format!("{} colours for an object of {} vertices", c.len(), object.mesh.positions.len())));
            }
        }
        object.colors = colors.map(Arc::new);
        object.revision = revision;
        Ok(())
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
        let object = Object { name: name.into(), mesh: Arc::new(mesh), transform: Mat4::IDENTITY, material, visible: true, pickable: true, skin: None, colors: None, shading: Shading::Standard, revision };
        self.objects.insert(id, object);
        Ok(id)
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

    /// Replaces the positions (and normals, else they are recomputed) of an object with the same vertex count.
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
        object.revision = revision;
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
        object.mesh = Arc::new(mesh);
        object.skin = None;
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
        self.strands.insert(id, Strands { strips: Arc::new(strips), root, tip, opacity: 1.0, transform: Mat4::IDENTITY, visible: true, fibres: None, budget: 0, revision });
        id
    }

    /// Adds hair fibres drawn as camera-facing strips, tapered by their radii and shaded from their colours, under
    /// a triangle budget (0 for none).
    pub fn add_fibres(&mut self, fibres: Fibres, budget: usize) -> Result<StrandsId> {
        fibres.check().map_err(Error::Scene)?;
        let (id, revision) = (self.id(), self.tick());
        let white = Rgb::new(1.0, 1.0, 1.0);
        self.strands.insert(id, Strands { strips: Arc::new(Vec::new()), root: white, tip: white, opacity: 1.0, transform: Mat4::IDENTITY, visible: true, fibres: Some(Arc::new(fibres)), budget, revision });
        Ok(id)
    }

    /// Replaces the fibres of a fibre strands set (a new pose or groom) and its budget.
    pub fn set_fibres(&mut self, id: StrandsId, fibres: Fibres, budget: usize) -> Result<()> {
        fibres.check().map_err(Error::Scene)?;
        let revision = self.tick();
        let s = self.strands.get_mut(&id).ok_or_else(|| Error::Scene(format!("there are no strands {id}")))?;
        s.fibres = Some(Arc::new(fibres));
        s.budget = budget;
        s.revision = revision;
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
            let pts: Vec<[f32; 3]> = s.strips.iter().flatten().chain(fibre_points.iter()).map(|p| s.transform.transform_point3(Vec3::from(*p)).to_array()).collect();
            Bounds::of_points(&pts)
        });
        objects.chain(strands).reduce(Bounds::union)
    }
}
