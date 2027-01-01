use frg_groom::Pigment;
use glam::Vec3;

const NATURAL: f32 = 0.075;

fn seen(c: [f32; 3]) -> Vec3 {
    Vec3::from(c.map(|x| x.clamp(0.0, 1.0).powf(1.0 / 2.2)))
}

/// The pigment that reads as `colour` (linear RGB): melanin and redness where natural hair comes close, a dye
/// where it does not.
pub(crate) fn pigment(colour: Vec3) -> Pigment {
    let goal = seen(colour.to_array());
    let mut best = (f32::INFINITY, Pigment::default());
    for m in 0..=40 {
        for r in 0..=12 {
            let p = Pigment::new(m as f32 / 40.0, r as f32 / 12.0);
            let d = seen(p.colour()).distance(goal);
            if d < best.0 {
                best = (d, p);
            }
        }
    }
    if best.0 < NATURAL {
        return best.1;
    }
    let base = Pigment::new(0.0, 0.0);
    let dye = colour.to_array().map(|c| (c / 0.92).clamp(0.002, 1.0).powf(1.0 / (1.6 * 1.6)));
    let mut p = Pigment { dye, dye_amount: 1.0, ..base };
    for _ in 0..4 {
        let got = p.colour();
        for k in 0..3 {
            p.dye[k] = (p.dye[k] * (colour[k].max(0.002) / got[k].max(0.002)).powf(1.0 / (1.6 * 1.6))).clamp(0.02, 1.0);
        }
    }
    p
}
