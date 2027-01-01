use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::spectral::{both, channel_weights, exp, luminance, per_channel, Spectrum, SAMPLES};

pub const MELANIN_RANGE: (f32, f32) = (0.0, 0.5);
pub const EPIDERMIS_UM_RANGE: (f32, f32) = (35.0, 160.0);
pub const HEMOGLOBIN_RANGE: (f32, f32) = (0.001, 0.1);

/// The skin's pigment state: epidermal melanin volume fraction and its eumelanin share, epidermis thickness, dermal
/// blood volume fraction and its oxygen saturation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pigment {
    pub melanin: f32,
    pub eumelanin: f32,
    pub epidermis_um: f32,
    pub hemoglobin: f32,
    pub oxygenation: f32,
}

impl Default for Pigment {
    fn default() -> Self {
        Pigment { melanin: 0.06, eumelanin: 0.7, epidermis_um: 90.0, hemoglobin: 0.025, oxygenation: 0.75 }
    }
}

impl Pigment {
    pub fn clamped(&self) -> Pigment {
        Pigment {
            melanin: self.melanin.clamp(MELANIN_RANGE.0, MELANIN_RANGE.1),
            eumelanin: self.eumelanin.clamp(0.0, 1.0),
            epidermis_um: self.epidermis_um.clamp(EPIDERMIS_UM_RANGE.0, EPIDERMIS_UM_RANGE.1),
            hemoglobin: self.hemoglobin.clamp(HEMOGLOBIN_RANGE.0, HEMOGLOBIN_RANGE.1),
            oxygenation: self.oxygenation.clamp(0.0, 1.0),
        }
    }

    pub fn lerp(&self, other: &Pigment, t: f32) -> Pigment {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Pigment {
            melanin: l(self.melanin, other.melanin),
            eumelanin: l(self.eumelanin, other.eumelanin),
            epidermis_um: l(self.epidermis_um, other.epidermis_um),
            hemoglobin: l(self.hemoglobin, other.hemoglobin),
            oxygenation: l(self.oxygenation, other.oxygenation),
        }
    }
}

/// Eumelanin absorption, mm^-1 (Donner and Jensen 2006, eq. 3).
pub fn eumelanin(nm: f32) -> f32 {
    6.6e10 * nm.powf(-3.33)
}

/// Pheomelanin absorption, mm^-1 (Donner and Jensen 2006, eq. 4).
pub fn pheomelanin(nm: f32) -> f32 {
    2.9e14 * nm.powf(-4.75)
}

/// Baseline absorption of skin without pigment, mm^-1 (Donner and Jensen 2006, eq. 5, after Jacques).
pub fn baseline(nm: f32) -> f32 {
    0.0244 + 8.53 * (-(nm - 154.0) / 66.2).exp()
}

/// Reduced scattering of the epidermis, mm^-1 (Donner and Jensen 2006, eq. 8); the dermis takes half.
pub fn scattering(nm: f32) -> f32 {
    14.74 * nm.powf(-0.22) + 2.2e11 * nm.powi(-4)
}

fn band(nm: f32, amplitude: f32, centre: f32, below: f32, above: f32) -> f32 {
    let s = if nm < centre { below } else { above };
    let t = (nm - centre) / s;
    amplitude * (-0.5 * t * t).exp()
}

/// Molar extinction of oxyhemoglobin, cm^-1 M^-1: our own band model (Soret, the two Q bands, the blue shoulder and
/// the red tail), its constants set to the band positions and magnitudes reported in the literature. Not a copy of
/// any measured table.
pub fn oxyhemoglobin(nm: f32) -> f32 {
    band(nm, 5.06e5, 412.9, 11.4, 15.5) + band(nm, 4.0e4, 539.3, 11.4, 24.4) + band(nm, 4.24e4, 578.6, 7.5, 6.3) + band(nm, 3.09e4, 450.0, 6.8, 56.9) + 355.0 * (-(nm - 600.0) / 400.0).exp()
}

