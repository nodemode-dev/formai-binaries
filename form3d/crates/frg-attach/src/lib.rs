//! Accessories on a body: glasses, jewellery, hats and the like bound rigidly to a joint, or to a surface point by a
//! triangle's barycentric frame, with offsets that survive shape and pose changes.
#![forbid(unsafe_code)]

use glam::{Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

pub const FORMAT: u32 = 1;

/// The posed body an accessory follows: joint names and world matrices, and the welded mesh (positions, optional
/// normals, triangle indices), all in the same space (frg-body's `Evaluated`, or any skinned mesh).
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub joint_names: &'a [String],
    pub joints: &'a [Mat4],
    pub positions: &'a [[f32; 3]],
    pub normals: Option<&'a [[f32; 3]]>,
    pub indices: &'a [u32],
}

/// What an accessory is bound to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Binding {
    /// A joint's world frame. `keep_size` drops the joint's scale, so the accessory keeps its size when the body's
    /// height pin changes.
    Joint {
        joint: String,
        #[serde(default)]
        keep_size: bool,
    },
    /// A point on a triangle by barycentric coordinates, in the frame of that triangle: x along its first edge, y
    /// along its (interpolated) normal. `follow_scale` scales the offset with the triangle's size against
    /// `rest_size`, the size when it was bound, so a ring grows with a fuller finger.
    Surface {
        triangle: u32,
        bary: [f32; 3],
        #[serde(default)]
        follow_scale: bool,
        #[serde(default)]
        rest_size: f32,
    },
}

/// A transform in the binding's frame: translation, rotation (x, y, z, w), scale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Offset {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Default for Offset {
    fn default() -> Self {
        Offset { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] }
    }
}

impl Offset {
    pub fn matrix(&self) -> Mat4 {
        let q = Quat::from_array(self.rotation);
        let q = if q.length_squared() > 1e-12 { q.normalize() } else { Quat::IDENTITY };
        Mat4::from_scale_rotation_translation(Vec3::from(self.scale), q, Vec3::from(self.translation))
    }

    pub fn from_matrix(m: Mat4) -> Offset {
        let (s, r, t) = m.to_scale_rotation_translation();
        Offset { translation: t.to_array(), rotation: r.normalize().to_array(), scale: s.to_array() }
    }
}

/// An accessory's binding and its offset in the binding's frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub binding: Binding,
    #[serde(default)]
    pub offset: Offset,
}

/// A set of attachments as stored with a character, versioned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Set {
    #[serde(default = "format")]
    pub format: u32,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

impl Default for Set {
    fn default() -> Self {
        Set { format: FORMAT, attachments: Vec::new() }
    }
}

fn format() -> u32 {
    FORMAT
}

impl Set {
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&Set { format: FORMAT, attachments: self.attachments.clone() }).unwrap_or_default()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Set, String> {
        let s: Set = serde_json::from_slice(bytes).map_err(|e| format!("not an attachment set: {e}"))?;
        if s.format > FORMAT {
            return Err(format!("attachment format {} is newer than this build reads ({FORMAT})", s.format));
        }
        Ok(s)
    }

    /// Every attachment's world matrix, in order.
    pub fn place(&self, ctx: &Context) -> Result<Vec<Mat4>, String> {
        self.attachments.iter().map(|a| a.place(ctx)).collect()
    }
}

fn vertex(ctx: &Context, i: u32) -> Result<Vec3, String> {
    ctx.positions.get(i as usize).map(|p| Vec3::from(*p)).ok_or_else(|| format!("vertex {i} is outside the mesh"))
}

fn corners(ctx: &Context, t: u32) -> Result<[u32; 3], String> {
    let at = t as usize * 3;
    let tri = ctx.indices.get(at..at + 3).ok_or_else(|| format!("triangle {t} is outside the mesh"))?;
    Ok([tri[0], tri[1], tri[2]])
}

/// A triangle's frame at a barycentric point (x along the first edge, y along the normal, z = x cross y) and its
/// size (the square root of its area).
pub fn surface_frame(ctx: &Context, triangle: u32, bary: [f32; 3]) -> Result<(Mat4, f32), String> {
    let c = corners(ctx, triangle)?;
    let (a, b, d) = (vertex(ctx, c[0])?, vertex(ctx, c[1])?, vertex(ctx, c[2])?);
    let p = a * bary[0] + b * bary[1] + d * bary[2];
    let face = (b - a).cross(d - a);
    let size = (face.length() * 0.5).sqrt();
    let mut n = face.try_normalize().ok_or_else(|| format!("triangle {triangle} has no area"))?;
    if let Some(normals) = ctx.normals {
        let get = |i: u32| normals.get(i as usize).map(|v| Vec3::from(*v)).unwrap_or(Vec3::ZERO);
        let smooth = get(c[0]) * bary[0] + get(c[1]) * bary[1] + get(c[2]) * bary[2];
        if let Some(s) = smooth.try_normalize().filter(|s| s.dot(n) > 0.0) {
            n = s;
        }
    }
    let edge = b - a;
    let x = (edge - n * n.dot(edge)).try_normalize().ok_or_else(|| format!("triangle {triangle} has no edge across its normal"))?;
    let z = x.cross(n);
    let frame = Mat4::from_cols(x.extend(0.0), n.extend(0.0), z.extend(0.0), p.extend(1.0));
    Ok((frame, size))
}

