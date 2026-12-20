use glam::{DMat3, DQuat, DVec3, Quat, Vec3};

use crate::model::Settings;
use crate::pose::Pose;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bezier,
    CatmullRom,
    BSpline,
}

pub fn kind_of(name: &str) -> Kind {
    match name {
        "catmull_rom" => Kind::CatmullRom,
        "bspline" => Kind::BSpline,
        _ => Kind::Bezier,
    }
}

fn dv(v: Vec3) -> DVec3 {
    DVec3::new(v.x as f64, v.y as f64, v.z as f64)
}

fn bernstein(n: usize, t: f64) -> Vec<f64> {
    let d = n - 1;
    let mut out = vec![0.0; n];
    let mut c = 1.0;
    for (i, o) in out.iter_mut().enumerate() {
        if i > 0 {
            c = c * (d + 1 - i) as f64 / i as f64;
        }
        *o = c * t.powi(i as i32) * (1.0 - t).powi((d - i) as i32);
    }
    out
}

fn knots(n: usize, p: usize) -> Vec<f64> {
    let spans = n - p;
    let mut k = vec![0.0; p + 1];
    for i in 1..spans {
        k.push(i as f64 / spans as f64);
    }
    k.extend(std::iter::repeat_n(1.0, p + 1));
    k
}

fn bspline_basis(n: usize, t: f64) -> Vec<f64> {
    let p = 3.min(n - 1);
    let k = knots(n, p);
    let t = t.clamp(0.0, 1.0);
    let m = k.len() - 1;
    let mut b = vec![0.0; m];
    for i in 0..m {
        let last = i + 1 == m || k[i + 1] >= 1.0 && k[i] < 1.0;
        if (t >= k[i] && t < k[i + 1]) || (t >= 1.0 && k[i] < k[i + 1] && last && k[i + 1] >= 1.0) {
            b[i] = 1.0;
        }
    }
    for d in 1..=p {
        let mut nb = vec![0.0; m - d];
        for i in 0..m - d {
            let mut v = 0.0;
            let den1 = k[i + d] - k[i];
            if den1 > 0.0 {
                v += (t - k[i]) / den1 * b[i];
            }
            let den2 = k[i + d + 1] - k[i + 1];
            if den2 > 0.0 {
                v += (k[i + d + 1] - t) / den2 * b[i + 1];
            }
            nb[i] = v;
        }
        b = nb;
    }
    b.truncate(n);
    b
}

fn catmull(pts: &[DVec3], t: f64) -> DVec3 {
    let n = pts.len();
    let u = t.clamp(0.0, 1.0) * (n - 1) as f64;
    let i = (u.floor() as usize).min(n - 2);
    let lam = u - i as f64;
    let p1 = pts[i];
    let p2 = pts[i + 1];
    let p0 = if i == 0 { 2.0 * pts[0] - pts[1] } else { pts[i - 1] };
    let p3 = if i + 2 >= n { 2.0 * pts[n - 1] - pts[n - 2] } else { pts[i + 2] };
    let knot = |a: DVec3, b: DVec3| (a.distance(b)).sqrt().max(1e-6);
    let t0 = 0.0;
    let t1 = t0 + knot(p0, p1);
    let t2 = t1 + knot(p1, p2);
    let t3 = t2 + knot(p2, p3);
    let tt = t1 + lam * (t2 - t1);
    let a1 = p0 * ((t1 - tt) / (t1 - t0)) + p1 * ((tt - t0) / (t1 - t0));
    let a2 = p1 * ((t2 - tt) / (t2 - t1)) + p2 * ((tt - t1) / (t2 - t1));
    let a3 = p2 * ((t3 - tt) / (t3 - t2)) + p3 * ((tt - t2) / (t3 - t2));
    let b1 = a1 * ((t2 - tt) / (t2 - t0)) + a2 * ((tt - t0) / (t2 - t0));
    let b2 = a2 * ((t3 - tt) / (t3 - t1)) + a3 * ((tt - t1) / (t3 - t1));
    b1 * ((t2 - tt) / (t2 - t1)) + b2 * ((tt - t1) / (t2 - t1))
}

#[derive(Clone, Copy, PartialEq)]
pub struct Up {
    pub start: DVec3,
    pub end: DVec3,
    pub toward: bool,
}

#[derive(Clone)]
pub struct Curve {
    pub kind: Kind,
    pub pts: Vec<DVec3>,
    ts: Vec<f64>,
    cum: Vec<f64>,
    frames: Vec<(DVec3, DVec3)>,
}

