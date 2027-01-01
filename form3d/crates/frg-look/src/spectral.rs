use std::sync::LazyLock;

use glam::{Mat3, Vec3};

pub const LAMBDA_MIN: f32 = 400.0;
pub const LAMBDA_STEP: f32 = 5.0;
pub const SAMPLES: usize = 61;

/// A spectral quantity sampled every 5 nm from 400 to 700 nm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spectrum(pub [f32; SAMPLES]);

impl Spectrum {
    pub fn from_fn(f: impl Fn(f32) -> f32) -> Spectrum {
        let mut s = [0.0; SAMPLES];
        for (i, v) in s.iter_mut().enumerate() {
            *v = f(wavelength(i));
        }
        Spectrum(s)
    }

    pub fn constant(v: f32) -> Spectrum {
        Spectrum([v; SAMPLES])
    }

    pub fn map(&self, f: impl Fn(f32) -> f32) -> Spectrum {
        let mut s = self.0;
        for v in &mut s {
            *v = f(*v);
        }
        Spectrum(s)
    }

    pub fn zip(&self, other: &Spectrum, f: impl Fn(f32, f32) -> f32) -> Spectrum {
        let mut s = self.0;
        for (v, o) in s.iter_mut().zip(other.0.iter()) {
            *v = f(*v, *o);
        }
        Spectrum(s)
    }

    pub fn scale(&self, k: f32) -> Spectrum {
        self.map(|v| v * k)
    }

    pub fn add(&self, other: &Spectrum) -> Spectrum {
        self.zip(other, |a, b| a + b)
    }

    /// The value at a wavelength in nanometres, linear between samples and held at the ends.
    pub fn at(&self, nm: f32) -> f32 {
        let x = ((nm - LAMBDA_MIN) / LAMBDA_STEP).clamp(0.0, (SAMPLES - 1) as f32);
        let i = (x.floor() as usize).min(SAMPLES - 2);
        let t = x - i as f32;
        self.0[i] * (1.0 - t) + self.0[i + 1] * t
    }
}

/// e to the `x`, to within two units in the last place, in steps a compiler takes for several samples at once.
#[inline(always)]
pub(crate) fn exp(x: f32) -> f32 {
    const WHOLE: f32 = 12_582_912.0;
    const HIGH: f32 = 355.0 / 512.0;
    const LOW: f32 = (std::f64::consts::LN_2 - 355.0 / 512.0) as f32;
    let x = x.clamp(-87.0, 88.0);
    let held = x * std::f32::consts::LOG2_E + WHOLE;
    let n = held - WHOLE;
    let r = (x - n * HIGH) - n * LOW;
    let rest = 1.0 / 2.0 + r * (1.0 / 6.0 + r * (1.0 / 24.0 + r * (1.0 / 120.0 + r * (1.0 / 720.0 + r * (1.0 / 5040.0)))));
    let scale = f32::from_bits(held.to_bits().wrapping_sub(WHOLE.to_bits()).wrapping_add(127) << 23);
    (r * r * rest + r + 1.0) * scale
}

pub fn wavelength(i: usize) -> f32 {
    LAMBDA_MIN + LAMBDA_STEP * i as f32
}

fn lobe(nm: f32, alpha: f32, beta: f32, below: f32, above: f32) -> f32 {
    let t = (nm - beta) * if nm < beta { below } else { above };
    alpha * (-0.5 * t * t).exp()
}

/// The CIE 1931 2 degree colour matching functions by the multi-lobe piecewise Gaussian fit of Wyman, Sloan and
/// Shirley (JCGT 2(2), 2013), as published equations.
pub fn cmf(nm: f32) -> [f32; 3] {
    let x = lobe(nm, 0.362, 442.0, 0.0624, 0.0374) + lobe(nm, 1.056, 599.8, 0.0264, 0.0323) + lobe(nm, -0.065, 501.1, 0.0490, 0.0382);
    let y = lobe(nm, 0.821, 568.8, 0.0213, 0.0247) + lobe(nm, 0.286, 530.9, 0.0613, 0.0322);
    let z = lobe(nm, 1.217, 437.0, 0.0845, 0.0278) + lobe(nm, 0.681, 459.0, 0.0385, 0.0725);
    [x, y, z]
}

/// `cmf` at every sample, and their sum: the same for every colour.
static MATCHING: LazyLock<([Vec3; SAMPLES], Vec3)> = LazyLock::new(|| {
    let rows: [Vec3; SAMPLES] = std::array::from_fn(|i| Vec3::from(cmf(wavelength(i))));
    (rows, rows.iter().fold(Vec3::ZERO, |sum, r| sum + *r))
});

