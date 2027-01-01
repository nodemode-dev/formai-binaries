use glam::{IVec3, Quat, Vec2, Vec3};

use crate::coil;
use crate::curve::{self, Frame};
use crate::fibre::{FibreOptions, Fibres, MAX_CHILDREN};
use crate::groom::{Curl, Groom};
use crate::pigment::{Pigment, GREY};
use crate::rng::{hash, Rng};
use crate::scalp::{Binding, Scalp};

const NEIGHBOURS: usize = 6;
const MAX_FIBRES: usize = 400_000;
const POINTS_PER_TURN: f32 = 10.0;
const MAX_SAMPLES: usize = 128;
const BABY_LENGTH: f32 = 0.02;
const TURN_OVER: f32 = 0.04;
const MAX_TURN: f32 = 0.25;
const KEPT_IN: f32 = 0.65;
const KEPT_FROM: f32 = 0.2;
const KEPT_BY: f32 = 0.65;
const APART_BY: f32 = 0.4;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-9)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// Points in cells, each cell's in a row, for the few nearest to a place.
pub(crate) struct Grid {
    cell: f32,
    low: IVec3,
    size: IVec3,
    start: Vec<u32>,
    held: Vec<(Vec3, u32)>,
}

const WIDEST: i32 = 256;

impl Grid {
    pub(crate) fn new(points: &[Vec3], cell: f32) -> Grid {
        let (lo, hi) = points.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
        let wide = if points.is_empty() { 0.0 } else { (hi - lo).max_element() };
        let cell = cell.max(wide / (WIDEST - 2) as f32);
        let (low, high) = ((lo / cell).floor().as_ivec3(), (hi / cell).floor().as_ivec3());
        let size = if points.is_empty() { IVec3::ZERO } else { high - low + 1 };
        let mut out = Grid { cell, low, size, start: vec![0; (size.x * size.y * size.z) as usize + 1], held: vec![(Vec3::ZERO, 0); points.len()] };
        let home: Vec<usize> = points.iter().map(|p| out.at((*p / cell).floor().as_ivec3() - low)).collect();
        home.iter().for_each(|c| out.start[c + 1] += 1);
        (1..out.start.len()).for_each(|i| out.start[i] += out.start[i - 1]);
        let mut next = out.start.clone();
        for (i, c) in home.iter().enumerate() {
            out.held[next[*c] as usize] = (points[i], i as u32);
            next[*c] += 1;
        }
        out
    }

    fn at(&self, c: IVec3) -> usize {
        ((c.z * self.size.y + c.y) * self.size.x + c.x) as usize
    }

    /// The `k` nearest of the points about `q`, nearest first: as soon as the cells round it hold that many.
    fn near(&self, q: Vec3, k: usize, out: &mut Vec<(f32, u32)>) {
        self.look(q, k, false, out);
    }

    /// The `k` nearest of all the points up to six cells from `q`, nearest first.
    pub(crate) fn nearest(&self, q: Vec3, k: usize, out: &mut Vec<(f32, u32)>) {
        self.look(q, k, true, out);
    }

    fn look(&self, q: Vec3, k: usize, sure: bool, out: &mut Vec<(f32, u32)>) {
        let c = (q / self.cell).floor().as_ivec3() - self.low;
        for reach in 1..=6 {
            out.clear();
            let mut met = 0;
            let (from, to) = ((c - reach).max(IVec3::ZERO), (c + reach).min(self.size - 1));
            for z in from.z..=to.z {
                for y in from.y..=to.y {
                    if from.x > to.x {
                        continue;
                    }
                    let row = self.start[self.at(IVec3::new(from.x, y, z))] as usize..self.start[self.at(IVec3::new(to.x, y, z)) + 1] as usize;
                    met += row.len();
                    for (p, i) in &self.held[row] {
                        let found = (p.distance_squared(q), *i);
                        let before = |a: &(f32, u32)| a.0 < found.0 || a.0 == found.0 && a.1 < found.1;
                        if out.len() < k || !out.last().is_some_and(before) {
                            let slot = out.iter().rposition(before).map_or(0, |s| s + 1);
                            out.truncate(k.saturating_sub(1).max(slot));
                            out.insert(slot, found);
                        }
                    }
                }
            }
            let close = !sure || out.last().is_some_and(|l| l.0 <= (reach as f32 * self.cell).powi(2));
            if met >= k && close || met == self.held.len() {
                break;
            }
        }
    }
}

