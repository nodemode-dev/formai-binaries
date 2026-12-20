//! Renders a small built-in scene offscreen and writes it as a PNG:
//! `cargo run -p form3d-view --release --example studio [out.png] [form3d-bodies folder]`.
//! With the unpacked form3d-bodies data pack (or `FORM3D_BODIES` naming it), the scene also stands an MPFB2 and an
//! MHR body, each at two shapes, in the contrapposto preset.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use form3d_view::{Camera, Gpu, GpuOptions, Material, MeshData, Rgb, Scene, SkinMethod, Style, Viewport, ViewportOptions};
use frg_body::{BodyModel, Options, Pose, Preset, Shape};
use frg_core::{Document, Joint, Node, SkinSet, Skeleton};
use glam::{Mat4, Quat, Vec3};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;

fn limb() -> Document {
    let mut mesh = frg_core::Mesh { name: "limb".into(), ..Default::default() };
    let tube = MeshData::tube(0.07, 1.0, 32, 40);
    let weights: Vec<[f32; 4]> = tube
        .positions
        .iter()
        .map(|p| {
            let t = ((p[1] - 0.4) / 0.2).clamp(0.0, 1.0);
            let w = t * t * (3.0 - 2.0 * t);
            [1.0 - w, w, 0.0, 0.0]
        })
        .collect();
    mesh.skin = vec![SkinSet { joints: vec![[0, 1, 0, 0]; tube.positions.len()], weights }];
    (mesh.positions, mesh.normals, mesh.uvs, mesh.indices) = (tube.positions, tube.normals, tube.uvs, tube.indices);
    let upper = Node { name: "upper".into(), children: vec![1], ..Default::default() };
    let lower = Node { name: "lower".into(), parent: Some(0), translation: [0.0, 0.5, 0.0], ..Default::default() };
    let joints = vec![
        Joint { name: "upper".into(), node: 0, parent: None, inverse_bind: Mat4::IDENTITY.to_cols_array() },
        Joint { name: "lower".into(), node: 1, parent: Some(0), inverse_bind: Mat4::from_translation(Vec3::new(0.0, -0.5, 0.0)).to_cols_array() },
    ];
    Document { name: "limb".into(), meshes: vec![mesh], nodes: vec![upper, lower], skeleton: Some(Skeleton { joints }), ..Default::default() }
}

fn guides(center: Vec3, radius: f32) -> Vec<Vec<[f32; 3]>> {
    let mut strips = Vec::new();
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    for i in 0..140 {
        let y = 1.0 - (i as f32 + 0.5) / 140.0 * 0.85;
        let r = (1.0 - y * y).sqrt();
        let a = i as f32 * golden;
        let n = Vec3::new(r * a.cos(), y, r * a.sin());
        let mut p = center + n * radius;
        let mut dir = n;
        let mut strip = vec![p.to_array()];
        for _ in 0..10 {
            dir = (dir + Vec3::new(0.0, -0.22, 0.0)).normalize();
            p += dir * 0.045;
            strip.push(p.to_array());
        }
        strips.push(strip);
    }
    strips
}

