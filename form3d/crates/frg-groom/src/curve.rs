use glam::Vec3;

/// Cumulative arc length at each point, starting at 0.
pub fn arc_lengths(p: &[Vec3]) -> Vec<f32> {
    let mut out = Vec::with_capacity(p.len());
    let mut s = 0.0;
    for (i, q) in p.iter().enumerate() {
        if i > 0 {
            s += q.distance(p[i - 1]);
        }
        out.push(s);
    }
    out
}

pub fn length(p: &[Vec3]) -> f32 {
    p.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point at arc length `s` along `p` (linear between points, clamped to the ends).
pub fn at(p: &[Vec3], cum: &[f32], s: f32) -> Vec3 {
    match p.len() {
        0 => Vec3::ZERO,
        1 => p[0],
        n => {
            if s <= 0.0 {
                return p[0];
            }
            if s >= cum[n - 1] {
                return p[n - 1];
            }
            let k = cum.partition_point(|c| *c <= s).clamp(1, n - 1);
            let span = (cum[k] - cum[k - 1]).max(1e-12);
            p[k - 1].lerp(p[k], (s - cum[k - 1]) / span)
        }
    }
}

/// `n` points at equal arc length along `p`, the first and last kept.
pub fn resample(p: &[Vec3], n: usize) -> Vec<Vec3> {
    if p.is_empty() || n == 0 {
        return Vec::new();
    }
    let cum = arc_lengths(p);
    let total = *cum.last().unwrap_or(&0.0);
    (0..n).map(|i| at(p, &cum, total * i as f32 / (n.max(2) - 1) as f32)).collect()
}

/// `n` points at equal arc length along the centripetal Catmull-Rom spline through `p`.
pub fn smooth_resample(p: &[Vec3], n: usize) -> Vec<Vec3> {
    if p.len() < 3 {
        return resample(p, n);
    }
    let dense = spline(p, 8);
    resample(&dense, n)
}

/// The centripetal Catmull-Rom spline through `p` with `per` points per span.
pub fn spline(p: &[Vec3], per: usize) -> Vec<Vec3> {
    let m = p.len();
    let get = |i: isize| -> Vec3 {
        if i < 0 {
            2.0 * p[0] - p[1]
        } else if i as usize >= m {
            2.0 * p[m - 1] - p[m - 2]
        } else {
            p[i as usize]
        }
    };
    let mut out = Vec::with_capacity((m - 1) * per + 1);
    for i in 0..m - 1 {
        let (p0, p1, p2, p3) = (get(i as isize - 1), get(i as isize), get(i as isize + 1), get(i as isize + 2));
        let knot = |a: Vec3, b: Vec3| a.distance(b).max(1e-9).sqrt();
        let t1 = knot(p0, p1);
        let t2 = t1 + knot(p1, p2);
        let t3 = t2 + knot(p2, p3);
        for k in 0..per {
            let t = t1 + (t2 - t1) * k as f32 / per as f32;
            let a1 = p0 * ((t1 - t) / t1) + p1 * (t / t1);
            let a2 = p1 * ((t2 - t) / (t2 - t1)) + p2 * ((t - t1) / (t2 - t1));
            let a3 = p2 * ((t3 - t) / (t3 - t2)) + p3 * ((t - t2) / (t3 - t2));
            let b1 = a1 * ((t2 - t) / t2) + a2 * (t / t2);
            let b2 = a2 * ((t3 - t) / (t3 - t1)) + a3 * ((t - t1) / (t3 - t1));
            out.push(b1 * ((t2 - t) / (t2 - t1)) + b2 * ((t - t1) / (t2 - t1)));
        }
    }
    out.push(p[m - 1]);
    out
}

/// A frame along a polyline: unit tangent, normal and binormal.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub t: Vec3,
    pub n: Vec3,
    pub b: Vec3,
}