/// One guide made ready for interpolation: its root and normal, its path as offsets from the root at the output
/// resolution, and arc lengths there.
struct Source {
    root: Vec3,
    normal: Vec3,
    offsets: Vec<Vec3>,
    arc: Vec<f32>,
    group: u32,
    lock: u32,
    gone: bool,
}

const CHECKS: [f32; 3] = [0.25, 0.5, 1.0];

fn coherent(a: &Source, b: &Source, gap: f32) -> bool {
    let n = a.offsets.len();
    a.group == b.group && CHECKS.iter().all(|c| {
        let k = ((n - 1) as f32 * c).round() as usize;
        let tol = 0.15 * a.arc[k].min(b.arc[k]) + 0.006 + 0.5 * gap;
        a.offsets[k].distance(b.offsets[k]) <= tol
    })
}

/// A path interpolated at `root` (normal `normal`) from the coherent neighbours among `sources`: the nearest
/// source and every neighbour whose path stays with the nearest one's, weighted by a Gaussian of root distance,
/// each turned from its own root normal to this one over the first 4 cm only (a whole long path turned by the
/// difference in normals beside the ear swung out across the neck and shoulder) and by at most 14 degrees. A neighbour
/// of another lock counts less and less along the hair, down to 1 - `keep` from two fifths of it on, so hair lies closed over
/// the scalp and parts into its locks as it hangs; a removed one does not count. With `keep` the path also comes in between
/// its guides as it leaves the root, rather than staying as far beside them as the root is, so a lock is as wide as
/// its guides and no wider. Returns the path and the nearest source.
fn interpolate(sources: &[Source], grid: &Grid, root: Vec3, normal: Vec3, sigma: f32, keep: f32, scratch: &mut Vec<(f32, u32)>) -> (Vec<Vec3>, usize) {
    grid.near(root, NEIGHBOURS, scratch);
    let Some(&(_, first)) = scratch.first() else { return (vec![root], 0) };
    let nearest = &sources[first as usize];
    let n = nearest.offsets.len();
    let mut acc = vec![(Vec3::ZERO, 0.0f32, Vec3::ZERO); n];
    let long = nearest.arc.last().copied().unwrap_or(0.0);
    for &(d2, i) in scratch.iter() {
        let s = &sources[i as usize];
        if i != first && (s.gone || s.offsets.len() != n || !coherent(nearest, s, s.root.distance(nearest.root))) {
            continue;
        }
        let w = (-d2 / (sigma * sigma)).exp() + if i == first { 1e-6 } else { 0.0 };
        let other = if s.lock == nearest.lock { 0.0 } else { keep };
        let q = Quat::from_rotation_arc(s.normal, normal);
        let (axis, angle) = q.to_axis_angle();
        let q = if angle > MAX_TURN { Quat::from_axis_angle(axis, MAX_TURN) } else { q };
        for (((a, o), arc), along) in acc.iter_mut().zip(&s.offsets).zip(&s.arc).zip(&nearest.arc) {
            let w = if other > 0.0 { w * (1.0 - other * smoothstep(0.0, long * APART_BY, *along)) } else { w };
            let turned = 1.0 - smoothstep(0.0, TURN_OVER, *arc);
            a.0 += if turned > 0.0 { Quat::IDENTITY.slerp(q, turned) * *o } else { *o } * w;
            a.1 += w;
            a.2 += s.root * w;
        }
    }
    let path = acc.iter().zip(&nearest.arc).map(|((a, w, roots), arc)| {
        let w = w.max(1e-12);
        let stray = (root - *roots / w) * (keep * KEPT_IN);
        root + *a / w - stray * smoothstep(long * KEPT_FROM, long * KEPT_BY, *arc)
    });
    (path.collect(), first as usize)
}

