use glam::Vec3;

use crate::fibre::Fibres;
use crate::groom::Groom;

const RIDERS: usize = 3;

/// Fibres carried by moving guides without growing them again: made once from a groom at rest, each fibre is
/// tied to the three guides nearest its root (Gaussian weights of root distance, its own guide always among them)
/// and, per point, takes the weighted displacement of those guides at the same fraction of their length. This is
/// how dynamics or a sculpt preview moves a dense groom every frame at the cost of a few additions per point.
#[derive(Debug, Clone)]
pub struct Rider {
    rest: Fibres,
    ties: Vec<[(u32, f32); RIDERS]>,
    guides: Vec<Vec<Vec3>>,
}

fn at(path: &[Vec3], t: f32) -> Vec3 {
    let n = path.len();
    if n == 0 {
        return Vec3::ZERO;
    }
    let s = t.clamp(0.0, 1.0) * (n - 1) as f32;
    let k = (s.floor() as usize).min(n.saturating_sub(2));
    if n == 1 {
        return path[0];
    }
    path[k].lerp(path[k + 1], s - k as f32)
}

impl Rider {
    /// Ties `fibres` (made from `groom` as it is now) to `groom`'s guides.
    pub fn new(groom: &Groom, fibres: &Fibres) -> Rider {
        let roots: Vec<Vec3> = groom.guides.iter().map(|g| g.root_point()).collect();
        let sigma = 0.8 * groom.spacing().max(1e-4);
        let mut ties = Vec::with_capacity(fibres.count());
        for i in 0..fibres.count() {
            let p = Vec3::from(fibres.fibre(i)[0]);
            let own = fibres.guide[i];
            let mut near = [(f32::INFINITY, u32::MAX); RIDERS];
            for (k, r) in roots.iter().enumerate() {
                let d = r.distance_squared(p);
                if d < near[RIDERS - 1].0 {
                    near[RIDERS - 1] = (d, k as u32);
                    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                }
            }
            let mut pick: Vec<(u32, f32)> = vec![(own, (-roots.get(own as usize).map_or(0.0, |r| r.distance_squared(p)) / (sigma * sigma)).exp() + 1e-6)];
            for (d2, k) in near {
                if pick.len() == RIDERS {
                    break;
                }
                if k != own && k != u32::MAX {
                    pick.push((k, (-d2 / (sigma * sigma)).exp()));
                }
            }
            let total: f32 = pick.iter().map(|x| x.1).sum::<f32>().max(1e-12);
            let mut tie = [(own, 0.0f32); RIDERS];
            for (slot, (k, w)) in tie.iter_mut().zip(pick) {
                *slot = (k, w / total);
            }
            ties.push(tie);
        }
        Rider { rest: fibres.clone(), ties, guides: groom.guides.iter().map(|g| crate::curve::truncate(&g.stations(), g.end)).collect() }
    }

    /// The fibres for the guides of `posed` (the same groom with moved stations, as `frg-hairsim`'s
    /// `Sim::posed` gives it).
    pub fn pose(&self, posed: &Groom) -> Fibres {
        let moved: Vec<Vec<Vec3>> = posed.guides.iter().map(|g| crate::curve::truncate(&g.stations(), g.end)).collect();
        let mut out = self.rest.clone();
        let s = self.rest.samples;
        for (i, tie) in self.ties.iter().enumerate() {
            for k in 0..s {
                let t = k as f32 / (s - 1).max(1) as f32;
                let mut d = Vec3::ZERO;
                for (g, w) in tie {
                    let (Some(a), Some(b)) = (self.guides.get(*g as usize), moved.get(*g as usize)) else { continue };
                    d += (at(b, t) - at(a, t)) * *w;
                }
                let p = &mut out.points[i * s + k];
                *p = (Vec3::from(*p) + d).to_array();
            }
        }
        out
    }
}
