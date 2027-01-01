//! Turns three hair meshes made here in code into strands and writes each beside its source as a PNG:
//! `cargo run -p frg-regroom --release --example mesh_hair [folder]`. The three are ten solid chunky locks, flat hair
//! cards, and a bust whose skin, hair and beard are one surface; each prints its strands, seconds and how close the
//! strands came.

use std::f32::consts::{PI, TAU};
use std::time::Instant;

use form3d_view::{Camera, Gpu, GpuOptions, Material, MeshData, Rgb, Scene, Style, Viewport, ViewportOptions};
use frg_groom::{Anchors, FibreOptions, Head, HeadMesh};
use frg_regroom::{regroom, strands, zones, Params, Source};
use glam::Vec3;

const SIZE: u32 = 560;
const HEAD: Vec3 = Vec3::new(0.078, 0.112, 0.096);

type Shape = (Vec<[f32; 3]>, Vec<[u32; 3]>);

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The skin in direction (`az` round from the front, `down` from the top): a plain head with a nose and a chin.
fn skin(az: f32, down: f32) -> Vec3 {
    let d = Vec3::new(down.sin() * az.sin(), down.cos(), down.sin() * az.cos());
    let mut p = d * HEAD;
    let front = d.z.max(0.0);
    p.z += 0.02 * (-((d.y + 0.2) / 0.13).powi(2) - (d.x / 0.13).powi(2)).exp() * front;
    p.z += 0.012 * (-((d.y + 0.8) / 0.22).powi(2) - (d.x / 0.35).powi(2)).exp() * front;
    p
}

fn sheet(rows: usize, columns: usize, closed: bool, at: impl Fn(usize, usize) -> Vec3) -> Shape {
    let wide = if closed { columns } else { columns + 1 };
    let points = (0..=rows).flat_map(|r| (0..wide).map(move |c| (r, c))).map(|(r, c)| at(r, c).to_array()).collect();
    let id = |r: usize, c: usize| (r * wide + c % wide) as u32;
    let triangles = (0..rows).flat_map(|r| (0..columns).map(move |c| (r, c))).flat_map(|(r, c)| [[id(r, c), id(r + 1, c), id(r + 1, c + 1)], [id(r, c), id(r + 1, c + 1), id(r, c + 1)]]).collect();
    (points, triangles)
}

fn join(into: &mut Shape, more: Shape) {
    let base = into.0.len() as u32;
    into.0.extend(more.0);
    into.1.extend(more.1.iter().map(|t| t.map(|v| v + base)));
}

fn neck() -> Shape {
    sheet(24, 64, true, |r, c| {
        let (t, a) = (r as f32 / 24.0, c as f32 / 64.0 * TAU);
        let wide = 0.045 + 0.09 * step(0.55, 1.0, t);
        Vec3::new(wide * a.sin(), -0.06 - 0.12 * t, 0.8 * wide * a.cos() - 0.012)
    })
}

fn body() -> Shape {
    let mut out = sheet(120, 200, true, |r, c| skin(c as f32 / 200.0 * TAU, r as f32 / 120.0 * PI));
    join(&mut out, neck());
    out
}

fn anchors() -> Anchors {
    let on = |x: f32, y: f32| {
        let down = (y / HEAD.y).clamp(-1.0, 1.0).acos();
        let az = (x / (HEAD.x * down.sin()).max(1e-4)).clamp(-1.0, 1.0).asin();
        skin(az, down).to_array()
    };
    let two = |x: f32, y: f32, z: f32| [[x, y, z], [-x, y, z]];
    Anchors { top: [0.0, HEAD.y, 0.0], forehead: on(0.0, 0.06), bridge: on(0.0, 0.004), nose_base: on(0.0, -0.042), mouth: on(0.0, -0.062), chin: on(0.0, -0.1), eye: [on(0.031, 0.0), on(-0.031, 0.0)], brow: [on(0.031, 0.024), on(-0.031, 0.024)], ear: two(0.08, -0.01, -0.005), jaw: two(0.06, -0.07, 0.02) }
}