/// The point count a groom's fibres need: enough points per turn of the tightest curl on its longest lock.
pub(crate) fn samples_for(groom: &Groom, wanted: usize) -> usize {
    let mut need = wanted.max(4);
    for g in &groom.guides {
        if !g.curl.is_none() {
            let len = g.length() * g.end;
            let turns = g.curl.frequency * len * (1.0 - g.shape.start.clamp(0.0, 1.0));
            need = need.max((turns * POINTS_PER_TURN).ceil() as usize + 8);
        }
    }
    need.min(MAX_SAMPLES.max(wanted))
}

struct Clump {
    root: Vec3,
    normal: Vec3,
    base: Vec<Vec3>,
    curled: Vec<Vec3>,
    frames: Vec<Frame>,
    arc: Vec<f32>,
    strength: f32,
    members: Vec<u32>,
    loose: Vec<u32>,
    group: u32,
    lock: u32,
}

struct Follower {
    binding: Binding,
    root: Vec3,
    normal: Vec3,
    guide: usize,
    clump: usize,
    path: Vec<Vec3>,
}

/// Fibres grown over the scalp: roots spread by the scalp's density, each interpolated from the coherent guides
/// near it (so partings, whorls and updo strands stay apart), the clump's curl carried with length kept, the clump
/// and sub-clump pulls with their profiles, plies wound round the clump, sparse fine flyaways and frizz, baby
/// hairs at a thin hairline, then the cuts, ends, taper and colours as the guide-frame followers have them.
pub(crate) fn grow(groom: &Groom, scalp: &Scalp, opts: &FibreOptions) -> Fibres {
    let f = groom.followers;
    let samples = samples_for(groom, opts.samples);
    let mut out = Fibres { samples, ..Default::default() };
    if groom.guides.is_empty() {
        return out;
    }
    let bare = scalp;
    let thinned = (groom.growth.len() == scalp.positions.len()).then(|| {
        let mut s = scalp.clone();
        s.density.iter_mut().zip(&groom.growth).for_each(|(d, g)| *d *= g.clamp(0.0, 1.0));
        s
    });
    let scalp = thinned.as_ref().unwrap_or(scalp);
    let keep = f.keep.clamp(0.0, 1.0);
    let spacing = groom.spacing().max(1e-4);
    let sigma = 0.8 * spacing * f.spread.clamp(0.25, 4.0);
    let sources: Vec<Source> = groom
        .guides
        .iter()
        .enumerate()
        .map(|(gi, g)| {
            let pts = curve::smooth_resample(&g.stations(), samples);
            let root = pts[0];
            let normal = scalp.normal(&g.root);
            let arc = curve::arc_lengths(&pts);
            Source { root, normal, offsets: pts.iter().map(|p| *p - root).collect(), arc, group: g.plait.map_or(0, |p| p.strand % 3 + 1), lock: g.lock, gone: groom.is_gone(gi) }
        })
        .collect();
    let guide_roots: Vec<Vec3> = sources.iter().map(|s| s.root).collect();
    let guide_grid = Grid::new(&guide_roots, 2.0 * spacing);
    let area_cm2 = scalp.hair_area() * 1.0e4;
    let wanted = if f.per_cm2 > 0.0 { f.per_cm2 * area_cm2 * f.density.clamp(0.0, 1.0) } else { (groom.guides.len() as f32) * f.children.min(MAX_CHILDREN) as f32 * f.density.clamp(0.0, 1.0) };
    let count = ((wanted * opts.lod.clamp(0.0, 1.0)).round() as usize).min(MAX_FIBRES);
    let mut scratch = Vec::new();
    let mut followers: Vec<Follower> = scalp
        .candidates(count, hash(groom.seed, 0xF011))
        .into_iter()
        .map(|(b, _)| {
            let root = scalp.point(&b);
            let normal = scalp.normal(&b);
            let (path, guide) = interpolate(&sources, &guide_grid, root, normal, sigma, keep, &mut scratch);
            Follower { binding: b, root, normal, guide, clump: 0, path }
        })
        .collect();
    let clump_seed = hash(groom.seed, 0xC1A3);
    let mut clumps: Vec<Clump> = if f.clumps == 0 {
        sources.iter().map(|s| Clump { root: s.root, normal: s.normal, base: s.offsets.iter().map(|o| s.root + *o).collect(), curled: Vec::new(), frames: Vec::new(), arc: Vec::new(), strength: f.clump, members: Vec::new(), loose: Vec::new(), group: s.group, lock: s.lock }).collect()
    } else {
        scalp
            .sample((f.clumps as usize).min(8000), clump_seed)
            .into_iter()
            .map(|b| {
                let root = scalp.point(&b);
                let normal = scalp.normal(&b);
                let (base, near) = interpolate(&sources, &guide_grid, root, normal, sigma, keep, &mut scratch);
                Clump { root, normal, base, curled: Vec::new(), frames: Vec::new(), arc: Vec::new(), strength: f.clump, members: Vec::new(), loose: Vec::new(), group: sources[near].group, lock: sources[near].lock }
            })
            .collect()
    };
    let clump_sources: Vec<Source> = clumps.iter().enumerate().map(|(i, c)| Source { root: c.root, normal: c.normal, offsets: c.base.iter().map(|p| *p - c.root).collect(), arc: curve::arc_lengths(&c.base), group: if f.clumps == 0 { sources[i].group } else { c.group }, lock: c.lock, gone: false }).collect();
    let clump_roots: Vec<Vec3> = clumps.iter().map(|c| c.root).collect();
    let clump_spacing = if f.clumps == 0 { spacing } else { (scalp.hair_area() / clumps.len().max(1) as f32).sqrt() };
    let clump_grid = Grid::new(&clump_roots, 2.0 * clump_spacing);
    for (k, fo) in followers.iter_mut().enumerate() {
        let me = Source { root: fo.root, normal: fo.normal, offsets: fo.path.iter().map(|p| *p - fo.root).collect(), arc: curve::arc_lengths(&fo.path), group: sources[fo.guide].group, lock: sources[fo.guide].lock, gone: false };
        clump_grid.near(fo.root, NEIGHBOURS, &mut scratch);
        let same = scratch.iter().find(|(_, c)| (keep < 0.5 || clumps[*c as usize].lock == me.lock) && coherent(&me, &clump_sources[*c as usize], clump_sources[*c as usize].root.distance(fo.root)));
        fo.clump = same.or(scratch.first()).map_or(0, |c| c.1 as usize);
        if same.is_some() || f.rope > 0.0 {
            clumps[fo.clump].members.push(k as u32);
        } else {
            clumps[fo.clump].loose.push(k as u32);
        }
    }
    for (ci, c) in clumps.iter_mut().enumerate().filter(|(_, c)| !(c.members.is_empty() && c.loose.is_empty())) {
        let mut rng = Rng::derive(clump_seed, ci as u64);
        let near = sources.iter().enumerate().map(|(i, s)| (s.root.distance_squared(c.root), i)).fold((f32::INFINITY, 0), |m, x| if x.0 < m.0 { x } else { m }).1;
        let g = &groom.guides[near];
        c.strength = (f.clump * (1.0 + 0.6 * f.clump_noise * rng.signed())).clamp(-0.4, 1.5) * (1.0 - g.gather.clamp(-1.0, 1.0)).max(0.0) * smoothstep(0.01, 0.035, curve::length(&c.base)) + g.gather.clamp(0.0, 1.0);
        let frames = curve::frames(&c.base, c.normal);
        let jitter = 1.0 - 0.85 * g.shape.flatness.clamp(0.0, 1.0);
        let curl = if g.curl.is_none() { Curl::default() } else { Curl { phase: g.curl.phase + jitter * rng.unit(), radius: g.curl.radius * (1.0 + 0.15 * rng.signed()), ..g.curl } };
        let mut curled = coil::curl_path(&c.base, &frames, &curl, &g.shape, samples);
        if let Some(p) = g.plait {
            let fr = curve::frames(&curled, c.normal);
            curled = coil::plait_path(&curled, &fr, &p);
        }
        if f.clump_noise > 0.0 {
            let fr = curve::frames(&curled, c.normal);
            let arc = curve::arc_lengths(&curled);
            let len = arc.last().copied().unwrap_or(0.0).max(1e-6);
            let wobble = f.clump_noise * (0.002 + 0.03 * len);
            let (fa, fb, pa, pb) = (rng.range(2.0, 6.0), rng.range(2.0, 6.0), rng.unit(), rng.unit());
            for ((p, fr), s) in curled.iter_mut().zip(&fr).zip(&arc) {
                let t = s / len;
                let a = std::f32::consts::TAU * (fa * s + pa);
                let b = std::f32::consts::TAU * (fb * s + pb);
                *p += (fr.n * a.sin() + fr.b * b.sin()) * (wobble * t);
            }
        }
        c.frames = curve::frames(&curled, c.normal);
        c.arc = curve::arc_lengths(&curled);
        c.curled = curled;
    }
    let profile = |t: f32, early: f32| -> f32 { smoothstep(0.15, 1.0, t) * (1.0 - early) + smoothstep(0.0, 0.12, t) * early };
    let pull_seed = hash(groom.seed, 0x5C1A);
    let mut paths: Vec<Vec<Vec3>> = vec![Vec::new(); followers.len()];
    for (ci, c) in clumps.iter().enumerate().filter(|(_, c)| !c.curled.is_empty()) {
        let n = c.curled.len();
        let along: Vec<Vec3> = (0..n).map(|k| c.curled[k] - c.base.get(k).copied().unwrap_or(c.curled[k])).collect();
        for m in &c.members {
            let fo = &followers[*m as usize];
            let p: Vec<Vec3> = fo
                .path
                .iter()
                .enumerate()
                .map(|(k, q)| {
                    let t = k as f32 / (n.max(2) - 1) as f32;
                    let carried = *q + along.get(k).copied().unwrap_or(Vec3::ZERO);
                    let s = (c.strength * profile(t, f.clump_profile.clamp(0.0, 1.0))).clamp(-0.4, 0.985);
                    c.curled[k.min(n - 1)] + (carried - c.curled[k.min(n - 1)]) * (1.0 - s)
                })
                .collect();
            paths[*m as usize] = p;
        }
        for m in &c.loose {
            paths[*m as usize] = followers[*m as usize].path.iter().enumerate().map(|(k, q)| *q + along.get(k).copied().unwrap_or(Vec3::ZERO)).collect();
        }
        let members = &c.members;
        if f.rope > 0.0 {
            let len = c.arc.last().copied().unwrap_or(0.0).max(1e-6);
            for m in members {
                let root_gap = followers[*m as usize].root.distance(c.root).max(f.rope);
                for (j, q) in paths[*m as usize].iter_mut().enumerate() {
                    let k = j.min(n - 1);
                    let t = c.arc[k] / len;
                    let lim = (root_gap + (f.rope - root_gap) * smoothstep(0.0, 0.06, t)) * (1.0 - 0.7 * smoothstep(0.93, 1.0, t));
                    let d = *q - c.curled[k];
                    let r = d.length();
                    if r > lim {
                        *q = c.curled[k] + d * (lim / r);
                    }
                }
            }
        }
        if members.len() < 4 {
            continue;
        }
        let plies = f.plies.clamp(0, 4) as usize;
        let mut rng = Rng::derive(pull_seed, ci as u64);
        if plies >= 2 {
            let along_root = (c.curled.get(1).copied().unwrap_or(c.root) - c.root).normalize_or_zero();
            let u = (along_root - c.normal * along_root.dot(c.normal)).try_normalize().unwrap_or_else(|| c.normal.any_orthonormal_vector());
            let v = c.normal.cross(u);
            let radius = members.iter().map(|m| followers[*m as usize].root.distance(c.root)).sum::<f32>() / members.len() as f32;
            let len = c.arc.last().copied().unwrap_or(0.0).max(1e-6);
            let spin = rng.unit();
            for m in members {
                let fo = &followers[*m as usize];
                let d = fo.root - c.root;
                let ang = d.dot(v).atan2(d.dot(u)) / std::f32::consts::TAU + 0.5;
                let k = ((ang * plies as f32) as usize).min(plies - 1);
                let p = &mut paths[*m as usize];
                for (j, q) in p.iter_mut().enumerate() {
                    let t = c.arc[j.min(n - 1)] / len;
                    let s = (c.strength * profile(t, f.clump_profile.clamp(0.0, 1.0))).clamp(0.0, 0.985);
                    let r = 0.55 * radius * (1.0 - s).max(0.25);
                    let phi = std::f32::consts::TAU * (k as f32 / plies as f32 + f.twist * c.arc[j.min(n - 1)] + spin);
                    let fr = c.frames[j.min(n - 1)];
                    let centre = c.curled[j.min(n - 1)] + (fr.n * phi.cos() + fr.b * phi.sin()) * r;
                    let w = 0.85 * smoothstep(0.0, 0.1, t);
                    *q = centre + (*q - centre) * (1.0 - w);
                }
            }
        } else if f.sub_clumps > 0 && f.sub_clump.abs() > 0.0 {
            let grown = smoothstep(0.01, 0.035, curve::length(&c.base));
            let subs = (f.sub_clumps as usize).min(members.len() / 3).max(1);
            let centres: Vec<u32> = (0..subs).map(|k| members[(k * members.len() / subs + rng.below(members.len() / subs)) % members.len()]).collect();
            let fixed: Vec<Vec<Vec3>> = centres.iter().map(|m| paths[*m as usize].clone()).collect();
            for m in members {
                let r = followers[*m as usize].root;
                let (best, _) = centres.iter().enumerate().map(|(i, c)| (i, followers[*c as usize].root.distance_squared(r))).fold((0, f32::INFINITY), |a, b| if b.1 < a.1 { b } else { a });
                let sub = &fixed[best];
                let p = &mut paths[*m as usize];
                for (j, q) in p.iter_mut().enumerate() {
                    let t = j as f32 / (n.max(2) - 1) as f32;
                    let s = (f.sub_clump * grown * smoothstep(0.25, 1.0, t)).clamp(-0.4, 0.95);
                    *q = sub[j.min(sub.len() - 1)] + (*q - sub[j.min(sub.len() - 1)]) * (1.0 - s);
                }
            }
        }
    }
    let base = groom.pigment;
    let fibre_seed = hash(groom.seed, 0xF1B2);
    let mut per_guide = vec![0u32; groom.guides.len()];
    let stations: Vec<(f32, f32, [f32; 3])> = (0..samples)
        .map(|k| {
            let t = k as f32 / (samples - 1) as f32;
            let (root, tip) = (1.0 - smoothstep(0.1, 0.35, t), smoothstep(0.6, 0.9, t));
            (1.0 - 0.85 * smoothstep(0.8, 1.0, t), t.powf(1.5), [root, (1.0 - root - tip).max(0.0), tip])
        })
        .collect();
    let wanted = (followers.len() + if opts.guides { sources.len() } else { 0 }) * samples;
    out.points.reserve(wanted);
    out.radius.reserve(wanted);
    out.colour.reserve(wanted);
    let emit = |out: &mut Fibres, path: &[Vec3], gi: usize, id: u32, is_guide: bool, root: Vec3, scale_len: f32, scale_width: f32, rng: &mut Rng| {
        let g = &groom.guides[gi];
        let mut end = g.end * scale_len;
        if !is_guide {
            end *= 1.0 - 0.2 * g.stagger.clamp(0.0, 1.0) * rng.unit();
        }
        if let Some(e) = groom.fibre_ends.get(&id) {
            end = end.min(*e);
        }
        for c in &groom.cuts {
            if let Some(fr) = c.first_inside(&curve::truncate(path, end)) {
                end *= fr;
            }
        }
        let pts = curve::truncate(path, end.clamp(0.01, 1.0));
        let grey = rng.unit() < groom.grey;
        let accent = rng.unit() < 0.25;
        let shade = Pigment { melanin: (base.melanin * (1.0 + 0.12 * rng.signed())).clamp(0.0, 1.0), ..base };
        let root_c = shade.colour();
        let tip_c = shade.lightened(groom.tip_lighten).colour();
        let width = groom.width * f.radius_scale * g.thickness * scale_width / opts.lod.clamp(0.05, 1.0).sqrt();
        for (p, (thin, tipward, zone)) in pts.iter().zip(&stations) {
            out.points.push(p.to_array());
            out.radius.push(width * thin);
            let mut c = if grey { GREY } else { mix(root_c, tip_c, *tipward) };
            let zone = [zone[0], zone[1], zone[2], if accent { 1.0 } else { 0.0 }];
            for (z, tint) in g.tint.iter().enumerate() {
                if tint.weight > 0.0 {
                    c = mix(c, tint.colour, tint.weight * zone[z]);
                }
            }
            out.colour.push(c);
        }
        out.root_uv.push(scalp.uv(root));
        out.lock.push(g.lock);
        out.guide.push(gi as u32);
        out.id.push(id);
        out.end.push(end);
        out.is_guide.push(is_guide);
    };
    if opts.guides {
        for (gi, s) in sources.iter().enumerate().filter(|(_, s)| !s.gone) {
            let path: Vec<Vec3> = s.offsets.iter().map(|o| s.root + *o).collect();
            let mut rng = Rng::derive(fibre_seed, gi as u64 * 1024);
            emit(&mut out, &path, gi, gi as u32 * 1024, true, s.root, 1.0, 1.0, &mut rng);
        }
    }
    for (k, fo) in followers.iter().enumerate() {
        let child = per_guide[fo.guide] + 1;
        if child > MAX_CHILDREN {
            continue;
        }
        per_guide[fo.guide] = child;
        let id = fo.guide as u32 * 1024 + child;
        if sources[fo.guide].gone || groom.plucked.contains(&id) {
            continue;
        }
        let mut rng = Rng::derive(fibre_seed, id as u64);
        let mut path = std::mem::take(&mut paths[k]);
        if path.len() != samples {
            path = curve::resample(&fo.path, samples);
        }
        let c = &clumps[fo.clump];
        let n = path.len();
        let mut scale_len = 1.0;
        let mut scale_width = 1.0;
        let d = bare.density_at(&fo.binding);
        if d < 0.6 && rng.unit() > d / 0.6 {
            let len = curve::length(&path).max(1e-4);
            scale_len = (BABY_LENGTH * rng.range(0.5, 1.5) / len).min(1.0);
            scale_width = 0.55;
        }
        if rng.unit() < 0.015 * f.flyaways {
            let dir = Vec2::new(rng.signed(), rng.signed()).normalize_or_zero();
            let amp = rng.range(0.01, 0.03) * f.flyaways.min(1.5);
            for (j, q) in path.iter_mut().enumerate() {
                let t = j as f32 / (n.max(2) - 1) as f32;
                let fr = c.frames.get(j).copied().unwrap_or(Frame { t: Vec3::NEG_Y, n: fo.normal, b: Vec3::X });
                *q += (fr.n * dir.x + fr.b * dir.y) * (amp * t * t);
            }
            scale_len *= rng.range(0.4, 0.95);
            scale_width *= 0.6;
        } else if rng.unit() < 0.5 * f.frizz {
            let amp = 0.0015 * f.frizz * rng.range(0.4, 1.0);
            let (fa, fb, pa, pb) = (rng.range(60.0, 120.0), rng.range(60.0, 120.0), rng.unit(), rng.unit());
            let arc = curve::arc_lengths(&path);
            for (j, q) in path.iter_mut().enumerate() {
                let t = j as f32 / (n.max(2) - 1) as f32;
                let fr = c.frames.get(j).copied().unwrap_or(Frame { t: Vec3::NEG_Y, n: fo.normal, b: Vec3::X });
                let s = arc[j];
                *q += (fr.n * (std::f32::consts::TAU * (fa * s + pa)).sin() + fr.b * (std::f32::consts::TAU * (fb * s + pb)).sin()) * (amp * smoothstep(0.0, 0.2, t));
            }
        }
        emit(&mut out, &path, fo.guide, id, false, fo.root, scale_len, scale_width, &mut rng);
    }
    out
}
