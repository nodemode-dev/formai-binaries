/// A 32-bit integer hash with good avalanche (Wellons's "lowbias32" constants, public domain).
pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

pub fn hash2(a: i32, b: i32, seed: u32) -> u32 {
    hash((a as u32) ^ hash((b as u32) ^ hash(seed)))
}

pub fn hash3(a: i32, b: i32, c: i32, seed: u32) -> u32 {
    hash((a as u32) ^ hash((b as u32) ^ hash((c as u32) ^ hash(seed))))
}

/// A hash as a value in [0, 1).
pub fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// A seeded generator (splitmix64), so every procedural result depends only on its seed.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A value in [0, 1).
    pub fn uniform(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / 16_777_216.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.uniform()
    }

    /// A standard normal value (Box and Muller).
    pub fn normal(&mut self) -> f32 {
        let u = self.uniform().max(1e-7);
        let v = self.uniform();
        (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
    }
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn wrap(i: i32, period: i32) -> i32 {
    if period <= 0 {
        i
    } else {
        i.rem_euclid(period)
    }
}

/// Value noise in [0, 1) on the plane, periodic with `px` by `py` lattice cells: lattice coordinates are wrapped before
/// they are hashed, so the field has no seam. A period of 0 means not periodic on that axis.
pub fn value2(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (fade(x - ix as f32), fade(y - iy as f32));
    let v = |dx: i32, dy: i32| unit(hash2(wrap(ix + dx, px), wrap(iy + dy, py), seed));
    let a = v(0, 0) + (v(1, 0) - v(0, 0)) * fx;
    let b = v(0, 1) + (v(1, 1) - v(0, 1)) * fx;
    a + (b - a) * fy
}

/// Fractal sum of `value2`, each octave at twice the frequency and twice the period, normalised to [0, 1).
pub fn fbm2(x: f32, y: f32, px: i32, py: i32, octaves: u32, gain: f32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves.max(1) {
        let k = 1 << o;
        sum += amp * value2(x * f, y * f, px * k, py * k, seed.wrapping_add(o * 0x51ed));
        norm += amp;
        amp *= gain;
        f *= 2.0;
    }
    sum / norm
}

/// Value noise in [0, 1) in space, not periodic.
pub fn value3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let (ix, iy, iz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let (fx, fy, fz) = (fade(x - ix as f32), fade(y - iy as f32), fade(z - iz as f32));
    let v = |dx: i32, dy: i32, dz: i32| unit(hash3(ix + dx, iy + dy, iz + dz, seed));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(v(0, 0, 0), v(1, 0, 0), fx);
    let x10 = lerp(v(0, 1, 0), v(1, 1, 0), fx);
    let x01 = lerp(v(0, 0, 1), v(1, 0, 1), fx);
    let x11 = lerp(v(0, 1, 1), v(1, 1, 1), fx);
    lerp(lerp(x00, x10, fy), lerp(x01, x11, fy), fz)
}

pub fn fbm3(x: f32, y: f32, z: f32, octaves: u32, gain: f32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves.max(1) {
        sum += amp * value3(x * f, y * f, z * f, seed.wrapping_add(o * 0x51ed));
        norm += amp;
        amp *= gain;
        f *= 2.0;
    }
    sum / norm
}

/// Cellular noise on the plane with one jittered point per lattice cell, periodic with `px` by `py` cells: the
/// distances to the nearest and second nearest points, and the nearest point's hash.
pub fn cells2(x: f32, y: f32, px: i32, py: i32, jitter: f32, seed: u32) -> (f32, f32, u32) {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (mut f1, mut f2, mut id) = (f32::MAX, f32::MAX, 0u32);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (ix + dx, iy + dy);
            let h = hash2(wrap(cx, px), wrap(cy, py), seed);
            let jx = 0.5 + (unit(h) - 0.5) * jitter;
            let jy = 0.5 + (unit(hash(h)) - 0.5) * jitter;
            let (ddx, ddy) = (cx as f32 + jx - x, cy as f32 + jy - y);
            let d = (ddx * ddx + ddy * ddy).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = h;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, f2, id)
}

/// Cellular noise in space: nearest and second nearest distances and the nearest point's hash.
pub fn cells3(x: f32, y: f32, z: f32, seed: u32) -> (f32, f32, u32) {
    let (ix, iy, iz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let (mut f1, mut f2, mut id) = (f32::MAX, f32::MAX, 0u32);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let h = hash3(ix + dx, iy + dy, iz + dz, seed);
                let p = [unit(h), unit(hash(h)), unit(hash(hash(h)))];
                let d = ((ix + dx) as f32 + p[0] - x).hypot((iy + dy) as f32 + p[1] - y).hypot((iz + dz) as f32 + p[2] - z);
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                    id = h;
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    (f1, f2, id)
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A compact bump, (1 - t^2)^2 for |t| < 1, else 0.
pub fn bump(t: f32) -> f32 {
    if t.abs() >= 1.0 {
        0.0
    } else {
        let s = 1.0 - t * t;
        s * s
    }
}