const TABLE: usize = 400;

impl Curve {
    pub fn eval_raw(kind: Kind, pts: &[DVec3], t: f64) -> DVec3 {
        let n = pts.len();
        match kind {
            Kind::CatmullRom => catmull(pts, t),
            Kind::Bezier => bernstein(n, t.clamp(0.0, 1.0)).iter().zip(pts).fold(DVec3::ZERO, |a, (w, p)| a + *p * *w),
            Kind::BSpline => bspline_basis(n, t).iter().zip(pts).fold(DVec3::ZERO, |a, (w, p)| a + *p * *w),
        }
    }

    pub fn new(kind: Kind, pts: Vec<DVec3>, start: Option<DVec3>) -> Curve {
        Curve::with_up(kind, pts, start, None)
    }

    pub fn with_up(kind: Kind, pts: Vec<DVec3>, start: Option<DVec3>, up: Option<&Up>) -> Curve {
        let ts: Vec<f64> = (0..=TABLE).map(|i| i as f64 / TABLE as f64).collect();
        let pos: Vec<DVec3> = ts.iter().map(|t| Curve::eval_raw(kind, &pts, *t)).collect();
        let mut cum = vec![0.0; ts.len()];
        for i in 1..ts.len() {
            cum[i] = cum[i - 1] + pos[i].distance(pos[i - 1]);
        }
        let tan: Vec<DVec3> = (0..ts.len())
            .map(|i| {
                let a = pos[i.saturating_sub(1)];
                let b = pos[(i + 1).min(ts.len() - 1)];
                (b - a).try_normalize().unwrap_or(DVec3::X)
            })
            .collect();
        let mut frames = Vec::with_capacity(ts.len());
        let total = cum[ts.len() - 1].max(1e-15);
        let upat = |i: usize, tn: DVec3| -> Option<DVec3> {
            let u = up?;
            let w = cum[i] / total;
            let v = if u.toward { u.start.lerp(u.end, w) - pos[i] } else { u.start.lerp(u.end, w) };
            let v = v - tn * tn.dot(v);
            v.try_normalize()
        };
        let mut r = upat(0, tan[0])
            .or_else(|| start.map(|s| s - tan[0] * tan[0].dot(s)).and_then(|s| s.try_normalize()))
            .unwrap_or_else(|| tan[0].any_orthonormal_vector());
        frames.push((tan[0], r));
        for i in 1..ts.len() {
            let v1 = pos[i] - pos[i - 1];
            let c1 = v1.length_squared();
            if c1 > 1e-24 {
                let rl = r - v1 * (2.0 / c1 * v1.dot(r));
                let tl = tan[i - 1] - v1 * (2.0 / c1 * v1.dot(tan[i - 1]));
                let v2 = tan[i] - tl;
                let c2 = v2.length_squared();
                r = if c2 > 1e-24 { rl - v2 * (2.0 / c2 * v2.dot(rl)) } else { rl };
            }
            r = (r - tan[i] * tan[i].dot(r)).try_normalize().unwrap_or(tan[i].any_orthonormal_vector());
            if let Some(u) = upat(i, tan[i]) {
                r = u;
            }
            frames.push((tan[i], r));
        }
        Curve { kind, pts, ts, cum, frames }
    }

    pub fn length(&self) -> f64 {
        self.cum[TABLE]
    }

    fn locate(&self, s: f64) -> (usize, f64) {
        let s = s.clamp(0.0, self.length());
        let i = self.cum.partition_point(|c| *c <= s).saturating_sub(1).min(TABLE - 1);
        let span = self.cum[i + 1] - self.cum[i];
        let f = if span > 1e-15 { (s - self.cum[i]) / span } else { 0.0 };
        (i, f)
    }

    pub fn at(&self, s: f64) -> DVec3 {
        let len = self.length();
        if s > len {
            return self.at(len) + self.frame(len).0 * (s - len);
        }
        if s < 0.0 {
            return self.at(0.0) + self.frame(0.0).0 * s;
        }
        let (i, f) = self.locate(s);
        let t = self.ts[i] + f * (self.ts[i + 1] - self.ts[i]);
        Curve::eval_raw(self.kind, &self.pts, t)
    }

