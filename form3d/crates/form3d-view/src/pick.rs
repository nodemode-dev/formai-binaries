use glam::{Mat4, Vec3};

use crate::camera::Ray;
use crate::mesh::MeshData;
use crate::scene::ObjectId;

/// What lies under a viewport pixel: the object, its triangle, the world point and its distance along the ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub object: ObjectId,
    pub triangle: u32,
    pub position: [f32; 3],
    pub distance: f32,
}

fn hit(ray: &Ray, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = ray.direction.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = ray.origin - a;
    let u = s.dot(p) * inv;
    if !(-1e-4..=1.0 + 1e-4).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = ray.direction.dot(q) * inv;
    if v < -1e-4 || u + v > 1.0 + 1e-4 {
        return None;
    }
    Some(e2.dot(q) * inv)
}

/// The triangle of `mesh` (placed by `model`) that the depth pass saw at `distance` along `ray`: the ray hit
/// nearest that distance, else the triangle whose centre is nearest the depth point (a pixel on a silhouette).
pub(crate) fn triangle(mesh: &MeshData, model: &Mat4, ray: &Ray, distance: f32) -> Option<u32> {
    let world: Vec<Vec3> = mesh.positions.iter().map(|p| model.transform_point3(Vec3::from(*p))).collect();
    let point = ray.origin + ray.direction * distance;
    let mut best_hit: Option<(f32, u32)> = None;
    let mut best_near: Option<(f32, u32)> = None;
    for (i, t) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let (Some(a), Some(b), Some(c)) = (world.get(t[0] as usize), world.get(t[1] as usize), world.get(t[2] as usize)) else { continue };
        if let Some(d) = hit(ray, *a, *b, *c) {
            let gap = (d - distance).abs();
            if best_hit.is_none_or(|(g, _)| gap < g) {
                best_hit = Some((gap, i as u32));
            }
        }
        let gap = ((*a + *b + *c) / 3.0).distance_squared(point);
        if best_near.is_none_or(|(g, _)| gap < g) {
            best_near = Some((gap, i as u32));
        }
    }
    best_hit.or(best_near).map(|(_, i)| i)
}
