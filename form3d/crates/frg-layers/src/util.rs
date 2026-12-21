use glam::Vec3;

pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if e0 == e1 {
        return if x < e0 { 0.0 } else { 1.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn bell(x: f32) -> f32 {
    let q = 1.0 - x * x;
    if q <= 0.0 {
        0.0
    } else {
        q * q * q
    }
}

pub(crate) fn lobe(cos: f32, power: i32) -> f32 {
    ((1.0 + cos.clamp(-1.0, 1.0)) * 0.5).powi(power)
}

pub(crate) fn window(t: f32, lo: f32, hi: f32, edge: f32) -> f32 {
    smoothstep(lo - edge, lo, t) * (1.0 - smoothstep(hi, hi + edge, t))
}

pub(crate) fn normals(positions: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for t in triangles {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        acc[a] += n;
        acc[b] += n;
        acc[c] += n;
    }
    acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y)).collect()
}

pub(crate) fn range(x: f32, lo: f32, hi: f32, neutral: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        neutral
    }
}

pub(crate) fn finite(name: &str, values: &[f32]) -> Result<(), String> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(format!("{name} holds a value that is not a number"))
    }
}
