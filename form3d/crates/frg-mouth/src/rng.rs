/// SplitMix64: a small seeded generator, the same sequence on every target.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng { state: seed ^ 0x9E37_79B9_7F4A_7C15 }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.state)
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    /// Uniform in [-1, 1).
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A hash of a seed and two lattice coordinates to [0, 1).
pub fn hash(seed: u64, x: i64, y: i64) -> f32 {
    let h = mix(seed ^ mix((x as u64).wrapping_mul(0x8CB9_2BA7_2F3D_8DD7) ^ (y as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)));
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Smooth value noise in [-1, 1] on a unit lattice.
pub fn value(seed: u64, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i64, fy as i64);
    let (tx, ty) = (fade(x - fx), fade(y - fy));
    let c = |dx: i64, dy: i64| hash(seed, ix + dx, iy + dy);
    let a = c(0, 0) + (c(1, 0) - c(0, 0)) * tx;
    let b = c(0, 1) + (c(1, 1) - c(0, 1)) * tx;
    (a + (b - a) * ty) * 2.0 - 1.0
}

/// Fractal sum of `octaves` value-noise layers, each twice the frequency and half the amplitude, in about [-1, 1].
pub fn fbm(seed: u64, x: f32, y: f32, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..octaves.max(1) {
        sum += amp * value(seed.wrapping_add(o as u64 * 0x632B_E59B_D9B4_E019), x * freq, y * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

/// Distance to the nearest jittered cell point, in cell units (0 at a point, about 0.5 to 1 between points).
pub fn cells(seed: u64, x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor() as i64, y.floor() as i64);
    let mut best = f32::INFINITY;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (ix + dx, iy + dy);
            let px = cx as f32 + hash(seed, cx, cy);
            let py = cy as f32 + hash(seed ^ 0x5851_F42D_4C95_7F2D, cx, cy);
            best = best.min(((x - px).powi(2) + (y - py).powi(2)).sqrt());
        }
    }
    best
}
