//! Live cloth for form3d bodies. Bytes and values in and out; no I/O.

#![forbid(unsafe_code)]

macro_rules! tick {
    ($n:expr) => {
        crate::lap($n)
    };
}

#[doc(hidden)]
pub mod bench;
mod fabric;
mod grab;
mod piece;
mod sheet;
mod solve;
mod surface;

use glam::Vec3A;
use serde::{Deserialize, Serialize};

use bench::{lap, tune};
pub use fabric::Fabric;
use grab::Grab;
use piece::Piece;
use solve::{Other, Solver, Step};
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
        Settings { budget_vertices: 2500, substeps: 2, iterations: 24, gravity: [0.0, -9.81, 0.0], wind: [0.0; 3], self_contact: false, ground: None }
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

const JUMP: f32 = 0.15;
const JUMP_SPEED: f32 = 9.0;
const TRAVEL: f32 = 0.018;
const SLIDE: f32 = 0.010;
const SETTLE_STEPS: u32 = 4;
const NEARBY: f32 = 0.03;

/// Simulates a light, decimated copy of each garment's own surface and carries the drawn points on it.
pub struct Cloth {
    pieces: Vec<Piece>,
    solvers: Vec<Solver>,
    others: Vec<Other>,
    covers: Vec<(u8, Surface, usize)>,
    order: Vec<usize>,
    rest: Vec<Vec3A>,
    rest_n: Vec<Vec3A>,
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
        let solvers: Vec<Solver> = pieces.iter().map(|p| Solver::new(p, &surface)).collect();
        let others = pieces
            .iter()
            .zip(&solvers)
            .map(|(p, s)| {
                let points: Vec<[f32; 3]> = p.sheet.rest.iter().map(|q| q.to_array()).collect();
                let surface = Surface::new(&points, &p.sheet.tris);
                Other { layer: p.layer, sheet: surface.source.clone(), surface, depth: p.sheet.depth.clone(), held: s.pinned.clone(), v: p.v.clone(), friction: p.fabric.friction }
            })
            .collect();
        let top = pieces.iter().map(|p| p.layer).max().unwrap_or(0);
        let covers = pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| p.layer < top)
            .map(|(k, p)| {
                let points: Vec<[f32; 3]> = p.drawn.rest.iter().map(|q| q.to_array()).collect();
                (p.layer, Surface::new(&points, &p.drawn.corners), k)
            })
            .collect();
        let mut order: Vec<usize> = (0..pieces.len()).collect();
        order.sort_by_key(|&k| (pieces[k].layer, k));
        let rest = surface.pos.clone();
        let rest_n = (0..rest.len() as u32).map(|v| surface.corner_normal(v)).collect();
        Ok(Cloth { pieces, solvers, others, covers, order, rest, rest_n, body: surface, body_shape: (body.positions.len(), body.triangles.len()), settings, grabs: Vec::new(), next: 1, started: false })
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
        tick!(15);
        let dt = dt.clamp(0.0, 0.1);
        let goals: Vec<&[[f32; 3]]> = self
            .pieces
            .iter()
            .enumerate()
            .map(|(k, p)| match targets.get(k) {
                Some(t) if t.len() == p.drawn.to_weld.len() && t.iter().flatten().all(|v| v.is_finite()) => *t,
                _ => &[],
            })
            .collect();
        self.body.aim(body.positions);
        let mut leap = !self.started;
        self.started = true;
        for (p, goal) in self.pieces.iter_mut().zip(&goals) {
            if goal.is_empty() {
                p.still();
            } else {
                p.aim(goal);
                leap |= p.jump() > JUMP.max(JUMP_SPEED * dt);
            }
        }
        if leap {
            self.body.hold_still();
            for (p, s) in self.pieces.iter_mut().zip(&mut self.solvers) {
                let x = p.x.clone();
                p.carry(&x);
                p.still();
                s.forget();
            }
        }
        if leap {
            self.body.sweep(1.0);
            for (p, s) in self.pieces.iter_mut().zip(&mut self.solvers) {
                s.lift(&mut p.x, &self.body);
            }
        }
        tick!(0);
        let good: Vec<Vec<Vec3A>> = self.pieces.iter().map(|p| p.x.clone()).collect();
        if dt > 1e-5 {
            if leap {
                for _ in 0..SETTLE_STEPS {
                    report.iterations += self.simulate(1.0 / 60.0);
                }
            }
            report.iterations += self.simulate(dt);
        } else {
            self.body.sweep(1.0);
        }
        for ((p, s), x) in self.pieces.iter_mut().zip(&mut self.solvers).zip(&good) {
            if !p.sound() {
                p.carry(x);
                s.forget();
                if !p.sound() {
                    p.x.copy_from_slice(&p.target);
                }
            }
        }
        for k in self.order.iter().copied() {
            let p = &mut self.pieces[k];
            p.frames();
            p.embed(goals[k]);
            tick!(7);
            let s = &self.solvers[k];
            let under: Vec<&Surface> = self.covers.iter().filter(|c| c.0 < p.layer && s.close.contains(&true)).map(|c| &c.1).collect();
            let (left, deep) = p.clear(&self.body, s, &under, self.settings.ground);
            drop(under);
            if let Some(c) = self.covers.iter_mut().find(|c| c.2 == k) {
                c.1.place(&p.full);
            }
            tick!(8);
            report.crossings += left;
            report.deepest_mm = report.deepest_mm.max(deep * 1000.0);
            p.publish();
            tick!(9);
            let s = &self.solvers[k];
            report.energy += p.v.iter().zip(&s.mass).map(|(v, m)| 0.5 * m * v.length_squared()).sum::<f32>();
            report.max_stretch = s.springs.iter().map(|e| p.x[e.a as usize].distance(p.x[e.b as usize]) / e.rest - 1.0).fold(report.max_stretch, f32::max);
        }
        let pieces = &self.pieces;
        self.grabs.retain_mut(|g| {
            let slip = g.slips(&pieces[g.piece], dt);
            if slip {
                report.slipped.push(g.id);
            }
            !slip
        });
        report
    }

    fn simulate(&mut self, dt: f32) -> u32 {
        let st = &self.settings;
        let (mut lo, mut hi) = (Vec3A::splat(f32::MAX), Vec3A::splat(f32::MIN));
        for p in self.pieces.iter().flat_map(|p| p.x.iter().chain(&p.target)) {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let travel = self.body.travel_in(lo - NEARBY, hi + NEARBY);
        let base = (st.substeps.clamp(1, 16) as f32 * (dt * 60.0).ceil().max(1.0)) as u32;
        let slide = self.solvers.iter().zip(&self.pieces).map(|(s, p)| s.slide(p, &self.body)).fold(0.0, f32::max);
        let count = base.max((travel / tune(7, TRAVEL)).ceil() as u32).max((slide / tune(8, SLIDE)).ceil() as u32).min(base * 4);
        let h = dt / count as f32;
        let finite = |v: [f32; 3]| if v.iter().all(|a| a.is_finite()) { Vec3A::from_array(v) } else { Vec3A::ZERO };
        let layered = self.pieces.iter().any(|p| p.layer != self.pieces[0].layer);
        for (p, s) in self.pieces.iter().zip(&mut self.solvers) {
            s.meet(p, &self.body, &self.rest, &self.rest_n);
        }
        let mut used = 0;
        for k in 1..=count {
            let t = k as f32 / count as f32;
            tick!(1);
            self.body.sweep(t);
            tick!(2);
            if layered || st.self_contact {
                for (o, p) in self.others.iter_mut().zip(&self.pieces) {
                    o.surface.place(&p.x);
                    o.v.copy_from_slice(&p.v);
                }
            }
            let step = Step {
                body: &self.body,
                h,
                to: t,
                frame: dt,
                travel: travel / count as f32,
                gravity: finite(st.gravity),
                wind: finite(st.wind),
                iterations: st.iterations.clamp(1, 1000),
                ground: st.ground.filter(|y| y.is_finite()),
                self_contact: st.self_contact,
                first: k == 1,
                rest: &self.rest,
            };
            for (i, (p, s)) in self.pieces.iter_mut().zip(&mut self.solvers).enumerate() {
                let mut mine: Vec<&mut Grab> = self.grabs.iter_mut().filter(|g| g.piece == i).collect();
                for g in mine.iter_mut() {
                    g.reach(p, t, h);
                }
                used += s.run(p, &step, &self.others, i, &mut mine);
            }
        }
        used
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
        let mut g = Grab { id, piece: garment, start, share, to: at, hand: at, speed: Vec3A::ZERO, over: false, radius: radius_m.clamp(0.005, 0.5), patch: Vec::new(), pinned: None, strain: 0.0 };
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
        for ((p, v), s) in self.pieces.iter_mut().zip(&mut self.solvers).zip(s) {
            p.restore(s);
            v.forget();
            p.slack.fill(0.0);
            p.clear(&self.body, v, &[], self.settings.ground);
            p.publish();
        }
        self.grabs.clear();
    }
}

