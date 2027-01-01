use frg_groom::{hash, Followers, Groom, Guide, Head, Pigment, Rng, Scalp, Tint, SAMPLES};
use glam::Vec3;

use crate::faces::beside;
use crate::space::{Buckets, Ground};
use crate::tint::pigment;
use crate::types::{Params, Part, Zone};

/// The way a short hair grows at `p`, how far it stands off the skin (radians) and how long it is (metres).
fn habit(head: &Head, zone: Zone, p: Vec3, s: f32) -> (Vec3, f32, f32) {
    let a = &head.anchors;
    let (side, q) = beside(head, p);
    let e = (a.eye[0][0] - a.eye[1][0]).abs().max(0.02 * s);
    let l = a.lower_face();
    match zone {
        Zone::Brows => {
            let u = ((q.x - 0.15 * e) / (0.8 * e)).clamp(0.0, 1.0);
            let v = ((q.y - 0.5 * (a.brow[0][1] + a.brow[1][1])) / (0.1 * e)).clamp(-1.0, 1.0);
            let up = 1.3 * (1.0 - u / 0.3).max(0.0) + 0.25 * (1.0 - u) - 0.35 * u;
            (Vec3::new(side * (0.35 + u.min(0.4) * 2.0), up - 0.5 * v, 0.0), 0.22, (0.0048 + 0.0036 *(1.0 - (2.0 * u - 0.9).powi(2)).max(0.0)) * s)
        }
        Zone::Moustache => {
            let down = ((a.nose_base[1] - q.y) / (0.5 * l)).clamp(0.0, 1.0);
            (Vec3::new(side * (0.25 + 1.5 * q.x / (0.5 * e)), -0.9, 0.0), 0.35, (0.004 + 0.007 * down) * s)
        }
        Zone::Stubble => (Vec3::new(side * 0.15, -1.0, 0.25), 0.55, 0.0024 * s),
        _ => (Vec3::new(side * 0.1, -1.0, 0.35), 0.5, 0.014 * s),
    }
}

fn even(zone: Zone) -> usize {
    match zone {
        Zone::Brows => 150,
        Zone::Moustache => 110,
        _ => 260,
    }
}

/// Short face hair where `seen` (the source's points of this zone) covers the skin: roots spread over it, each lying
/// the way that part of the face grows.
pub(crate) fn grow(zone: Zone, seen: &[Vec3], colours: Option<&[Vec3]>, head: &Head, scalp: &Scalp, params: &Params, strands: usize, scale: f32) -> Option<Part> {
    let ground = Ground::new(head, scalp);
    let index = Buckets::new(seen, 0.005 * scale);
    let growth: Vec<f32> = scalp.positions.iter().zip(&scalp.density).map(|(p, d)| {
        if *d <= 0.0 { return 0.0; }
        index.nearest(seen, *p, 0.006 * scale).map_or(0.0, |(_, far)| 1.0 - ((far / scale - 0.0018) / 0.0022).clamp(0.0, 1.0))
    }).collect();
    let mut thin = scalp.clone();
    thin.density.iter_mut().zip(&growth).for_each(|(d, g)| *d *= g);
    let area = thin.hair_area();
    if area <= 1.0e-5 * scale * scale {
        return None;
    }
    let mut groom = Groom::new(match zone {
        Zone::Brows => "Brows from a mesh",
        Zone::Moustache => "Moustache from a mesh",
        Zone::Stubble => "Stubble from a mesh",
        _ => "Beard from a mesh",
    });
    for (k, b) in thin.sample(even(zone), hash(params.seed, 0xFA + zone.byte() as u64)).into_iter().enumerate() {
        let mut rng = Rng::derive(hash(params.seed, 0xFB + zone.byte() as u64), k as u64);
        let (root, normal) = (thin.point(&b), thin.normal(&b));
        let (way, lift, len) = habit(head, zone, root, scale);
        let len = len * rng.range(0.85, 1.15);
        let step = len / (SAMPLES - 1) as f32;
        let mut p = root;
        let mut pts = vec![p];
        for i in 1..SAMPLES {
            let (n, d) = if i == 1 { (normal, 0.0) } else { ground.out(p) };
            let flat = (way - n * way.dot(n)).normalize_or_zero();
            let t = i as f32 / (SAMPLES - 1) as f32;
            let rise = (lift * (1.0 - 0.9 * t)).sin();
            let mut q = p + (flat * (1.0 - rise * rise).sqrt() + n * rise) * step;
            let low = 0.0004 * scale * t.min(0.2) * 5.0;
            if d < low {
                q += n * (low - d).min(step);
            }
            p = q;
            pts.push(p);
        }
        let mut g = Guide::new(b, &pts, k as u32, 0.9);
        g.stagger = 0.4;
        if let Some(c) = colours.and_then(|c| index.nearest(seen, root, 0.008 * scale).map(|(i, _)| c[i as usize])) {
            g.tint[1] = Tint { colour: c.to_array(), weight: 0.3 };
        }
        groom.guides.push(g);
    }
    if groom.guides.is_empty() {
        return None;
    }
    let mean = colours.filter(|c| !c.is_empty()).map(|c| c.iter().copied().sum::<Vec3>() / c.len() as f32);
    groom.pigment = mean.map_or_else(|| Pigment::new(0.75, 0.15), pigment);
    groom.centre = scalp.centre.to_array();
    groom.seed = params.seed;
    groom.across_face = true;
    groom.growth = growth;
    groom.followers = Followers { per_cm2: strands as f32 / (area * 1.0e4).max(0.01), clump: 0.15, frizz: 0.3 * params.frizz, flyaways: 0.0, clump_noise: 0.0, radius_scale: scale.clamp(0.3, 3.0) * if zone == Zone::Stubble { 0.8 } else { 1.1 }, ..Default::default() };
    groom.check().ok()?;
    Some(Part { zone, groom, scalp: scalp.clone(), strands })
}
