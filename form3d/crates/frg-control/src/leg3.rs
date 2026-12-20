use glam::{DVec3, Quat, Vec3};

use crate::pose::Pose;

#[derive(Clone, Copy)]
pub struct Params {
    pub b: [f64; 2],
    pub hock_min: f64,
    pub hock_max: f64,
    pub soft: f64,
    pub stretch: f64,
    pub plain_stretch: f64,
    pub plain_soft: f64,
}

struct Model {
    l: [f64; 3],
    f1: f64,
    f2: f64,
    omega: f64,
    b: [f64; 2],
}

impl Model {
    fn points(&self, s: f64) -> [DVec3; 3] {
        let f1 = self.f1 + self.b[0] * s;
        let f2 = self.f2 + self.b[1] * s;
        let d2 = DVec3::new(f1.cos(), f1.sin(), 0.0);
        let e = DVec3::new(-f1.sin(), f1.cos(), 0.0);
        let d3 = d2 * f2.cos() + (e * self.omega.cos() + DVec3::Z * self.omega.sin()) * f2.sin();
        let sp = DVec3::X * self.l[0];
        let kp = sp + d2 * self.l[1];
        [sp, kp, kp + d3 * self.l[2]]
    }

    fn reach(&self, s: f64) -> f64 {
        self.points(s)[2].length()
    }
}

fn dv(v: Vec3) -> DVec3 {
    DVec3::new(v.x as f64, v.y as f64, v.z as f64)
}

fn fv(v: DVec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}

fn angle(a: DVec3, b: DVec3) -> f64 {
    a.dot(b).clamp(-1.0, 1.0).acos()
}

pub fn flexion(p: &Pose, chain: &[usize]) -> Option<[f64; 2]> {
    if chain.len() < 4 {
        return None;
    }
    let (h, s, k, e) = (dv(p.pos(chain[0])), dv(p.pos(chain[1])), dv(p.pos(chain[2])), dv(p.pos(chain[chain.len() - 1])));
    let (d1, d2, d3) = ((s - h).try_normalize()?, (k - s).try_normalize()?, (e - k).try_normalize()?);
    Some([angle(d1, d2).to_degrees(), angle(d2, d3).to_degrees()])
}

fn bisect(m: &Model, lo: f64, hi: f64, want: f64) -> f64 {
    let (mut a, mut b) = (lo, hi);
    let ga = m.reach(a) - want;
    for _ in 0..60 {
        let mid = 0.5 * (a + b);
        let gm = m.reach(mid) - want;
        if (gm < 0.0) == (ga < 0.0) {
            a = mid;
        } else {
            b = mid;
        }
    }
    0.5 * (a + b)
}

fn solve_s(m: &Model, lo: f64, hi: f64, want: f64) -> f64 {
    if hi - lo < 1e-12 {
        return lo.clamp(lo, hi);
    }
    const N: usize = 96;
    let xs: Vec<f64> = (0..=N).map(|i| lo + (hi - lo) * i as f64 / N as f64).collect();
    let rs: Vec<f64> = xs.iter().map(|x| m.reach(*x)).collect();
    let mut best: Option<f64> = None;
    for i in 0..N {
        let (ga, gb) = (rs[i] - want, rs[i + 1] - want);
        if ga == 0.0 {
            let s = xs[i];
            if best.is_none_or(|b| s.abs() < b.abs()) {
                best = Some(s);
            }
        } else if (ga < 0.0) != (gb < 0.0) && gb != 0.0 {
            let s = bisect(m, xs[i], xs[i + 1], want);
            if best.is_none_or(|b| s.abs() < b.abs()) {
                best = Some(s);
            }
        }
    }
    if let Some(s) = best {
        return s;
    }
    if (rs[N] - want).abs() < 1e-12 {
        return xs[N];
    }
    let (mut ai, mut av) = (0, f64::INFINITY);
    for (i, r) in rs.iter().enumerate() {
        let d = (r - want).abs();
        if d < av {
            av = d;
            ai = i;
        }
    }
    xs[ai]
}

fn interval(f_rest: f64, b: f64, lo: f64, hi: f64) -> (f64, f64) {
    if b.abs() < 1e-9 {
        return (f64::NEG_INFINITY, f64::INFINITY);
    }
    let (x, y) = ((lo - f_rest) / b, (hi - f_rest) / b);
    (x.min(y), x.max(y))
}

