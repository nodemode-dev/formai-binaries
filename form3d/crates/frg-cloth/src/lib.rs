//! Live cloth for form3d bodies. Bytes and values in and out; no I/O.

#![forbid(unsafe_code)]

mod fabric;
mod grab;
mod piece;
mod sheet;
mod surface;

use glam::Vec3A;
use serde::{Deserialize, Serialize};

pub use fabric::Fabric;
use grab::Grab;
use piece::Piece;
use surface::Surface;

#[derive(Clone, Debug, Default)]
pub struct Garment {
    pub id: String,
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub fabric: Fabric,
    pub layer: u8,
    /// One value a point, 0 free cloth to 1 on the skinned target. Empty means all free.
    pub hold: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub positions: &'a [[f32; 3]],
    pub triangles: &'a [[u32; 3]],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub budget_vertices: usize,
    pub substeps: u32,
    pub iterations: u32,
    pub gravity: [f32; 3],
    pub wind: [f32; 3],
    pub self_contact: bool,
    pub ground: Option<f32>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { budget_vertices: 2500, substeps: 2, iterations: 40, gravity: [0.0, -9.81, 0.0], wind: [0.0; 3], self_contact: false, ground: None }
    }
}

/// What one step did. `crossings` and `deepest_mm` count drawn points still under the skin after the step.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub crossings: u32,
    pub deepest_mm: f32,
    pub max_stretch: f32,
    pub energy: f32,
    pub iterations: u32,
    pub slipped: Vec<u32>,
}

pub struct Cloth {
    pieces: Vec<Piece>,
    body: Surface,
    body_shape: (usize, usize),
    settings: Settings,
    grabs: Vec<Grab>,
    next: u32,
    started: bool,
}

fn surface_of(body: &Body) -> Result<Surface, String> {
    if body.positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err("The body has a point with no valid position.".into());
    }
    let s = Surface::new(body.positions, body.triangles);
    if s.tris.is_empty() {
        return Err("The body has no triangles.".into());
    }
    Ok(s)
}

impl Cloth {
    /// The body and every garment in one shared rest pose, in metres, Y up.
    pub fn new(garments: &[Garment], body: &Body, settings: Settings) -> Result<Cloth, String> {
        let surface = surface_of(body)?;
        let areas: Vec<f32> = garments.iter().map(sheet::drawn_area).collect();
        let total = areas.iter().sum::<f32>().max(1e-9);
        let budget = settings.budget_vertices.clamp(50, 40_000) as f32;
        let mut pieces = Vec::with_capacity(garments.len());
        for (g, a) in garments.iter().zip(&areas) {
            let count = ((budget * a / total).round() as usize).max(24);
            let (s, d) = sheet::build(g, &surface, count)?;
            pieces.push(Piece::new(s, d, g.fabric.safe(), g.layer));
        }
        Ok(Cloth { pieces, body: surface, body_shape: (body.positions.len(), body.triangles.len()), settings, grabs: Vec::new(), next: 1, started: false })
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Everything but `budget_vertices` takes effect at once.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = Settings { budget_vertices: self.settings.budget_vertices, ..settings };
    }

    /// Targets: each garment skinned to the pose, in the order of `new`, with all its points.
    pub fn step(&mut self, body: &Body, targets: &[&[[f32; 3]]], dt: f32) -> Report {
        let mut report = Report::default();
        if (body.positions.len(), body.triangles.len()) != self.body_shape || body.positions.iter().flatten().any(|v| !v.is_finite()) || !dt.is_finite() {
            return report;
        }
        self.body.aim(body.positions);
        if !self.started {
            self.body.hold_still();
            self.started = true;
        }
        self.body.fit();
        self.body.sweep(1.0);
        for (k, p) in self.pieces.iter_mut().enumerate() {
            let goal: &[[f32; 3]] = match targets.get(k) {
                Some(t) if t.len() == p.drawn.to_weld.len() && t.iter().flatten().all(|v| v.is_finite()) => t,
                _ => &[],
            };
            if !goal.is_empty() {
                p.aim(goal);
            }
            p.x.copy_from_slice(&p.target);
            for g in self.grabs.iter().filter(|g| g.piece == k) {
                for &(i, w, _) in &g.patch {
                    p.x[i as usize] += (g.to - g.from) * w;
                }
            }
            p.frames();
            p.embed(goal);
            let (left, deep) = p.clear(&self.body, self.settings.ground);
            report.crossings += left;
            report.deepest_mm = report.deepest_mm.max(deep * 1000.0);
            p.publish();
        }
        report
    }