    pub fn frame(&self, s: f64) -> (DVec3, DVec3) {
        let (i, f) = self.locate(s);
        let (t0, r0) = self.frames[i];
        let (t1, r1) = self.frames[i + 1];
        let t = (t0 * (1.0 - f) + t1 * f).try_normalize().unwrap_or(t0);
        let r = (r0 * (1.0 - f) + r1 * f).try_normalize().unwrap_or(r0);
        let r = (r - t * t.dot(r)).try_normalize().unwrap_or(r0);
        (t, r)
    }

    pub fn first_frame(&self) -> (DVec3, DVec3) {
        self.frames[0]
    }

    pub fn march(&self, from: f64, chord: f64) -> f64 {
        let a = self.at(from);
        let mut hi = from + chord * 1.5 + 1e-9;
        let mut guard = 0;
        while self.at(hi).distance(a) < chord && guard < 12 {
            hi += chord;
            guard += 1;
        }
        let mut lo = from;
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if self.at(mid).distance(a) < chord {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }
}

pub fn fit(kind: Kind, joints: &[DVec3], n: usize) -> Option<Vec<DVec3>> {
    let m = joints.len();
    if m < 2 || n < 3 {
        return None;
    }
    let mut cum = vec![0.0; m];
    for i in 1..m {
        cum[i] = cum[i - 1] + joints[i].distance(joints[i - 1]);
    }
    let total = cum[m - 1];
    if total < 1e-12 {
        return None;
    }
    let at_len = |s: f64| -> DVec3 {
        let i = cum.partition_point(|c| *c <= s).saturating_sub(1).min(m - 2);
        let span = (cum[i + 1] - cum[i]).max(1e-15);
        joints[i].lerp(joints[i + 1], ((s - cum[i]) / span).clamp(0.0, 1.0))
    };
    if kind == Kind::CatmullRom {
        return Some((0..n).map(|k| at_len(total * k as f64 / (n - 1) as f64)).collect());
    }
    let basis = |t: f64| if kind == Kind::Bezier { bernstein(n, t) } else { bspline_basis(n, t) };
    let u = n - 2;
    let mut ata = vec![vec![0.0; u]; u];
    let mut atb = vec![DVec3::ZERO; u];
    let (p0, pn) = (joints[0], joints[m - 1]);
    for j in 0..m {
        let t = cum[j] / total;
        let b = basis(t);
        let rhs = joints[j] - p0 * b[0] - pn * b[n - 1];
        for a in 0..u {
            for c in 0..u {
                ata[a][c] += b[a + 1] * b[c + 1];
            }
            atb[a] += rhs * b[a + 1];
        }
    }
    for (a, row) in ata.iter_mut().enumerate() {
        row[a] += 1e-9;
    }
    for c in 0..u {
        let mut piv = c;
        for r in c + 1..u {
            if ata[r][c].abs() > ata[piv][c].abs() {
                piv = r;
            }
        }
        ata.swap(c, piv);
        atb.swap(c, piv);
        let d = ata[c][c];
        if d.abs() < 1e-14 {
            return None;
        }
        for r in c + 1..u {
            let f = ata[r][c] / d;
            let pivot_row = ata[c].clone();
            for (k, v) in pivot_row.iter().enumerate().skip(c) {
                ata[r][k] -= f * v;
            }
            let v = atb[c];
            atb[r] -= v * f;
        }
    }
    let mut x = vec![DVec3::ZERO; u];
    for c in (0..u).rev() {
        let mut v = atb[c];
        for k in c + 1..u {
            v -= x[k] * ata[c][k];
        }
        x[c] = v / ata[c][c];
    }
    let mut out = vec![p0];
    out.extend(x);
    out.push(pn);
    Some(out)
}

fn ease(name: &str, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match name {
        "ease_in" => u * u,
        "ease_out" => 1.0 - (1.0 - u) * (1.0 - u),
        "ease_in_out" => u * u * (3.0 - 2.0 * u),
        _ => u,
    }
}

fn basis(f: (DVec3, DVec3)) -> DMat3 {
    DMat3::from_cols(f.0, f.1, f.0.cross(f.1))
}

pub fn solve(p: &mut Pose, nodes: &[usize], old: &[DVec3], new: &[DVec3], set: &Settings, up: Option<(Up, Up)>) -> Option<()> {
    let n = nodes.len();
    if n < 3 {
        return None;
    }
    let kind = kind_of(&set.curve);
    let co = Curve::with_up(kind, old.to_vec(), None, up.as_ref().map(|u| &u.0));
    let (t_old, r_old) = co.first_frame();
    let probe = Curve::new(kind, new.to_vec(), None);
    let carried = DQuat::from_rotation_arc(t_old, probe.first_frame().0) * r_old;
    let cn = Curve::with_up(kind, new.to_vec(), Some(carried), up.as_ref().map(|u| &u.1));
    let pos: Vec<DVec3> = nodes.iter().map(|i| dv(p.pos(*i))).collect();
    let seg: Vec<f64> = (0..n - 1).map(|i| pos[i + 1].distance(pos[i])).collect();
    let total: f64 = seg.iter().sum();
    if total < 1e-12 {
        return None;
    }
    let mut cum = vec![0.0; n];
    for i in 1..n {
        cum[i] = cum[i - 1] + seg[i - 1];
    }
    let mode = set.fit.as_str();
    let amount = match mode {
        "stretch" => 1.0,
        "blend" => set.stretch_amount.clamp(0.0, 1.0) as f64,
        _ => 0.0,
    };
    let (lo, ln) = (co.length(), cn.length());
    let target_len = lo + (ln - lo) * amount;
    let mut so = vec![0.0; n];
    let mut sn = vec![0.0; n];
    if amount > 0.0 {
        for i in 0..n {
            let u = cum[i] / total;
            so[i] = u * lo;
            sn[i] = if set.even_divisions { i as f64 / (n - 1) as f64 * target_len } else { u * target_len };
        }
    } else {
        for i in 1..n {
            so[i] = co.march(so[i - 1], seg[i - 1]);
            sn[i] = cn.march(sn[i - 1], seg[i - 1]);
        }
    }
    let old_world: Vec<Quat> = nodes.iter().map(|i| p.wq[*i]).collect();
    let mut wanted = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = if i + 1 < n { (0.5 * (so[i] + so[i + 1]), 0.5 * (sn[i] + sn[i + 1])) } else { (so[i], sn[i]) };
        let fo = co.frame(a);
        let fnw = cn.frame(b);
        let rel = DQuat::from_mat3(&basis(fnw)) * DQuat::from_mat3(&basis(fo)).inverse();
        let u = if n > 1 { cum[i] / total } else { 0.0 };
        let tw = (set.twist_start as f64 + (set.twist_end as f64 - set.twist_start as f64) * ease(&set.twist_ease, u)).to_radians();
        let twist = if tw.abs() > 1e-12 { DQuat::from_axis_angle(fnw.0, tw) } else { DQuat::IDENTITY };
        let mut q = twist * rel;
        if i + 1 < n {
            let unit = |v: DVec3| v.try_normalize().unwrap_or(DVec3::X);
            let oc = unit(co.at(so[i + 1]) - co.at(so[i]));
            let nc = unit(cn.at(sn[i + 1]) - cn.at(sn[i]));
            let cur = unit(pos[i + 1] - pos[i]);
            let want = DQuat::from_rotation_arc(oc, nc) * cur;
            q = DQuat::from_rotation_arc(unit(q * cur), want) * q;
        }
        let o = old_world[i];
        let w = (q * DQuat::from_xyzw(o.x as f64, o.y as f64, o.z as f64, o.w as f64)).normalize();
        wanted.push(Quat::from_xyzw(w.x as f32, w.y as f32, w.z as f32, w.w as f32).normalize());
    }
    if amount > 0.0 {
        for i in 0..n - 1 {
            let c_new = cn.at(sn[i + 1]).distance(cn.at(sn[i]));
            let r = (c_new / seg[i].max(1e-12)).clamp(0.25, 4.0);
            p.t[nodes[i + 1]] *= r as f32;
        }
    }
    p.fk();
    for i in 0..n {
        p.set_world_rot(nodes[i], wanted[i]);
        p.fk();
    }
    Some(())
}

