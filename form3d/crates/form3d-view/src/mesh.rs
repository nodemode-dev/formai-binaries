use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec3};

use crate::{Error, Result};

/// An axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn of_points<'a>(points: impl IntoIterator<Item = &'a [f32; 3]>) -> Option<Bounds> {
        let mut it = points.into_iter().map(|p| Vec3::from(*p)).filter(|p| p.is_finite());
        let first = it.next()?;
        Some(it.fold(Bounds { min: first, max: first }, |b, p| Bounds { min: b.min.min(p), max: b.max.max(p) }))
    }

    pub fn union(self, other: Bounds) -> Bounds {
        Bounds { min: self.min.min(other.min), max: self.max.max(other.max) }
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn radius(&self) -> f32 {
        (self.max - self.min).length() * 0.5
    }

    pub fn transformed(&self, m: &Mat4) -> Bounds {
        let corners = (0..8).map(|i| {
            let pick = |bit: u32, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
            m.transform_point3(Vec3::new(pick(1, self.min.x, self.max.x), pick(2, self.min.y, self.max.y), pick(4, self.min.z, self.max.z))).to_array()
        });
        let pts: Vec<[f32; 3]> = corners.collect();
        Bounds::of_points(&pts).unwrap_or(*self)
    }
}

/// A triangle mesh: positions, normals, UVs (optional) and triangle indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    /// The rest shape of a form3d document mesh.
    pub fn from_frg(mesh: &frg_core::Mesh) -> MeshData {
        let mut out = MeshData { positions: mesh.positions.clone(), normals: mesh.normals.clone(), uvs: mesh.uvs.clone(), indices: mesh.indices.clone() };
        if out.normals.len() != out.positions.len() {
            out.compute_normals();
        }
        out
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::of_points(&self.positions)
    }

    pub fn check(&self) -> Result<()> {
        let n = self.positions.len();
        if !self.indices.len().is_multiple_of(3) {
            return Err(Error::Scene(format!("{} indices is not a whole number of triangles", self.indices.len())));
        }
        if let Some(bad) = self.indices.iter().find(|i| **i as usize >= n) {
            return Err(Error::Scene(format!("index {bad} is past the {n} vertices")));
        }
        if !self.normals.is_empty() && self.normals.len() != n {
            return Err(Error::Scene(format!("{} normals for {n} vertices", self.normals.len())));
        }
        if !self.uvs.is_empty() && self.uvs.len() != n {
            return Err(Error::Scene(format!("{} UVs for {n} vertices", self.uvs.len())));
        }
        Ok(())
    }

    /// Area-weighted smooth normals.
    pub fn compute_normals(&mut self) {
        let mut acc = vec![Vec3::ZERO; self.positions.len()];
        for t in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
            let (Some(pa), Some(pb), Some(pc)) = (self.positions.get(a), self.positions.get(b), self.positions.get(c)) else { continue };
            let n = (Vec3::from(*pb) - Vec3::from(*pa)).cross(Vec3::from(*pc) - Vec3::from(*pa));
            for i in [a, b, c] {
                acc[i] += n;
            }
        }
        self.normals = acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array()).collect();
    }

    /// The line of tears that lies where an eyelid meets the eye: a narrow strip along `rim` (the points of one
    /// eyelid opening in order, upper and lower lid as one loop), hollow in its section, from the lid's edge down onto
    /// an eyeball of `radius` round `centre`. `width` is how far it reaches over the eye, about 0.0006 m on a person.
    /// The same number of points gives the same vertices, so a blink needs only new positions.
    pub fn tear_line(rim: &[[f32; 3]], centre: [f32; 3], radius: f32, width: f32) -> MeshData {
        const ACROSS: usize = 5;
        let n = if rim.len() > 1 && rim.first() == rim.last() { rim.len() - 1 } else { rim.len() };
        let mut m = MeshData::default();
        if n < 3 {
            return m;
        }
        let c = Vec3::from(centre);
        let middle = rim[..n].iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / n as f32;
        for (i, p) in rim[..n].iter().enumerate() {
            let p = Vec3::from(*p);
            let out = (p - c).try_normalize().unwrap_or(Vec3::Z);
            let along = Vec3::from(rim[(i + 1) % n]) - Vec3::from(rim[(i + n - 1) % n]);
            let over = along.cross(out).try_normalize().unwrap_or(Vec3::Y);
            let over = if over.dot(middle - p) < 0.0 { -over } else { over };
            let film = radius + width * 0.05;
            let top = c + out * p.distance(c).max(film + width * 0.5);
            let corner = c + out * film;
            let foot = c + (corner + over * width - c).normalize() * film;
            for k in 0..ACROSS {
                let t = k as f32 / (ACROSS - 1) as f32;
                let at = top * ((1.0 - t) * (1.0 - t)) + corner * (2.0 * t * (1.0 - t)) + foot * (t * t);
                let slope = (corner - top) * (1.0 - t) + (foot - corner) * t;
                let bend = (slope - along * (slope.dot(along) / along.length_squared().max(1e-20))).normalize_or_zero();
                let normal = out * bend.dot(over) - over * bend.dot(out);
                m.positions.push(at.to_array());
                m.normals.push(normal.try_normalize().unwrap_or(out).to_array());
                m.uvs.push([i as f32 / n as f32, t]);
            }
        }
        let row = ACROSS as u32;
        for i in 0..n as u32 {
            let (a, b) = (i * row, (i + 1) % n as u32 * row);
            for k in 0..row - 1 {
                m.indices.extend_from_slice(&[a + k, b + k, a + k + 1, a + k + 1, b + k, b + k + 1]);
            }
        }
        m
    }

    pub fn uv_sphere(radius: f32, segments: u32, rings: u32) -> MeshData {
        let (segments, rings) = (segments.max(3), rings.max(2));
        let mut m = MeshData::default();
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * PI;
            for s in 0..=segments {
                let u = s as f32 / segments as f32;
                let theta = u * TAU;
                let n = Vec3::new(phi.sin() * theta.sin(), phi.cos(), phi.sin() * theta.cos());
                m.positions.push((n * radius).to_array());
                m.normals.push(n.to_array());
                m.uvs.push([u, v]);
            }
        }
        let row = segments + 1;
        for r in 0..rings {
            for s in 0..segments {
                let (a, b) = (r * row + s, (r + 1) * row + s);
                m.indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
        m
    }

    pub fn cuboid(half: [f32; 3]) -> MeshData {
        let h = Vec3::from(half);
        let mut m = MeshData::default();
        let faces = [(Vec3::X, Vec3::Z), (Vec3::NEG_X, Vec3::NEG_Z), (Vec3::Y, Vec3::X), (Vec3::NEG_Y, Vec3::X), (Vec3::Z, Vec3::NEG_X), (Vec3::NEG_Z, Vec3::X)];
        for (n, t) in faces {
            let b = n.cross(t);
            let base = m.positions.len() as u32;
            for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let p = n + t * (1.0 - 2.0 * u) * -1.0 + b * (2.0 * v - 1.0);
                m.positions.push((p * h).to_array());
                m.normals.push(n.to_array());
                m.uvs.push([u, v]);
            }
            m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        m
    }

    /// An open tube along +y from 0 to `height`, `rings` bands high, for limbs and props.
    pub fn tube(radius: f32, height: f32, segments: u32, rings: u32) -> MeshData {
        let (segments, rings) = (segments.max(3), rings.max(1));
        let mut m = MeshData::default();
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            for s in 0..=segments {
                let u = s as f32 / segments as f32;
                let (sin, cos) = (u * TAU).sin_cos();
                m.positions.push([radius * sin, v * height, radius * cos]);
                m.normals.push([sin, 0.0, cos]);
                m.uvs.push([u, v]);
            }
        }
        let row = segments + 1;
        for r in 0..rings {
            for s in 0..segments {
                let (a, b) = (r * row + s, (r + 1) * row + s);
                m.indices.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
            }
        }
        m
    }
}