    /// All points of the garment as it was given, after the step.
    pub fn positions(&self, garment: usize) -> &[[f32; 3]] {
        self.pieces.get(garment).map_or(&[], |p| &p.out)
    }

    pub fn normals(&self, garment: usize) -> &[[f32; 3]] {
        self.pieces.get(garment).map_or(&[], |p| &p.out_n)
    }

    pub fn vertices(&self) -> usize {
        self.pieces.iter().map(|p| p.x.len()).sum()
    }

    /// Takes hold of the cloth. Returns 0 when there is no such garment or triangle.
    pub fn grab(&mut self, garment: usize, triangle: usize, at: [f32; 3], radius_m: f32) -> u32 {
        let Some(p) = self.pieces.get(garment) else { return 0 };
        let at = Vec3A::from_array(at);
        let Some((start, share)) = p.anchor(triangle, at) else { return 0 };
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        let mut g = Grab { id, piece: garment, start, share, from: at, to: at, hand: at, radius: radius_m.clamp(0.005, 0.5), patch: Vec::new(), pinned: None, strain: 0.0 };
        g.gather(p);
        self.grabs.push(g);
        id
    }

    pub fn drag(&mut self, grab: u32, to: [f32; 3]) {
        if to.iter().all(|v| v.is_finite()) {
            if let Some(g) = self.grabs.iter_mut().find(|g| g.id == grab) {
                g.to = Vec3A::from_array(to);
                g.pinned = None;
            }
        }
    }

    pub fn set_radius(&mut self, grab: u32, radius_m: f32) {
        if let Some(g) = self.grabs.iter_mut().find(|g| g.id == grab) {
            g.radius = radius_m.clamp(0.005, 0.5);
            g.gather(&self.pieces[g.piece]);
        }
    }

    /// Keeps the patch where it is held, riding on the skinned target under it.
    pub fn pin(&mut self, grab: u32) {
        if let Some(g) = self.grabs.iter_mut().find(|g| g.id == grab) {
            let p = &self.pieces[g.piece];
            let i = g.start[0] as usize;
            g.pinned = Some((g.start[0], p.turn[i].transpose() * (g.to - p.target[i])));
        }
    }

    pub fn release(&mut self, grab: u32) {
        self.grabs.retain(|g| g.id != grab);
    }

    /// The drawn points a grab at this place would move, with how much each follows, 0 to 1.
    pub fn patch(&self, garment: usize, at: [f32; 3], radius_m: f32) -> Vec<(u32, f32)> {
        let Some(p) = self.pieces.get(garment) else { return Vec::new() };
        p.patch(Vec3A::from_array(at), radius_m.clamp(0.005, 0.5))
    }

    pub fn snapshot(&self) -> Vec<Vec<[f32; 3]>> {
        self.pieces.iter().map(|p| p.x.iter().chain(&p.v).map(|q| q.to_array()).collect()).collect()
    }

    /// Takes a snapshot of this cloth, or one list of drawn points a garment.
    pub fn restore(&mut self, s: &[Vec<[f32; 3]>]) {
        for (p, s) in self.pieces.iter_mut().zip(s) {
            p.restore(s);
            p.clear(&self.body, self.settings.ground);
            p.publish();
        }
        self.grabs.clear();
    }
}