/// Molar extinction of deoxyhemoglobin, cm^-1 M^-1: our own band model, as for `oxyhemoglobin`.
pub fn deoxyhemoglobin(nm: f32) -> f32 {
    band(nm, 4.51e5, 434.0, 23.4, 7.2) + band(nm, 4.44e4, 557.7, 26.8, 24.8) + band(nm, 4.5e3, 469.5, 60.0, 5.0) + 5725.0 * (-(nm - 600.0) / 92.6).exp()
}

/// Whole-blood absorption, mm^-1, at 150 g/L of hemoglobin (64,500 g/mol): ln 10 times the molar concentration times
/// the extinction, in mm.
pub fn blood(nm: f32, oxygenation: f32) -> f32 {
    let molar = 150.0 / 64_500.0;
    0.1 * std::f32::consts::LN_10 * molar * (oxygenation * oxyhemoglobin(nm) + (1.0 - oxygenation) * deoxyhemoglobin(nm))
}

/// The two layers' optical coefficients, mm^-1, and the epidermis thickness, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Optics {
    pub epidermis_absorption: Spectrum,
    pub epidermis_scattering: Spectrum,
    pub dermis_absorption: Spectrum,
    pub dermis_scattering: Spectrum,
    pub epidermis_mm: f32,
}

/// What every pigment state is mixed from, at every sample of a `Spectrum`.
struct Mixed {
    eumelanin: Spectrum,
    pheomelanin: Spectrum,
    baseline: Spectrum,
    oxygenated: Spectrum,
    deoxygenated: Spectrum,
    scattering: Spectrum,
}

static MIXED: LazyLock<Mixed> = LazyLock::new(|| Mixed {
    eumelanin: Spectrum::from_fn(eumelanin),
    pheomelanin: Spectrum::from_fn(pheomelanin),
    baseline: Spectrum::from_fn(baseline),
    oxygenated: Spectrum::from_fn(oxyhemoglobin),
    deoxygenated: Spectrum::from_fn(deoxyhemoglobin),
    scattering: Spectrum::from_fn(scattering),
});

impl Optics {
    pub fn of(p: &Pigment) -> Optics {
        let (p, m) = (p.clamped(), &*MIXED);
        let molar = 150.0 / 64_500.0;
        let strength = 0.1 * std::f32::consts::LN_10 * molar;
        let (mut epidermis_absorption, mut dermis_absorption) = (m.baseline, m.baseline);
        for i in 0..SAMPLES {
            epidermis_absorption.0[i] = p.melanin * (p.eumelanin * m.eumelanin.0[i] + (1.0 - p.eumelanin) * m.pheomelanin.0[i]) + (1.0 - p.melanin) * m.baseline.0[i];
            dermis_absorption.0[i] = p.hemoglobin * (strength * (p.oxygenation * m.oxygenated.0[i] + (1.0 - p.oxygenation) * m.deoxygenated.0[i])) + (1.0 - p.hemoglobin) * m.baseline.0[i];
        }
        let epidermis_scattering = m.scattering;
        let dermis_scattering = epidermis_scattering.scale(0.5);
        Optics { epidermis_absorption, epidermis_scattering, dermis_absorption, dermis_scattering, epidermis_mm: p.epidermis_um * 1e-3 }
    }
}

/// Kubelka-Munk reflectance and transmittance of a layer with absorption K and scattering S (per mm) and thickness d.
pub fn km_layer(k: f32, s: f32, d: f32) -> (f32, f32) {
    layer(k, s, d, |x| (x.sinh(), x.cosh()))
}

/// `km_layer`, with the sine and cosine of the layer's depth from `waves`.
#[inline(always)]
fn layer(k: f32, s: f32, d: f32, waves: impl Fn(f32) -> (f32, f32)) -> (f32, f32) {
    let s = s.max(1e-6);
    let a = (s + k) / s;
    let b = (a * a - 1.0).max(0.0).sqrt();
    let (sh, ch) = waves((b * s * d).min(40.0));
    let den = a * sh + b * ch;
    let clear = den <= 0.0;
    let den = if clear { 1.0 } else { den };
    (if clear { 0.0 } else { sh / den }, if clear { 1.0 } else { b / den })
}

