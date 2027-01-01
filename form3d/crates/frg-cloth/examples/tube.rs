//! A double-walled tube of cloth on a capsule that sways and turns, grabbed, pulled, pulled too hard and let go.
//! cargo run --release -p frg-cloth --example tube

use std::time::Instant;

use frg_cloth::{Body, Cloth, Fabric, Garment, Settings};

type P = [f32; 3];

const DT: f32 = 1.0 / 60.0;
const RADIUS: f32 = 0.07;
const LOW: f32 = 0.55;
const HIGH: f32 = 1.45;
const AROUND: usize = 160;
const WALL: f32 = 0.0015;

fn capsule() -> (Vec<P>, Vec<[u32; 3]>) {
    let rings = 120;
    let cap = 12;
    let mut points = vec![[0.0, LOW - RADIUS, 0.0]];
    let mut profile = Vec::new();
    for k in 1..=cap {
        let a = std::f32::consts::FRAC_PI_2 * (1.0 - k as f32 / cap as f32);
        profile.push((LOW - RADIUS * a.sin(), RADIUS * a.cos()));
    }
    for k in 1..rings {
        profile.push((LOW + (HIGH - LOW) * k as f32 / rings as f32, RADIUS));
    }
    for k in 0..cap {
        let a = std::f32::consts::FRAC_PI_2 * k as f32 / cap as f32;
        profile.push((HIGH + RADIUS * a.sin(), RADIUS * a.cos()));
    }
    for (y, r) in &profile {
        for i in 0..AROUND {
            let a = std::f32::consts::TAU * i as f32 / AROUND as f32;
            points.push([r * a.cos(), *y, r * a.sin()]);
        }
    }
    points.push([0.0, HIGH + RADIUS, 0.0]);
    let at = |k: usize, i: usize| (1 + k * AROUND + i % AROUND) as u32;
    let mut tris = Vec::new();
    for i in 0..AROUND {
        tris.push([0, at(0, i), at(0, i + 1)]);
        tris.push([points.len() as u32 - 1, at(profile.len() - 1, i + 1), at(profile.len() - 1, i)]);
        for k in 0..profile.len() - 1 {
            tris.push([at(k, i), at(k + 1, i), at(k + 1, i + 1)]);
            tris.push([at(k, i), at(k + 1, i + 1), at(k, i + 1)]);
        }
    }
    (points, tris)
}

fn tube() -> Garment {
    let (around, rows) = (150, 110);
    let (bottom, top) = (0.72f32, 1.30f32);
    let mut positions = Vec::new();
    let mut hold = Vec::new();
    for wall in 0..2 {
        for k in 0..rows {
            let y = bottom + (top - bottom) * k as f32 / (rows - 1) as f32;
            let r = RADIUS + 0.004 + 0.02 * ((top - y) / (top - bottom)) + wall as f32 * WALL;
            for i in 0..around {
                let a = std::f32::consts::TAU * i as f32 / around as f32;
                positions.push([r * a.cos(), y, r * a.sin()]);
                hold.push(((y - top + 0.06) / 0.05).clamp(0.0, 1.0));
            }
        }
    }
    let at = |w: usize, k: usize, i: usize| (w * rows * around + k * around + i % around) as u32;
    let mut triangles = Vec::new();
    let mut quad = |a, b, c, d| triangles.extend([[a, b, c], [a, c, d]]);
    for i in 0..around {
        for k in 0..rows - 1 {
            quad(at(1, k, i), at(1, k + 1, i), at(1, k + 1, i + 1), at(1, k, i + 1));
            quad(at(0, k, i), at(0, k, i + 1), at(0, k + 1, i + 1), at(0, k + 1, i));
        }
        quad(at(0, 0, i), at(1, 0, i), at(1, 0, i + 1), at(0, 0, i + 1));
        quad(at(0, rows - 1, i), at(0, rows - 1, i + 1), at(1, rows - 1, i + 1), at(1, rows - 1, i));
    }
    Garment { id: "tube".into(), positions, triangles, fabric: Fabric::named("cotton jersey").unwrap_or_default(), layer: 0, hold }
}

fn pose(p: &P, t: f32) -> P {
    let lean = 0.35 * (t * 2.2).sin();
    let turn = 0.6 * (t * 1.4).sin();
    let (x, z) = (p[0] * turn.cos() - p[2] * turn.sin(), p[0] * turn.sin() + p[2] * turn.cos());
    let y = p[1] - LOW;
    [x * lean.cos() - y * lean.sin() + 0.1 * (t * 3.0).sin(), LOW + x * lean.sin() + y * lean.cos(), z]
}

