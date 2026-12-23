use glam::Vec3;

use crate::pack::{BaseMesh, Part};

/// How far around a separate part the skin that carries it reaches, in the part's own radius.
const REACH: f32 = 2.0;
/// The fewest cage vertices that carry a part.
const FEWEST: usize = 16;
/// A move below this is the rounding of a level's stored detail (metres).
const STILL: f32 = 5e-6;

/// What a sculpt did to the skin around a separate part: moved from one middle to another, and grown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Carry {
    from: Vec3,
    to: Vec3,
    scale: f32,
}

impl Carry {
    pub(crate) fn point(&self, p: Vec3) -> Vec3 {
        self.to + (p - self.from) * self.scale
    }
}

fn middle(of: &[u32], at: &[[f32; 3]]) -> Vec3 {
    of.iter().map(|v| Vec3::from(at[*v as usize])).sum::<Vec3>() / of.len() as f32
}

fn spread(of: &[u32], at: &[[f32; 3]], middle: Vec3) -> f32 {
    (of.iter().map(|v| Vec3::from(at[*v as usize]).distance_squared(middle)).sum::<f32>() / of.len() as f32).sqrt()
}

/// How a part follows the first part's skin from `rest` to `cage` (its cage's vertices, any finer ones after them):
/// none while the skin around it is where it was. An eye, its iris and its lids share a side and move as one.
pub(crate) fn carry(parts: &[Part], part: usize, rest: &[[f32; 3]], cage: &[[f32; 3]]) -> Option<Carry> {
    let rest = &rest[..parts[0].positions.len()];
    let own = |i: usize| i == part || (i > 0 && parts[part].side.is_some() && parts[i].side == parts[part].side);
    let points = || parts.iter().enumerate().filter(|(i, _)| own(*i)).flat_map(|(_, p)| &p.positions).map(|v| Vec3::from(*v));
    let (lo, hi) = (points().fold(Vec3::INFINITY, Vec3::min), points().fold(Vec3::NEG_INFINITY, Vec3::max));
    let (centre, radius) = ((lo + hi) * 0.5, (hi - lo).max_element() * 0.5);
    let far = |v: &u32| Vec3::from(rest[*v as usize]).distance_squared(centre);
    let mut near: Vec<u32> = (0..rest.len() as u32).filter(|v| far(v) <= (radius * REACH).powi(2)).collect();
    if near.len() < FEWEST {
        near = (0..rest.len() as u32).collect();
        near.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.cmp(b)));
        near.truncate(FEWEST);
    }
    if near.iter().all(|v| Vec3::from(rest[*v as usize]).distance(Vec3::from(cage[*v as usize])) < STILL) {
        return None;
    }
    let (from, to) = (middle(&near, rest), middle(&near, cage));
    let scale = spread(&near, cage, to) / spread(&near, rest, from).max(1e-9);
    Some(Carry { from, to, scale: if scale.is_finite() { scale } else { 1.0 } })
}

impl BaseMesh {
    /// Every part's vertices at a level after the first part, the skin, was sculpted at that level: the first part's
    /// are `sculpted`, and every other one (eyes, irises, lids) moves and grows with the skin around it, so it stays
    /// in its socket. For the bodies and the heads, whose first part is the skin. `rigged`, `skeleton_document`,
    /// `joints` and `markers` do the same with the eyes and their joints.
    pub fn followed(&self, level: u32, sculpted: &[[f32; 3]]) -> Result<Vec<Vec<[f32; 3]>>, String> {
        let mut out = Vec::with_capacity(self.parts.len());
        let mut skin = Vec::new();
        for (i, part) in self.parts.iter().enumerate() {
            let own = part.at_level(level, &[])?.positions;
            if i == 0 {
                if own.len() != sculpted.len() {
                    return Err(format!("part {}: {} sculpted vertices where level {} has {}", part.name, sculpted.len(), level.min(part.levels), own.len()));
                }
                out.push(sculpted.to_vec());
                skin = own;
                continue;
            }
            out.push(match carry(&self.parts, i, &skin, sculpted) {
                Some(c) => own.iter().map(|p| c.point(Vec3::from(*p)).to_array()).collect(),
                None => own,
            });
        }
        Ok(out)
    }
}