/// Kubelka-Munk reflectance of a semi-infinite layer.
#[inline(always)]
pub fn km_infinite(k: f32, s: f32) -> f32 {
    let a = (s.max(1e-6) + k) / s.max(1e-6);
    a - (a * a - 1.0).max(0.0).sqrt()
}

/// The epidermis's scattering anisotropy (Henyey-Greenstein g) for its own reflection.
pub const EPIDERMIS_ANISOTROPY: f32 = 0.8;

/// The share of a Henyey-Greenstein phase function with anisotropy g that a beam at normal incidence scatters into
/// the backward hemisphere.
pub fn hg_backward(g: f32) -> f32 {
    let g = g.max(1e-3).min(0.99);
    (1.0 - g) / (2.0 * g) * ((1.0 + g) / (1.0 + g * g).sqrt() - 1.0)
}

/// The epidermis's own reflection and the light it lets into the dermis, for a beam at normal incidence: single
/// scattering with a forward-peaked phase function, the scattered light leaving diffusely. Good while the layer is
/// thinner than a transport length (`1 / reduced_scattering`: at 90 um from about 420 nm up, at 160 um from about
/// 540 nm up); past that it returns more than the layer's multiple scattering would, but never more light than came
/// in. Coefficients in mm^-1, thickness in mm.
pub fn epidermis_beam(absorption: f32, reduced_scattering: f32, d: f32) -> (f32, f32) {
    beam(absorption, reduced_scattering, d, f32::exp)
}

/// `epidermis_beam`, with what is left of the light after a depth from `left`.
#[inline(always)]
fn beam(absorption: f32, reduced_scattering: f32, d: f32, left: impl Fn(f32) -> f32) -> (f32, f32) {
    let g = EPIDERMIS_ANISOTROPY;
    let back = reduced_scattering / (1.0 - g) * hg_backward(g);
    let ext = 3.0 * absorption.max(1e-6);
    let r = back * (1.0 - left(-ext * d)) / ext;
    let t = (left(-absorption * d) - r).max(0.0);
    (r, t)
}

/// The diffuse reflectance spectra of the skin for light arriving at normal incidence: the epidermis's own reflection
/// (`epidermis_beam`), and the light it lets in, returned by a semi-infinite dermis (Kubelka-Munk, K = 2 sigma_a,
/// S = 0.75 sigma_s') and let out diffusely through the epidermis (Kubelka-Munk, with its interreflection).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reflectance {
    pub total: Spectrum,
    pub dermis: Spectrum,
    pub epidermis_transmittance: Spectrum,
}

pub fn reflectance(p: &Pigment) -> Reflectance {
    spectra(p, epidermis_beam, km_layer)
}

/// `reflectance` with a short series for the exponentials: for colours asked for at every point of a skin.
fn quick_reflectance(p: &Pigment) -> Reflectance {
    let waves = |x: f32| {
        let up = exp(x);
        let down = 1.0 / up;
        (0.5 * (up - down), 0.5 * (up + down))
    };
    spectra(p, |a, s, d| beam(a, s, d, exp), |k, s, d| layer(k, s, d, waves))
}

#[inline(always)]
fn spectra(p: &Pigment, beam: impl Fn(f32, f32, f32) -> (f32, f32), layer: impl Fn(f32, f32, f32) -> (f32, f32)) -> Reflectance {
    let o = Optics::of(p);
    let mut total = [0.0; SAMPLES];
    let mut dermis = [0.0; SAMPLES];
    let mut trans = [0.0; SAMPLES];
    for i in 0..SAMPLES {
        let (r0, t0) = beam(o.epidermis_absorption.0[i], o.epidermis_scattering.0[i], o.epidermis_mm);
        let (r1, t1) = layer(2.0 * o.epidermis_absorption.0[i], 0.75 * o.epidermis_scattering.0[i], o.epidermis_mm);
        let r2 = km_infinite(2.0 * o.dermis_absorption.0[i], 0.75 * o.dermis_scattering.0[i]);
        total[i] = r0 + t0 * r2 * t1 / (1.0 - r1 * r2);
        dermis[i] = r2;
        trans[i] = t1;
    }
    Reflectance { total: Spectrum(total), dermis: Spectrum(dermis), epidermis_transmittance: Spectrum(trans) }
}