pub fn solve(p: &mut Pose, chain: &[usize], target: Vec3, end_rot: Quat, pole: Vec3, par: &Params) -> Option<f64> {
    if chain.len() < 4 {
        return None;
    }
    let last = chain[chain.len() - 1];
    let (n0, n1, n2) = (chain[0], chain[1], chain[2]);
    let (ph, ps, pk, pe) = (dv(p.pos(n0)), dv(p.pos(n1)), dv(p.pos(n2)), dv(p.pos(last)));
    let l0 = [(ps - ph).length(), (pk - ps).length(), (pe - pk).length()];
    let (d1, d2, d3) = ((ps - ph).try_normalize()?, (pk - ps).try_normalize()?, (pe - pk).try_normalize()?);
    let tv = dv(target) - ph;
    let dist = tv.length();
    if dist < 1e-9 {
        return None;
    }
    let dir = tv / dist;
    let pole_perp = {
        let pv = dv(pole) - ph;
        let q = pv - dir * pv.dot(dir);
        if q.length() > 1e-9 {
            Some(q.normalize())
        } else {
            None
        }
    };
    let f1 = angle(d1, d2);
    let beta = angle(d2, d3);
    let ytry = d2 - d1 * d1.dot(d2);
    let y = if ytry.length() > 1e-5 {
        ytry.normalize()
    } else {
        let alt = pole_perp.map(|q| q - d1 * q.dot(d1)).filter(|v| v.length() > 1e-6).unwrap_or_else(|| d1.any_orthonormal_vector());
        alt.normalize()
    };
    let z = d1.cross(y);
    let e_world = d1 * (-f1.sin()) + y * f1.cos();
    let omega = if beta < 1e-5 { std::f64::consts::PI } else { d3.dot(z).atan2(d3.dot(e_world)) };

    let b = [par.b[0], par.b[1]];
    let model = Model { l: l0, f1, f2: beta, omega, b };
    let rigid = b[0].abs() < 1e-9 && b[1].abs() < 1e-9;
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    if !rigid {
        let f1lo = 2f64.to_radians().min(f1);
        let f1hi = 170f64.to_radians().max(f1);
        let f2lo = par.hock_min.to_radians().min(beta);
        let f2hi = par.hock_max.to_radians().max(beta);
        for (a, c) in [interval(f1, b[0], f1lo, f1hi), interval(beta, b[1], f2lo, f2hi)] {
            lo = lo.max(a);
            hi = hi.min(c);
        }
        lo = lo.min(0.0);
        hi = hi.max(0.0);
        if !lo.is_finite() || !hi.is_finite() {
            lo = lo.max(-3.5);
            hi = hi.min(3.5);
        }
    } else {
        lo = 0.0;
        hi = 0.0;
    }

    let samples: Vec<f64> = (0..=96).map(|i| model.reach(lo + (hi - lo) * i as f64 / 96.0)).collect();
    let rmax0 = samples.iter().cloned().fold(0.0, f64::max).max(model.reach(0.0));
    let mut scale = 1.0;
    let stretch = par.stretch.max(par.plain_stretch).clamp(0.0, 1.0);
    if stretch > 0.0 && dist > rmax0 {
        scale = (1.0 + (dist / rmax0 - 1.0) * stretch).min(1.5);
    }
    if (scale - 1.0).abs() > 1e-12 {
        for &n in &chain[1..] {
            p.t[n] *= scale as f32;
        }
        p.fk();
    }
    let rmax = rmax0 * scale;
    let rmin = samples.iter().cloned().fold(f64::INFINITY, f64::min).min(model.reach(0.0));
    let rmin = rmin * scale;
    let r0u = model.reach(0.0);
    let r0 = r0u * scale;
    let thr = par.soft.clamp(0.5, 1.0).min(1.0 - par.plain_soft.clamp(0.0, 0.5));
    let start = (thr * rmax).max(r0);
    let mut reach = dist;
    let ds = rmax - start;
    if dist > start {
        reach = if ds > 1e-9 { start + ds * (1.0 - (-(dist - start) / ds).exp()) } else { start };
    }
    reach = reach.clamp(rmin, rmax);
    let want = reach / scale;
    let s = if rigid || (want - r0u).abs() < 1e-12 { 0.0 } else { solve_s(&model, lo, hi, want) };
    let m = &model;
    let pts = m.points(s).map(|v| v * scale);
    let tip = pts[2];
    let tdir = if tip.length() > 1e-12 { tip / tip.length() } else { DVec3::X };
    let q1 = glam::DQuat::from_rotation_arc(tdir, dir);
    let s1 = q1 * pts[0];
    let sp = s1 - dir * s1.dot(dir);
    let mut q = q1;
    let target_perp = pole_perp.or_else(|| {
        let ob = ps - ph;
        let v = ob - dir * ob.dot(dir);
        v.try_normalize()
    });
    if let Some(tp) = target_perp {
        if sp.length() > 1e-9 {
            let a = sp.normalize();
            let ang = dir.dot(a.cross(tp)).atan2(a.dot(tp));
            q = glam::DQuat::from_axis_angle(dir, ang) * q1;
        }
    }
    let ns = ph + q * pts[0];
    let nk = ph + q * pts[1];
    let ne = ph + q * pts[2];
    let hinge_rigid = (b[0] - 1.0).abs() < 1e-9 && b[1].abs() < 1e-9;
    let nk = if hinge_rigid {
        let qa = glam::DQuat::from_rotation_arc(d1, (ns - ph).normalize_or(d1));
        let hock = qa * (pk - ps) * scale;
        let chord = qa * (pe - ps) * scale;
        let qb = glam::DQuat::from_rotation_arc(chord.normalize_or(DVec3::X), (ne - ns).normalize_or(DVec3::X));
        ns + qb * hock
    } else {
        nk
    };

    let swing = |p: &mut Pose, node: usize, from: Vec3, to: Vec3| {
        let (a, b) = (dv(from).normalize_or_zero(), dv(to).normalize_or_zero());
        if a != DVec3::ZERO && b != DVec3::ZERO {
            let d = glam::DQuat::from_rotation_arc(a, b);
            let r = Quat::from_xyzw(d.x as f32, d.y as f32, d.z as f32, d.w as f32) * p.wq[node];
            p.set_world_rot(node, r);
            p.fk();
        }
    };
    let (fs, fk, fe) = (fv(ns), fv(nk), fv(ne));
    let cur = p.pos(n1) - p.pos(n0);
    swing(p, n0, cur, fs - p.pos(n0));
    let cur = p.pos(n2) - p.pos(n1);
    swing(p, n1, cur, fk - p.pos(n1));
    let cur = p.pos(last) - p.pos(n2);
    swing(p, n2, cur, fe - p.pos(n2));
    p.set_world_rot(last, end_rot);
    p.fk();
    Some(s)
}