fn map(pairs: &[(&str, f32)]) -> BTreeMap<String, f32> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn bodies(scene: &mut Scene, folder: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let read = |name: &str| -> Result<BodyModel, Box<dyn std::error::Error>> { Ok(BodyModel::from_bytes(&std::fs::read(folder.join("bodies").join(name))?)?) };
    let mpfb = read("mpfb2.f3body")?;
    let mhr = read("mhr-lod1.f3body")?;
    let pose = Pose { preset: Some(Preset::Contrapposto), ..Default::default() };
    let slender = Shape { macros: map(&[("gender", 0.1), ("weight", 0.4), ("muscle", 0.45)]), controls: map(&[("waist", -0.4), ("hips", 0.3)]), ..Default::default() };
    let broad = Shape { macros: map(&[("gender", 0.95), ("weight", 0.7), ("muscle", 0.8)]), controls: map(&[("shoulders", 0.5), ("belly", 0.3)]), ..Default::default() };
    let lean = Shape { components: map(&[("identity_00", -1.6), ("identity_01", 1.2)]), ..Default::default() };
    let heavy = Shape { components: map(&[("identity_00", 2.0), ("identity_02", 1.5)]), parameters: map(&[("scale_shoulder_width", 0.06)]), ..Default::default() };
    let cast = [
        ("mpfb2 slender", &mpfb, slender, 1.64, Rgb::bytes(214, 168, 140)),
        ("mpfb2 broad", &mpfb, broad, 1.86, Rgb::bytes(176, 128, 100)),
        ("mhr lean", &mhr, lean, 1.70, Rgb::bytes(196, 150, 128)),
        ("mhr heavy", &mhr, heavy, 1.80, Rgb::bytes(150, 108, 86)),
    ];
    for (i, (name, model, shape, height, colour)) in cast.into_iter().enumerate() {
        let body = model.evaluate(&shape, &pose, &Options { height_m: Some(height), ..Default::default() })?;
        let mesh = model.render_mesh(&body);
        println!("{name}: {} vertices, height {:.3} m, planted roll {:.2} degrees", body.positions.len(), body.height_m, body.roll.to_degrees());
        let id = scene.add_mesh(name, MeshData { positions: mesh.positions, normals: mesh.normals, uvs: mesh.uvs, indices: mesh.indices }, Material { base_color: colour, roughness: 0.55, ..Default::default() })?;
        scene.set_transform(id, Mat4::from_translation(Vec3::new(-1.45 + 0.95 * i as f32, 0.0, -1.6)));
    }
    Ok(())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in bytes {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * 4 + 1) as usize * height as usize);
    for row in rgba.chunks_exact(width as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + *x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "form3d-view-example.png".into());
    let gpu = Gpu::open(&GpuOptions::default())?;
    let s = gpu.summary();
    println!("adapter: {} ({}, {}, {}){}", s.name, s.backend, s.device_type, s.driver, if s.software { ", software" } else { "" });

    let mut scene = Scene::new();
    let sphere_center = Vec3::new(-0.5, 0.36, 0.05);
    let sphere = scene.add_mesh("sphere", MeshData::uv_sphere(0.36, 64, 40), Material { base_color: Rgb::bytes(214, 168, 96), metallic: 1.0, roughness: 0.32, ..Default::default() })?;
    scene.set_transform(sphere, Mat4::from_translation(sphere_center));
    let block = scene.add_mesh("block", MeshData::cuboid([0.24, 0.24, 0.24]), Material { base_color: Rgb::bytes(120, 140, 170), roughness: 0.5, uv_checker: 0.6, ..Default::default() })?;
    scene.set_transform(block, Mat4::from_rotation_translation(Quat::from_rotation_y(0.5), Vec3::new(0.3, 0.24, -0.45)));
    let doc = Arc::new(limb());
    let arm = scene.add_skinned("limb", doc.clone(), 0, SkinMethod::DualQuaternion, Material { base_color: Rgb::bytes(206, 150, 128), roughness: 0.6, ..Default::default() })?;
    let mut locals = frg_drive::rest_locals(&doc);
    locals[1] *= Mat4::from_rotation_z(-1.0);
    scene.pose(arm, &locals, Some(&[]))?;
    scene.set_transform(arm, Mat4::from_translation(Vec3::new(0.55, 0.0, 0.3)));
    scene.add_strands(guides(sphere_center, 0.36), Rgb::bytes(62, 40, 28), Rgb::bytes(196, 150, 96));
    scene.select(&[sphere]);
    scene.set_hover(Some(block));
    if let Some(folder) = std::env::args().nth(2).or_else(|| std::env::var("FORM3D_BODIES").ok()) {
        bodies(&mut scene, Path::new(&folder))?;
    }

    let mut camera = Camera { yaw: 0.35, pitch: 0.32, ..Default::default() };
    if let Some(b) = scene.bounds(false) {
        camera.frame(b, WIDTH as f32 / HEIGHT as f32);
    }
    let mut viewport = Viewport::new(&gpu, Style::default(), ViewportOptions::default());
    let frame = viewport.render_rgba(&gpu, &scene, &camera, WIDTH, HEIGHT)?;
    std::fs::write(&out, png(frame.width, frame.height, &frame.rgba))?;
    println!("wrote {out} ({}x{})", frame.width, frame.height);

    let ndc = camera.view_projection(WIDTH as f32 / HEIGHT as f32).project_point3(sphere_center);
    let (x, y) = ((ndc.x + 1.0) * 0.5 * WIDTH as f32, (1.0 - ndc.y) * 0.5 * HEIGHT as f32);
    match viewport.pick(&gpu, &scene, &camera, x, y, WIDTH, HEIGHT)? {
        Some(p) => println!("pixel ({x:.0}, {y:.0}): {} triangle {} at {:?}", scene.object(p.object).map_or("?", |o| o.name.as_str()), p.triangle, p.position),
        None => println!("pixel ({x:.0}, {y:.0}): nothing"),
    }
    Ok(())
}