/// The pigment model's colour in linear sRGB and ACEScg under E, and its optical depth (minus the log of luminance).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PigmentColor {
    pub linear_srgb: [f32; 3],
    pub acescg: [f32; 3],
    pub optical_depth: f32,
}

pub fn color(p: &Pigment) -> PigmentColor {
    seen(&reflectance(p))
}

/// `color` for every point of a skin: a quarter of the work, and at most 0.003 of full scale away from it. What is
/// stored or baked takes `color`.
pub fn quick_color(p: &Pigment) -> PigmentColor {
    seen(&quick_reflectance(p))
}

#[inline(always)]
fn seen(r: &Reflectance) -> PigmentColor {
    let (linear_srgb, acescg) = both(&r.total);
    PigmentColor { linear_srgb, acescg, optical_depth: -(luminance(linear_srgb).max(1e-6)).ln() }
}

/// How the gain's chroma is compressed in log space once the optical depth passes `onset`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Compression {
    pub onset: f32,
    pub strength: f32,
}

impl Default for Compression {
    fn default() -> Self {
        Compression { onset: 1.1, strength: 0.55 }
    }
}

thread_local! {
    static REFERENCE: std::cell::Cell<Option<(Pigment, PigmentColor)>> = const { std::cell::Cell::new(None) };
}

/// The per-channel gain that carries an albedo authored for `reference` to the pigment state `p`: the ratio of the
/// two pigment colours, with its chroma in log space scaled by 1 / (1 + strength * excess optical depth).
pub fn gain(p: &Pigment, reference: &Pigment, compression: &Compression) -> [f32; 3] {
    let a = quick_color(p);
    let b = REFERENCE.with(|held| match held.get() {
        Some((r, c)) if r == *reference => c,
        _ => {
            let c = quick_color(reference);
            held.set(Some((*reference, c)));
            c
        }
    });
    let mut log = [0.0f32; 3];
    for c in 0..3 {
        log[c] = (a.linear_srgb[c].max(1e-6) / b.linear_srgb[c].max(1e-6)).ln();
    }
    let mean = (log[0] + log[1] + log[2]) / 3.0;
    let excess = (a.optical_depth - compression.onset).max(0.0);
    let k = 1.0 / (1.0 + compression.strength * excess);
    let mut out = [0.0; 3];
    for c in 0..3 {
        out[c] = (mean + (log[c] - mean) * k).exp();
    }
    out
}

/// The chosen albedo (linear) carried to the pigment state by `gain`, clamped to [0, 1].
pub fn apply_gain(albedo: [f32; 3], gain: [f32; 3]) -> [f32; 3] {
    [(albedo[0] * gain[0]).clamp(0.0, 1.0), (albedo[1] * gain[1]).clamp(0.0, 1.0), (albedo[2] * gain[2]).clamp(0.0, 1.0)]
}

/// The skin's optics reduced to one value per sRGB channel, mm^-1, for the diffusion profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChannelOptics {
    pub dermis_absorption: [f32; 3],
    pub dermis_scattering: [f32; 3],
    pub epidermis_transmittance: [f32; 3],
}

pub fn channel_optics(p: &Pigment) -> ChannelOptics {
    let o = Optics::of(p);
    let r = reflectance(p);
    let w = channel_weights();
    ChannelOptics {
        dermis_absorption: per_channel(&o.dermis_absorption, &w),
        dermis_scattering: per_channel(&o.dermis_scattering, &w),
        epidermis_transmittance: per_channel(&r.epidermis_transmittance, &w),
    }
}