/// A place on the way one strand of a bob takes: over the skull to just past its widest, then hanging, with a wave.
fn flow(az: f32, t: f32, length: f32, off: f32) -> Vec3 {
    let run = t * length;
    let over = (run / 0.145).min(1.0);
    let p = skin(az, 0.06 + 1.6 * over);
    let out = Vec3::new(p.x, 0.35 * p.y, p.z).normalize();
    let drop = (run - 0.145).max(0.0);
    let wave = 0.006 * (run * 55.0 + az * 3.0).sin() * step(0.1, 0.5, t);
    let side = Vec3::new(az.cos(), 0.0, -az.sin());
    p + out * off + Vec3::NEG_Y * drop + side * wave
}

fn length(az: f32) -> f32 {
    let front = (az.abs() / 0.75).min(1.0);
    0.105 + 0.15 * step(0.8, 1.0, front)
}

/// Ten closed locks of about 12,000 triangles each.
fn chunky() -> Shape {
    let mut out = Shape::default();
    for k in 0..10 {
        let mid = (k as f32 + 0.5) / 10.0 * TAU - PI;
        let long = length(mid);
        join(&mut out, sheet(100, 60, true, |r, c| {
            let t = r as f32 / 100.0;
            let a = -(c as f32) / 60.0 * TAU;
            let narrow = (1.0 - step(0.55, 1.0, t)).max(0.03);
            let u = a.cos() * 0.5 * 1.08 * TAU / 10.0 * narrow;
            let ridges = 1.0 + 0.1 * (a * 9.0).sin();
            let thick = 0.011 * step(0.0, 0.3, t) * narrow.sqrt() * ridges + 0.0015;
            flow(mid + u, t, long, 0.003 + thick * (1.0 + a.sin()))
        }));
    }
    out
}

fn cards() -> Shape {
    let mut out = Shape::default();
    for layer in 0..3 {
        for k in 0..30 {
            let mid = (k as f32 + layer as f32 / 3.0) / 30.0 * TAU - PI;
            let long = length(mid) * (1.0 - 0.06 * layer as f32);
            join(&mut out, sheet(24, 3, false, |r, c| {
                let t = r as f32 / 24.0;
                flow(mid + (c as f32 / 3.0 - 0.5) * 0.3 * (1.0 - 0.6 * t), t, long, 0.004 + 0.004 * layer as f32)
            }));
        }
    }
    out
}

/// One surface: the head pushed out where hair and beard grow, with a colour for each point.
fn bust() -> (Shape, Vec<[f32; 4]>) {
    let (rows, columns) = (260, 420);
    let hair = |az: f32, down: f32| {
        let a = az.abs();
        let line = if a < 0.9 { 0.95 } else { 0.95 + 1.05 * step(0.9, 1.5, a) };
        1.0 - step(line - 0.06, line + 0.02, down)
    };
    let beard = |az: f32, down: f32| {
        let a = az.abs();
        let top = 2.25 - 0.55 * step(0.45, 1.25, a);
        step(top - 0.04, top + 0.05, down) * (1.0 - step(1.2, 1.35, a)) * (1.0 - step(2.85, 2.95, down))
    };
    let angle = |r: usize, c: usize| {
        let az = c as f32 / columns as f32 * TAU;
        (if az > PI { az - TAU } else { az }, r as f32 / rows as f32 * PI)
    };
    let mut shape = sheet(rows, columns, true, |r, c| {
        let (az, down) = angle(r, c);
        let p = skin(az, down);
        let groove = 1.0 + 0.16 * (az * 26.0 + 1.5 * (down * 7.0).sin()).sin();
        let depth = 0.014 * hair(az, down) * groove + 0.009 * beard(az, down) * groove;
        p + p.normalize() * depth
    });
    let mut colours: Vec<[f32; 4]> = (0..=rows).flat_map(|r| (0..columns).map(move |c| (r, c))).map(|(r, c)| {
        let (az, down) = angle(r, c);
        let w = hair(az, down).max(beard(az, down));
        let (s, h) = (Vec3::new(0.62, 0.36, 0.25), Vec3::new(0.10, 0.045, 0.02));
        let m = s.lerp(h, if w > 0.5 { 1.0 } else { 0.0 });
        [m.x, m.y, m.z, 1.0]
    }).collect();
    let neck = neck();
    colours.extend(vec![[0.62, 0.36, 0.25, 1.0]; neck.0.len()]);
    join(&mut shape, neck);
    (shape, colours)
}

