use glam::Vec3;

use crate::flow::Shell;
use crate::space::{Ground, Space, AIR, HAIR};

const STEP: f32 = 0.7;
const LONGEST: f32 = 1.6;
const DEEP: f32 = 0.045;
const ALONG: f32 = 0.45;
const JOIN: f32 = 0.018;

/// A line on the outside of the hair from root to tip, at even steps: each place, the way in from there to the
/// inner wall or the scalp (`inward` is a unit, `depth` metres) and whether the scalp that grows hair lies right
/// under it.
#[derive(Clone, Default)]
pub(crate) struct Line {
    pub at: Vec<Vec3>,
    pub inward: Vec<Vec3>,
    pub depth: Vec<f32>,
    pub over: Vec<bool>,
    pub step: f32,
    pub start: usize,
}

/// The shell near `p`: the mean place and facing and the mean way, from points that face as `facing` does.
struct Near {
    place: Vec3,
    normal: Vec3,
    way: Vec3,
    weight: f32,
}

fn near(shell: &Shell, space: &Space, p: Vec3, facing: Vec3, r: i32) -> Option<Near> {
    let c = space.cell(p);
    let k = 1.0 / (space.h * space.h);
    let mut out = Near { place: Vec3::ZERO, normal: Vec3::ZERO, way: Vec3::ZERO, weight: 0.0 };
    for z in -r..=r {
        for y in -r..=r {
            for x in -r..=r {
                let Some(i) = space.index([c[0] + x, c[1] + y, c[2] + z]) else { continue };
                let n = shell.node[i];
                if n == u32::MAX {
                    continue;
                }
                let n = n as usize;
                let f = if facing == Vec3::ZERO { 1.0 } else { shell.normal[n].dot(facing) };
                if f < 0.1 {
                    continue;
                }
                let w = (-0.5 * shell.place[n].distance_squared(p) * k).exp() * f;
                out.place += shell.place[n] * w;
                out.normal += shell.normal[n] * w;
                out.way += shell.way[n] * w;
                out.weight += w;
            }
        }
    }
    if out.weight < 1e-4 {
        return None;
    }
    out.place /= out.weight;
    out.way /= out.weight;
    out.normal = out.normal.normalize_or_zero();
    Some(out)
}

/// Follows the shell from `from` toward the tips (`sign` 1) or the roots (-1).
fn walk(shell: &Shell, space: &Space, from: Vec3, facing: Vec3, sign: f32, most: usize) -> Vec<Vec3> {
    let step = STEP * space.h;
    let mut out = Vec::new();
    let (mut p, mut n, mut d) = (from, facing, Vec3::ZERO);
    let mut slow = 0;
    while out.len() < most {
        let Some(a) = near(shell, space, p, n, 2) else { break };
        let way = a.way * sign;
        let flat = way - a.normal * way.dot(a.normal);
        if flat.length() < 0.25 {
            break;
        }
        let dir = flat.normalize();
        if d != Vec3::ZERO && dir.dot(d) < 0.1 {
            break;
        }
        let half = p + dir * (0.5 * step);
        let dir = match near(shell, space, half, a.normal, 2) {
            Some(b) => {
                let w = b.way * sign;
                (w - b.normal * w.dot(b.normal)).try_normalize().unwrap_or(dir)
            }
            None => dir,
        };
        let goal = p + dir * step;
        let Some(b) = near(shell, space, goal, a.normal, 2) else { break };
        let onto = goal + b.normal * (b.place - goal).dot(b.normal);
        let side = b.place - goal;
        if side.dot(dir) < -0.8 * space.h {
            break;
        }
        let gone = (onto - p).dot(dir);
        if gone < 0.35 * step {
            slow += 1;
            if slow > 2 {
                break;
            }
        } else {
            slow = 0;
        }
        d = if d == Vec3::ZERO { dir } else { (d * 0.5 + dir).normalize_or_zero() };
        n = b.normal;
        p = onto;
        out.push(p);
    }
    out
}

impl Line {
    /// The whole line through point `node` of the shell.
    pub fn through(shell: &Shell, space: &Space, ground: &Ground, node: usize, scale: f32) -> Line {
        let (p, n) = (shell.place[node], shell.normal[node]);
        let most = (LONGEST * scale / (STEP * space.h)) as usize;
        let p = near(shell, space, p, n, 2).map_or(p, |a| p + a.normal * (a.place - p).dot(a.normal));
        let mut at = walk(shell, space, p, n, -1.0, most);
        at.reverse();
        let start = at.len();
        at.push(p);
        at.extend(walk(shell, space, p, n, 1.0, most));
        let mut line = Line { at, inward: Vec::new(), depth: Vec::new(), over: Vec::new(), step: STEP * space.h, start };
        line.sound(shell, space, ground, scale);
        line
    }

    pub fn len(&self) -> usize {
        self.at.len()
    }