fn any_perpendicular(t: Vec3, hint: Vec3) -> Vec3 {
    let n = hint - t * hint.dot(t);
    if n.length_squared() > 1e-10 {
        return n.normalize();
    }
    let alt = if t.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    (alt - t * alt.dot(t)).normalize()
}

/// Rotation-minimising frames along `p` by the double reflection method (Wang, Juttler, Zheng and Liu 2008),
/// starting from the normal nearest `hint` at the first point.
pub fn frames(p: &[Vec3], hint: Vec3) -> Vec<Frame> {
    let n = p.len();
    if n == 0 {
        return Vec::new();
    }
    let tangent = |i: usize| -> Vec3 {
        let d = if n == 1 {
            Vec3::Y
        } else if i == 0 {
            p[1] - p[0]
        } else if i == n - 1 {
            p[n - 1] - p[n - 2]
        } else {
            p[i + 1] - p[i - 1]
        };
        d.try_normalize().unwrap_or(Vec3::Y)
    };
    let t0 = tangent(0);
    let n0 = any_perpendicular(t0, hint);
    let mut out = vec![Frame { t: t0, n: n0, b: t0.cross(n0) }];
    for i in 1..n {
        let prev = out[i - 1];
        let ti = tangent(i);
        let v1 = p[i] - p[i - 1];
        let c1 = v1.length_squared();
        let (r_l, t_l) = if c1 > 1e-20 {
            (prev.n - v1 * (2.0 / c1 * v1.dot(prev.n)), prev.t - v1 * (2.0 / c1 * v1.dot(prev.t)))
        } else {
            (prev.n, prev.t)
        };
        let v2 = ti - t_l;
        let c2 = v2.length_squared();
        let ni = if c2 > 1e-20 { r_l - v2 * (2.0 / c2 * v2.dot(r_l)) } else { r_l };
        let ni = any_perpendicular(ti, ni);
        out.push(Frame { t: ti, n: ni, b: ti.cross(ni) });
    }
    out
}

/// Laplacian smoothing of the inner points, `passes` times by `amount`, keeping the first point and each span
/// length: the bends soften and the length stays.
pub fn soften(p: &mut [Vec3], amount: f32, passes: usize) {
    let n = p.len();
    if n < 3 || amount <= 0.0 {
        return;
    }
    let spans: Vec<f32> = p.windows(2).map(|w| w[0].distance(w[1])).collect();
    for _ in 0..passes {
        let old = p.to_vec();
        for i in 1..n {
            let target = if i + 1 < n { 0.5 * (old[i - 1] + old[i + 1]) } else { old[i] };
            p[i] = old[i].lerp(target, amount);
        }
        for i in 1..n {
            let d = (p[i] - p[i - 1]).try_normalize().unwrap_or(Vec3::NEG_Y);
            p[i] = p[i - 1] + d * spans[i - 1];
        }
    }
}

/// The part of `p` up to arc fraction `end` (0 to 1), resampled to the same number of points by station: the cut
/// falls at a fractional station, and each new point sits at the same fraction of that station count along the
/// old points, so points keep the spacing the stations had (on stations at equal arc length, the same as spacing
/// by arc length).
pub fn truncate(p: &[Vec3], end: f32) -> Vec<Vec3> {
    if end >= 0.9999 {
        return p.to_vec();
    }
    let n = p.len();
    if n < 2 {
        return p.to_vec();
    }
    let cum = arc_lengths(p);
    let total = *cum.last().unwrap_or(&0.0);
    let cut = total * end.max(0.0);
    let k = cum.partition_point(|c| *c < cut).clamp(1, n - 1);
    let span = (cum[k] - cum[k - 1]).max(1e-12);
    let station = (k - 1) as f32 + ((cut - cum[k - 1]) / span).clamp(0.0, 1.0);
    (0..n)
        .map(|i| {
            let s = station * i as f32 / (n - 1) as f32;
            let j = (s.floor() as usize).min(n - 2);
            p[j].lerp(p[j + 1], s - j as f32)
        })
        .collect()
}