fn data(shape: &Shape) -> MeshData {
    let p: Vec<Vec3> = shape.0.iter().map(|p| Vec3::from(*p)).collect();
    let normals = frg_groom::vertex_normals(&p, &shape.1).iter().map(|n| n.to_array()).collect();
    MeshData { positions: shape.0.clone(), normals, uvs: vec![[0.0; 2]; shape.0.len()], indices: shape.1.iter().flatten().copied().collect() }
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(rgba.len() + height as usize);
    for row in rgba.chunks_exact(width as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + *x as u32) % 65521;
        b = (b + a) % 65521;
    }
    let mut z = vec![0x78, 0x01];
    let blocks = raw.chunks(65535);
    let last = blocks.len() - 1;
    for (i, c) in blocks.enumerate() {
        z.push((i == last) as u8);
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let body = [kind.as_slice(), data].concat();
        let crc = body.iter().fold(u32::MAX, |c, x| (0..8).fold(c ^ *x as u32, |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }));
        out.extend_from_slice(&body);
        out.extend_from_slice(&(!crc).to_be_bytes());
    };
    chunk(b"IHDR", &[width.to_be_bytes().as_slice(), &height.to_be_bytes(), &[8, 6, 0, 0, 0]].concat());
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let skin = body();
    let head = Head::from_mesh(&HeadMesh { positions: &skin.0, triangles: &skin.1, origin: [0.0; 3], anchors: Some(anchors()), eyes: None, head: None, neck: None })?;
    let gpu = Gpu::open(&GpuOptions::default())?;
    let mut viewport = Viewport::new(&gpu, Style::default(), ViewportOptions::default());
    let (fused, tones) = bust();
    for (name, shape, colours) in [("locks", chunky(), None), ("cards", cards(), None), ("bust", fused, Some(tones))] {
        let source = Source { positions: &shape.0, triangles: &shape.1, colours: colours.as_deref() };
        let found = zones(&source, &head);
        let from = Instant::now();
        let made = regroom(&source, &head, &Params::default())?;
        let seconds = from.elapsed().as_secs_f32();
        let q = made.quality;
        println!("{name}: {} triangles, {:?} in {seconds:.1} s, {} guides, {} points read as hair", shape.1.len(), made.zones, made.parts.iter().map(|p| p.groom.guides.len()).sum::<usize>(), found.iter().filter(|z| **z > 0).count());
        println!("  outline {:.3}, {:.1} mm; covered {:.2}; direction {:.0} degrees; through skin {}; roots off the scalp {}", q.outline, q.outline_mm, q.coverage, q.direction, q.skin, q.off_scalp);
        made.notes.iter().for_each(|n| println!("  {n}"));
        let mut picture = vec![0u8; (6 * SIZE * SIZE * 4) as usize];
        for (row, hair) in [false, true].into_iter().enumerate() {
            let mut scene = Scene::new();
            if hair || name != "bust" {
                scene.add_mesh("skin", data(&skin), Material { base_color: Rgb::bytes(214, 168, 140), ..Default::default() })?;
            }
            if hair {
                for part in &made.parts {
                    scene.add_fibres(form3d_view::Fibres::from_groom(&strands(part, &head, &FibreOptions::default()), Vec3::ZERO), 1_200_000)?;
                }
            } else {
                let id = scene.add_mesh("source", data(&shape), Material { base_color: Rgb::bytes(110, 74, 54), ..Default::default() })?;
                scene.set_colors(id, colours.clone())?;
            }
            for (column, yaw) in [0.0f32, 90.0, 180.0].into_iter().enumerate() {
                let camera = Camera { target: Vec3::new(0.0, -0.02, 0.0), yaw: yaw.to_radians(), pitch: 0.08, distance: 1.05, fov_y: 0.35, ..Default::default() };
                let frame = viewport.render_rgba(&gpu, &scene, &camera, SIZE, SIZE)?;
                for y in 0..SIZE as usize {
                    let to = ((row * SIZE as usize + y) * 3 * SIZE as usize + column * SIZE as usize) * 4;
                    let from = y * SIZE as usize * 4;
                    picture[to..to + SIZE as usize * 4].copy_from_slice(&frame.rgba[from..from + SIZE as usize * 4]);
                }
            }
        }
        std::fs::write(format!("{folder}/mesh-hair-{name}.png"), png(3 * SIZE, 2 * SIZE, &picture))?;
    }
    Ok(())
}
