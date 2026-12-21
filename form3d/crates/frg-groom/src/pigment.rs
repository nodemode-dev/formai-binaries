use serde::{Deserialize, Serialize};

const EUMELANIN: [f32; 3] = [0.419, 0.697, 1.37];
const PHEOMELANIN: [f32; 3] = [0.187, 0.4, 1.05];
const CONCENTRATION: f32 = 8.0;
const PREVIEW_DEPTH: f32 = 1.6;
const DYE_DEPTH: f32 = 1.6;
const COARSE: f32 = 3.0;
const SHORT_DEPTH: f32 = 0.9;
const SHEEN_GREY: f32 = 0.08;

/// Fibre colour from pigment: melanin amount (0 to 1), the share of it that is red pheomelanin (0 to 1), and a dye
/// colour (linear RGB) with its strength (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pigment {
    pub melanin: f32,
    pub redness: f32,
    #[serde(default = "white")]
    pub dye: [f32; 3],
    #[serde(default)]
    pub dye_amount: f32,
}

fn white() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

impl Default for Pigment {
    fn default() -> Self {
        Pigment { melanin: 0.55, redness: 0.15, dye: white(), dye_amount: 0.0 }
    }
}

impl Pigment {
    pub fn new(melanin: f32, redness: f32) -> Pigment {
        Pigment { melanin, redness, ..Default::default() }
    }

    /// Eumelanin and pheomelanin concentrations, as a renderer's hair model takes them.
    pub fn concentrations(&self) -> (f32, f32) {
        let m = self.melanin.clamp(0.0, 1.0);
        let total = CONCENTRATION * m * m;
        let r = self.redness.clamp(0.0, 1.0);
        (total * (1.0 - r), total * r)
    }

    /// The absorption coefficient per unit fibre thickness, melanins (d'Eon, Francois, Hill, Letteri and Aubry
    /// 2011) plus the dye's own absorption.
    pub fn absorption(&self) -> [f32; 3] {
        let (eu, ph) = self.concentrations();
        let a = self.dye_amount.clamp(0.0, 1.0);
        [0, 1, 2].map(|k| eu * EUMELANIN[k] + ph * PHEOMELANIN[k] - a * DYE_DEPTH * self.dye[k].clamp(0.02, 1.0).ln())
    }

    /// A linear RGB colour for a renderer (the colour the hair reads as): for light hair the transmittance through
    /// a fixed depth, which gives blonds their yellow; from a melanin of 0.25 to 0.55 it moves to a darker,
    /// less saturated reading (transmittance through a shorter depth with a little grey for the surface's own
    /// sheen, times 0.95 exp(-2.9 melanin)), since a single pass through a thick depth turned mid and dark browns
    /// red and a very short one turned them olive.
    pub fn colour(&self) -> [f32; 3] {
        let a = self.absorption();
        let m = self.melanin.clamp(0.0, 1.0);
        let t = ((m - 0.25) / 0.3).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        let dark = 0.95 * (-2.9 * m).exp();
        [0, 1, 2].map(|k| {
            let light = (-a[k] * PREVIEW_DEPTH).exp() * 0.92;
            let deep = ((-a[k] * SHORT_DEPTH).exp() + SHEEN_GREY) * dark;
            light + (deep - light) * t
        })
    }

    /// The colour of a coarse terminal hair (brows, lashes) of this pigment: transmittance through three times the
    /// scalp hair's preview depth, since those hairs are thicker and denser in eumelanin, so a mid melanin lash
    /// reads dark brown rather than blond.
    pub fn coarse_colour(&self) -> [f32; 3] {
        self.absorption().map(|s| (-s * PREVIEW_DEPTH * COARSE).exp() * 0.92)
    }

    /// This pigment lightened toward the tip by `amount` (sun and wear remove melanin).
    pub fn lightened(&self, amount: f32) -> Pigment {
        Pigment { melanin: self.melanin * (1.0 - 0.5 * amount.clamp(0.0, 1.0)), ..*self }
    }
}

/// The colour of an unpigmented (grey) fibre.
pub const GREY: [f32; 3] = [0.78, 0.76, 0.72];