impl Cloth {
    #[doc(hidden)]
    pub fn debug(&self) -> String {
        let mut o = String::new();
        for (p, s) in self.pieces.iter().zip(&self.solvers) {
            let mut e: Vec<(f32, f32, usize)> = s.springs.iter().enumerate().map(|(i, e)| (p.x[e.a as usize].distance(p.x[e.b as usize]) / e.rest - 1.0, e.rest, i)).collect();
            e.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut r: Vec<f32> = s.springs.iter().map(|e| e.rest * 1000.0).collect();
            r.sort_by(f32::total_cmp);
            let n = r.len();
            o += &format!("sheet {} tris {} springs {} rest mm min {:.1} 5% {:.1} med {:.1} 95% {:.1} max {:.1}; tested {} riders {} of {}; pinned {}; depth mm {:.2}..{:.2}; stretch top {:?} 1% {:.3}\n", p.x.len(), p.sheet.tris.len(), n, r[0], r[n / 20], r[n / 2], r[n * 19 / 20], r[n - 1], p.drawn.tested.len(), p.drawn.riders.len(), p.drawn.rest.len(), s.pinned.iter().filter(|p| **p).count(), p.sheet.depth.iter().copied().fold(9.0, f32::min) * 1000.0, p.sheet.depth.iter().copied().fold(0.0, f32::max) * 1000.0, e[..8].iter().map(|(a, b, i)| (*a, b * 1000.0, s.springs[*i].a, s.springs[*i].b, p.sheet.rest[s.springs[*i].a as usize].to_array(), p.target[s.springs[*i].a as usize].distance(p.target[s.springs[*i].b as usize]) / b - 1.0, s.gap[s.springs[*i].a as usize] * 1000.0, s.touch[s.springs[*i].a as usize].sd * 1000.0, (p.x[s.springs[*i].a as usize] - p.target[s.springs[*i].a as usize]).length() * 1000.0)).collect::<Vec<_>>(), e[n / 100].0);
        }
        o
    }
}