pub fn default_limits(kind: &str) -> (f64, f64) {
    match kind {
        "tentacle" => (25.0, 45.0),
        "spine" => (15.0, 45.0),
        _ => (20.0, 45.0),
    }
}

fn cone_clamp(d: DVec3, r: DVec3, cone: f64) -> DVec3 {
    let ang = d.dot(r).clamp(-1.0, 1.0).acos();
    if ang <= cone {
        return d;
    }
    let perp = (d - r * r.dot(d)).try_normalize().unwrap_or_else(|| r.any_orthonormal_vector());
    r * cone.cos() + perp * cone.sin()
}

#[allow(clippy::too_many_arguments)]
pub fn drag(p: &mut Pose, base: &Pose, nodes: &[usize], goal: Vec3, mrot: Quat, cone: &[f64], twist: &[f64], ramp: (f64, f64, &str)) -> Option<()> {
    let n = nodes.len();
    if n < 3 || cone.len() + 1 < n || twist.len() + 1 < n {
        return None;
    }
    let mut pts: Vec<DVec3> = nodes.iter().map(|i| dv(p.pos(*i))).collect();
    let seg: Vec<f64> = (0..n - 1).map(|i| pts[i + 1].distance(pts[i])).collect();
    let total: f64 = seg.iter().sum();
    if total < 1e-12 {
        return None;
    }
    let rest: Vec<DVec3> = (0..n - 1)
        .map(|i| {
            let v = mrot * (base.pos(nodes[i + 1]) - base.pos(nodes[i]));
            dv(v).try_normalize().unwrap_or(DVec3::X)
        })
        .collect();
    let root = pts[0];
    let target = dv(goal);
    let forward = |pts: &mut Vec<DVec3>, clamped: &mut usize| {
        pts[0] = root;
        let mut prev: Option<DVec3> = None;
        for i in 0..n - 1 {
            let refd = match prev {
                None => rest[i],
                Some(pd) => (DQuat::from_rotation_arc(rest[i - 1], pd) * rest[i]).normalize(),
            };
            let mut d = (pts[i + 1] - pts[i]).try_normalize().unwrap_or(refd);
            let c = cone[i].to_radians();
            let lim = cone_clamp(d, refd, c);
            if lim.dot(d) < 1.0 - 1e-12 {
                *clamped += 1;
            }
            d = lim;
            pts[i + 1] = pts[i] + d * seg[i];
            prev = Some(d);
        }
    };
    let mut clamped = 0;
    if target.distance(root) >= total {
        let d = (target - root).normalize();
        for i in 0..n - 1 {
            pts[i + 1] = pts[i] + d * seg[i];
        }
        forward(&mut pts, &mut clamped);
    } else {
        for _ in 0..40 {
            pts[n - 1] = target;
            for i in (0..n - 1).rev() {
                let d = (pts[i] - pts[i + 1]).try_normalize().unwrap_or(DVec3::X);
                pts[i] = pts[i + 1] + d * seg[i];
            }
            clamped = 0;
            forward(&mut pts, &mut clamped);
            if pts[n - 1].distance(target) < 1e-6 * total {
                break;
            }
        }
    }
    for i in 0..n - 1 {
        let at = dv(p.pos(nodes[i]));
        let cur = (dv(p.pos(nodes[i + 1])) - at).try_normalize()?;
        let want = (pts[i + 1] - at).try_normalize()?;
        let d = DQuat::from_rotation_arc(cur, want);
        let r = Quat::from_xyzw(d.x as f32, d.y as f32, d.z as f32, d.w as f32) * p.wq[nodes[i]];
        p.set_world_rot(nodes[i], r.normalize());
        p.fk();
        let roll_at = |k: usize| -> f64 {
            let u = seg[..k].iter().sum::<f64>() / total;
            ramp.0 + (ramp.1 - ramp.0) * ease(ramp.2, u)
        };
        let incr = (roll_at(i) - if i == 0 { 0.0 } else { roll_at(i - 1) }).to_radians() as f32;
        if incr.abs() > 1e-9 {
            let axis = Vec3::new(want.x as f32, want.y as f32, want.z as f32);
            let rolled = Quat::from_axis_angle(axis, incr) * p.wq[nodes[i]];
            p.set_world_rot(nodes[i], rolled.normalize());
            p.fk();
        }
        if i >= 1 {
            let (par, nd) = (nodes[i - 1], nodes[i]);
            let axis = (base.wq[nd].inverse() * (base.pos(nodes[i + 1]) - base.pos(nd))).normalize_or_zero();
            if axis != Vec3::ZERO {
                let rel_rest = base.wq[par].inverse() * base.wq[nd];
                let rel_now = p.wq[par].inverse() * p.wq[nd];
                let dq = rel_rest.inverse() * rel_now;
                let dq = if dq.w < 0.0 { -dq } else { dq };
                let ang = 2.0 * (Vec3::new(dq.x, dq.y, dq.z).dot(axis)).atan2(dq.w);
                let lim = (twist[i] as f32).to_radians();
                if ang.abs() > lim {
                    let fix = Quat::from_axis_angle(axis, ang.signum() * lim - ang);
                    let world = p.wq[par] * rel_rest * (dq * fix);
                    p.set_world_rot(nd, world.normalize());
                    p.fk();
                }
            }
        }
    }
    Some(())
}