/// Tristimulus values of a reflectance under the equal-energy illuminant E, each channel normalised so a perfect
/// white reflector gives exactly (1, 1, 1).
pub fn xyz(reflectance: &Spectrum) -> Vec3 {
    let (rows, all) = &*MATCHING;
    let mut sum = Vec3::ZERO;
    for (row, r) in rows.iter().zip(&reflectance.0) {
        sum += *row * *r;
    }
    sum / *all
}

/// A set of RGB primaries and white point as CIE xy chromaticities.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Primaries {
    pub red: [f32; 2],
    pub green: [f32; 2],
    pub blue: [f32; 2],
    pub white: [f32; 2],
}

pub const SRGB: Primaries = Primaries { red: [0.64, 0.33], green: [0.30, 0.60], blue: [0.15, 0.06], white: [0.3127, 0.3290] };
pub const ACESCG: Primaries = Primaries { red: [0.713, 0.293], green: [0.165, 0.830], blue: [0.128, 0.044], white: [0.32168, 0.33767] };
pub const WHITE_E: [f32; 2] = [1.0 / 3.0, 1.0 / 3.0];

fn xy_to_xyz(xy: [f32; 2]) -> Vec3 {
    Vec3::new(xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1])
}

impl Primaries {
    /// The matrix from linear RGB in these primaries to XYZ, white mapping to the white point with Y = 1.
    pub fn to_xyz(&self) -> Mat3 {
        let m = Mat3::from_cols(xy_to_xyz(self.red), xy_to_xyz(self.green), xy_to_xyz(self.blue));
        let s = m.inverse() * xy_to_xyz(self.white);
        Mat3::from_cols(m.x_axis * s.x, m.y_axis * s.y, m.z_axis * s.z)
    }

    /// The matrix from XYZ under the equal-energy white to linear RGB in these primaries, through a Bradford
    /// adaptation from E to this white, so a perfect white reflector under E becomes RGB (1, 1, 1).
    pub fn from_xyz_e(&self) -> Mat3 {
        self.to_xyz().inverse() * bradford(WHITE_E, self.white)
    }
}

/// The Bradford chromatic adaptation from one white to another (both as xy).
pub fn bradford(from: [f32; 2], to: [f32; 2]) -> Mat3 {
    let b = Mat3::from_cols(Vec3::new(0.8951, -0.7502, 0.0389), Vec3::new(0.2664, 1.7135, -0.0685), Vec3::new(-0.1614, 0.0367, 1.0296));
    let s = b * xy_to_xyz(from);
    let d = b * xy_to_xyz(to);
    b.inverse() * Mat3::from_diagonal(d / s) * b
}

static TO_SRGB: LazyLock<Mat3> = LazyLock::new(|| SRGB.from_xyz_e());
static TO_ACESCG: LazyLock<Mat3> = LazyLock::new(|| ACESCG.from_xyz_e());

/// `linear_srgb` and `acescg` of one reflectance.
pub(crate) fn both(reflectance: &Spectrum) -> ([f32; 3], [f32; 3]) {
    let all = xyz(reflectance);
    ((*TO_SRGB * all).to_array(), (*TO_ACESCG * all).to_array())
}

/// Linear sRGB (D65 primaries) of a reflectance under E.
pub fn linear_srgb(reflectance: &Spectrum) -> [f32; 3] {
    (*TO_SRGB * xyz(reflectance)).to_array()
}

/// ACEScg (AP1) of a reflectance under E.
pub fn acescg(reflectance: &Spectrum) -> [f32; 3] {
    (*TO_ACESCG * xyz(reflectance)).to_array()
}

/// Each sRGB channel's spectral response (the positive part of the CMFs carried into linear sRGB), normalised to sum
/// to one; used to reduce a spectral coefficient to one value per channel.
pub fn channel_weights() -> [Spectrum; 3] {
    let m = SRGB.from_xyz_e();
    let mut out = [Spectrum::constant(0.0); 3];
    for i in 0..SAMPLES {
        let rgb = m * Vec3::from(cmf(wavelength(i)));
        for (c, w) in out.iter_mut().enumerate() {
            w.0[i] = rgb[c].max(0.0);
        }
    }
    for w in &mut out {
        let total: f32 = w.0.iter().sum();
        *w = w.scale(1.0 / total.max(1e-12));
    }
    out
}

/// A spectral coefficient reduced to one value per sRGB channel.
pub fn per_channel(s: &Spectrum, weights: &[Spectrum; 3]) -> [f32; 3] {
    let mut out = [0.0; 3];
    for (c, w) in weights.iter().enumerate() {
        out[c] = s.0.iter().zip(w.0.iter()).map(|(a, b)| a * b).sum();
    }
    out
}

pub fn srgb_encode(linear: f32) -> f32 {
    let c = linear.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

pub fn srgb_decode(encoded: f32) -> f32 {
    let c = encoded.clamp(0.0, 1.0);
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance of linear sRGB.
pub fn luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}