/// The closest point to `p` on triangle (a, b, c), as barycentric coordinates.
pub fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    [1.0 - v - w, v, w]
}

/// The triangle nearest to `p` and the barycentric coordinates of the closest point on it.
pub fn nearest_triangle(ctx: &Context, p: Vec3) -> Result<(u32, [f32; 3]), String> {
    let mut best: Option<(f32, u32, [f32; 3])> = None;
    for t in 0..(ctx.indices.len() / 3) as u32 {
        let c = corners(ctx, t)?;
        let (a, b, d) = (vertex(ctx, c[0])?, vertex(ctx, c[1])?, vertex(ctx, c[2])?);
        if (b - a).cross(d - a).length_squared() <= 0.0 {
            continue;
        }
        let w = closest_on_triangle(p, a, b, d);
        let q = a * w[0] + b * w[1] + d * w[2];
        let dist = (q - p).length_squared();
        if best.is_none_or(|x| dist < x.0) {
            best = Some((dist, t, w));
        }
    }
    best.map(|b| (b.1, b.2)).ok_or_else(|| "the mesh has no triangles".to_string())
}

fn joint_frame(ctx: &Context, joint: &str, keep_size: bool) -> Result<Mat4, String> {
    let j = ctx.joint_names.iter().position(|n| n == joint).ok_or_else(|| format!("the body has no joint {joint}"))?;
    let m = *ctx.joints.get(j).ok_or_else(|| format!("joint {joint} has no matrix"))?;
    if keep_size {
        let (_, r, t) = m.to_scale_rotation_translation();
        Ok(Mat4::from_rotation_translation(r, t))
    } else {
        Ok(m)
    }
}

impl Attachment {
    /// Binds an object placed at `object` (world) rigidly to a joint, keeping where it is now.
    pub fn to_joint(ctx: &Context, name: &str, joint: &str, object: Mat4, keep_size: bool) -> Result<Attachment, String> {
        let frame = joint_frame(ctx, joint, keep_size)?;
        Ok(Attachment { name: name.to_string(), binding: Binding::Joint { joint: joint.to_string(), keep_size }, offset: Offset::from_matrix(frame.inverse() * object) })
    }

    /// Binds an object placed at `object` (world) to the surface point nearest to `point`, keeping where it is now.
    pub fn to_surface(ctx: &Context, name: &str, point: Vec3, object: Mat4, follow_scale: bool) -> Result<Attachment, String> {
        let (triangle, bary) = nearest_triangle(ctx, point)?;
        let (frame, size) = surface_frame(ctx, triangle, bary)?;
        Ok(Attachment {
            name: name.to_string(),
            binding: Binding::Surface { triangle, bary, follow_scale, rest_size: size },
            offset: Offset::from_matrix(frame.inverse() * object),
        })
    }

    /// The binding's world frame on a posed body (the size factor folded in for a surface that follows scale).
    pub fn frame(&self, ctx: &Context) -> Result<Mat4, String> {
        match &self.binding {
            Binding::Joint { joint, keep_size } => joint_frame(ctx, joint, *keep_size),
            Binding::Surface { triangle, bary, follow_scale, rest_size } => {
                let (frame, size) = surface_frame(ctx, *triangle, *bary)?;
                if *follow_scale && *rest_size > 0.0 {
                    Ok(frame * Mat4::from_scale(Vec3::splat(size / rest_size)))
                } else {
                    Ok(frame)
                }
            }
        }
    }

    /// The accessory's world matrix on a posed body.
    pub fn place(&self, ctx: &Context) -> Result<Mat4, String> {
        Ok(self.frame(ctx)? * self.offset.matrix())
    }

    /// The accessory's own points (in its object space) moved onto the posed body.
    pub fn place_points(&self, ctx: &Context, points: &[[f32; 3]]) -> Result<Vec<[f32; 3]>, String> {
        let m = self.place(ctx)?;
        Ok(points.iter().map(|p| m.transform_point3(Vec3::from(*p)).to_array()).collect())
    }

    /// The accessory's own normals turned onto the posed body (by the inverse transpose, so scale stays correct).
    pub fn place_normals(&self, ctx: &Context, normals: &[[f32; 3]]) -> Result<Vec<[f32; 3]>, String> {
        let m = Mat3::from_mat4(self.place(ctx)?).inverse().transpose();
        Ok(normals.iter().map(|n| (m * Vec3::from(*n)).try_normalize().unwrap_or(Vec3::Y).to_array()).collect())
    }
}