fn unpose_depth(p: &P, t: f32) -> f32 {
    let lean = 0.35 * (t * 2.2).sin();
    let (x, y) = (p[0] - 0.1 * (t * 3.0).sin(), p[1] - LOW);
    let (x, y) = (x * lean.cos() + y * lean.sin(), -x * lean.sin() + y * lean.cos() + LOW);
    let d = y - y.clamp(LOW, HIGH);
    RADIUS * (std::f32::consts::PI / AROUND as f32).cos() - (x * x + d * d + p[2] * p[2]).sqrt()
}

fn percentile(v: &mut [f32], share: f32) -> f32 {
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * share) as usize]
}

fn main() -> Result<(), String> {
    let (body, body_tris) = capsule();
    let garment = tube();
    println!("body {} points, tube {} points and {} triangles, two walls, one thread", body.len(), garment.positions.len(), garment.triangles.len());
    println!("sheet   ms a step: median   95%   worst | points under, deepest mm (own count / capsule formula) | stretch: moving, pulled | settles in s | slips s into a pull");
    for budget in [1000, 2500, 5000] {
        let settings = Settings { budget_vertices: budget, ..Settings::default() };
        let mut cloth = Cloth::new(std::slice::from_ref(&garment), &Body { positions: &body, triangles: &body_tris }, settings)?;
        let (mut ms, mut crossings, mut deepest, mut formula) = (Vec::new(), 0, 0.0f32, 0.0f32);
        let mut stretch = [0.0f32; 2];
        let mut hand = 0;
        let mut slipped: Vec<String> = Vec::new();
        let mut held = false;
        let mut settled = None;
        let mut before: Vec<Vec<P>> = Vec::new();
        let pick = garment.triangles.len() / 8;
        let corner = garment.triangles[pick][0] as usize;
        for frame in 0..900 {
            let t = frame.min(420) as f32 * DT;
            let skin: Vec<P> = body.iter().map(|p| pose(p, t)).collect();
            let goal: Vec<P> = garment.positions.iter().map(|p| pose(p, t)).collect();
            if frame == 240 || frame == 600 {
                hand = cloth.grab(0, pick, cloth.positions(0)[corner], 0.05);
            }
            if (240..420).contains(&frame) {
                let s = ((frame - 240) as f32 / 60.0).min(1.0) * 0.06;
                let c = goal[corner];
                cloth.drag(hand, [c[0] + s, c[1] + 0.3 * s, c[2] + s]);
            }
            if frame == 420 {
                cloth.release(hand);
            }
            if (600..700).contains(&frame) {
                let c = goal[corner];
                let s = (frame - 600) as f32 * 0.01;
                cloth.drag(hand, [c[0] + s, c[1], c[2] + s]);
            }
            let clock = Instant::now();
            let r = cloth.step(&Body { positions: &skin, triangles: &body_tris }, &[&goal], DT);
            ms.push(clock.elapsed().as_secs_f32() * 1000.0);
            crossings += r.crossings;
            deepest = deepest.max(r.deepest_mm);
            formula = cloth.positions(0).iter().map(|p| unpose_depth(p, t)).fold(formula, f32::max);
            slipped.extend(r.slipped.iter().map(|_| format!("{:.2}", (frame - if frame < 600 { 240 } else { 600 }) as f32 * DT)));
            held |= frame == 419 && slipped.is_empty();
            let part = usize::from(frame >= 240);
            if frame > 5 {
                stretch[part] = stretch[part].max(r.max_stretch);
            }
            before.push(cloth.positions(0).to_vec());
            if frame >= 426 && settled.is_none() {
                let old = &before[before.len() - 7];
                let mut moved: Vec<f32> = old.iter().zip(cloth.positions(0)).map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()).collect();
                if percentile(&mut moved, 0.95) < 0.003 {
                    settled = Some((frame - 420) as f32 * DT);
                }
            }
            if before.len() > 8 {
                before.remove(0);
            }
        }
        let worst = percentile(&mut ms, 1.0);
        println!(
            "{:5}   {:16.2} {:6.2} {:6.2}  | {crossings}, {deepest:.3} / {:.3} | {:.1}%, {:.1}% | {} | {}",
            cloth.vertices(),
            percentile(&mut ms, 0.5),
            percentile(&mut ms, 0.95),
            worst,
            formula * 1000.0,
            stretch[0] * 100.0,
            stretch[1] * 100.0,
            settled.map_or("no".into(), |s| format!("{s:.2}{}", if held { "" } else { " (had slipped)" })),
            slipped.join(" and "),
        );
    }
    Ok(())
}
