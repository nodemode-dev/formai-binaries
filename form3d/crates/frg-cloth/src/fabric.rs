use serde::{Deserialize, Serialize};

/// Areal weight in g/m2, stretch and shear in N/m, bend in micronewton metres, thickness in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fabric {
    pub gsm: f32,
    pub stretch: f32,
    pub shear: f32,
    pub bend: f32,
    pub thickness_m: f32,
    pub friction: f32,
    pub damping: f32,
}

const fn fabric(gsm: f32, thickness_mm: f32, stretch: f32, shear: f32, bend: f32, friction: f32) -> Fabric {
    Fabric { gsm, stretch, shear, bend, thickness_m: thickness_mm * 0.001, friction, damping: 0.1 }
}

const TABLE: [(&str, Fabric); 15] = [
    ("cotton poplin", fabric(125.0, 0.61, 7400.0, 29.0, 6.1, 0.3)),
    ("cotton twill", fabric(196.0, 0.99, 7400.0, 62.0, 25.9, 0.3)),
    ("denim", fabric(398.0, 1.10, 7400.0, 210.0, 106.0, 0.3)),
    ("linen", fabric(170.0, 0.49, 9410.0, 29.0, 19.0, 0.3)),
    ("wool suiting", fabric(244.0, 1.01, 9500.0, 62.0, 14.4, 0.3)),
    ("wool coating", fabric(398.0, 2.28, 9500.0, 62.0, 55.1, 0.3)),
    ("silk crepe", fabric(145.0, 0.37, 9500.0, 29.0, 1.5, 0.3)),
    ("chiffon", fabric(46.0, 0.12, 9500.0, 29.0, 0.4, 0.3)),
    ("taffeta", fabric(113.0, 0.29, 9500.0, 29.0, 0.7, 0.3)),
    ("cotton jersey", fabric(176.0, 1.29, 2360.0, 25.0, 2.2, 0.3)),
    ("rib knit", fabric(276.0, 2.0, 2360.0, 25.0, 12.0, 0.3)),
    ("fleece", fabric(228.0, 1.67, 2360.0, 25.0, 6.9, 0.4)),
    ("stretch jersey", fabric(204.0, 1.49, 2360.0, 25.0, 4.9, 0.3)),
    ("leather", fabric(650.0, 0.9, 20000.0, 1500.0, 300.0, 0.5)),
    ("canvas", fabric(369.0, 1.12, 10550.0, 196.0, 63.0, 0.3)),
];

impl Default for Fabric {
    fn default() -> Self {
        TABLE[9].1
    }
}

impl Fabric {
    pub const NAMES: &[&str] = &[
        "cotton poplin",
        "cotton twill",
        "denim",
        "linen",
        "wool suiting",
        "wool coating",
        "silk crepe",
        "chiffon",
        "taffeta",
        "cotton jersey",
        "rib knit",
        "fleece",
        "stretch jersey",
        "leather",
        "canvas",
    ];

    pub fn named(name: &str) -> Option<Fabric> {
        let plain = |s: &str| s.chars().map(|c| if c == '_' || c == '-' { ' ' } else { c.to_ascii_lowercase() }).collect::<String>();
        let wanted = plain(name.trim());
        TABLE.iter().find(|(n, _)| *n == wanted).map(|(_, f)| *f)
    }

    pub(crate) fn safe(self) -> Fabric {
        let d = Fabric::default();
        let keep = |v: f32, lo: f32, hi: f32, other: f32| if v.is_finite() { v.clamp(lo, hi) } else { other };
        Fabric {
            gsm: keep(self.gsm, 20.0, 3000.0, d.gsm),
            stretch: keep(self.stretch, 50.0, 50000.0, d.stretch),
            shear: keep(self.shear, 1.0, 20000.0, d.shear),
            bend: keep(self.bend, 0.0, 5000.0, d.bend),
            thickness_m: keep(self.thickness_m, 0.0, 0.02, d.thickness_m),
            friction: keep(self.friction, 0.0, 2.0, d.friction),
            damping: keep(self.damping, 0.0, 1.0, d.damping),
        }
    }

    pub(crate) fn give(&self) -> f32 {
        if self.stretch < 4000.0 {
            0.20
        } else {
            0.05
        }
    }
}