    /// Whether the line gets farther from the roots as it goes: round a neck or along a hem it would run across the
    /// hair, not with it.
    pub fn away(&self, shell: &Shell, space: &Space) -> bool {
        let come = |p: &Vec3| space.index(space.cell(*p)).map(|i| shell.node[i]).filter(|n| *n != u32::MAX).map(|n| shell.travel[n as usize]).filter(|t| t.is_finite());
        let first = self.at.iter().enumerate().find_map(|(i, p)| come(p).map(|t| (i, t)));
        let last = self.at.iter().enumerate().rev().find_map(|(i, p)| come(p).map(|t| (i, t)));
        match (first, last) {
            (Some((i, a)), Some((j, b))) => b - a > ALONG * (j - i) as f32 * self.step,
            _ => false,
        }
    }

    /// This line hung from `other`: the part of `other` above the place nearest this line's top, moved over to it.
    pub fn hung(&self, other: &Line, scale: f32) -> Option<(Line, f32)> {
        let (top, way) = (*self.at.first()?, self.at.get(1.min(self.len() - 1)).copied()? - self.at[0]);
        let (k, far) = other.at.iter().enumerate().step_by(3).map(|(i, p)| (i, p.distance(top))).fold((0, f32::INFINITY), |m, x| if x.1 < m.1 { x } else { m });
        if k < 3 || far > JOIN * scale || (other.at[k] - other.at[k - 1]).normalize_or_zero().dot(way.normalize_or_zero()) < 0.2 {
            return None;
        }
        let shift = top - other.at[k];
        let reach = ((0.06 * scale / other.step) as usize).clamp(1, k);
        let ease = |i: usize| {
            let t = 1.0 - ((k - i) as f32 / reach as f32).min(1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let mut out = Line { step: self.step, start: k + self.start, ..Default::default() };
        out.at.extend((0..k).map(|i| other.at[i] + shift * ease(i)));
        out.inward.extend_from_slice(&other.inward[..k]);
        out.depth.extend_from_slice(&other.depth[..k]);
        out.over.extend_from_slice(&other.over[..k]);
        out.at.extend_from_slice(&self.at);
        out.inward.extend_from_slice(&self.inward);
        out.depth.extend_from_slice(&self.depth);
        out.over.extend_from_slice(&self.over);
        Some((out, far))
    }

    /// Measures the way in under every place of the line, smoothed along it.
    fn sound(&mut self, shell: &Shell, space: &Space, ground: &Ground, scale: f32) {
        let half = 0.5 * space.h;
        for p in &self.at {
            let (out, d) = ground.out(*p);
            let foot = ground.foot(*p);
            let over = d < 0.11 * scale && ground.grows(foot) > 0.05;
            if over {
                let way = (foot - *p).try_normalize().unwrap_or(-out);
                self.inward.push(way);
                self.depth.push((foot.distance(*p)).max(0.0));
            } else {
                let n = shell.node.get(space.index(space.cell(*p)).unwrap_or(usize::MAX)).filter(|n| **n != u32::MAX).map(|n| -shell.broad[*n as usize]);
                let way = n.filter(|n| n.dot(out) < 0.5).unwrap_or_else(|| self.inward.last().copied().unwrap_or(-out));
                let mut t = half;
                while t < DEEP * scale {
                    let q = *p + way * t;
                    if space.kind_at(q) != HAIR {
                        break;
                    }
                    t += half;
                }
                self.inward.push(way);
                self.depth.push((t - half).max(0.0));
            }
            self.over.push(over);
        }
        let r = ((0.012 * scale / self.step) as usize).max(1);
        let n = self.at.len();
        let (way, depth) = (self.inward.clone(), self.depth.clone());
        for i in 0..n {
            let (a, b) = (i.saturating_sub(r), (i + r).min(n - 1));
            let m = (b - a + 1) as f32;
            self.inward[i] = way[a..=b].iter().copied().sum::<Vec3>().try_normalize().unwrap_or(way[i]);
            self.depth[i] = (depth[a..=b].iter().sum::<f32>() / m).min(depth[a..=b].iter().copied().fold(0.0, f32::max));
        }
    }

    /// The last place, from the top, with growing scalp under it, along the first run that has any.
    pub fn scalp_end(&self) -> Option<(usize, usize)> {
        let a = self.over.iter().position(|o| *o)?;
        let mut b = a;
        let mut gap = 0;
        for (i, o) in self.over.iter().enumerate().skip(a) {
            if *o {
                b = i;
                gap = 0;
            } else {
                gap += 1;
                if gap as f32 * self.step > 0.015 {
                    break;
                }
            }
        }
        Some((a, b))
    }
}

/// Whether `p` is in open air, well clear of the hair.
pub(crate) fn in_air(space: &Space, p: Vec3, cells: i32) -> bool {
    let c = space.cell(p);
    (-cells..=cells).all(|z| (-cells..=cells).all(|y| (-cells..=cells).all(|x| space.index([c[0] + x, c[1] + y, c[2] + z]).is_none_or(|i| space.kind[i] == AIR))))
}
