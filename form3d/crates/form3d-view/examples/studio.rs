//! Renders a small built-in scene offscreen and writes it as a PNG:
//! `cargo run -p form3d-view --release --example studio [out.png] [form3d-bodies folder]`.
//! With the unpacked form3d-bodies data pack (or `FORM3D_BODIES` naming it), the scene also stands an MPFB2 and an
//! MHR body, each at two shapes, in the contrapposto preset, and a second PNG (`<out>-measure-face.png`) shows one
//! MPFB2 body fitted to two tape sets by frg-measure, its tapes drawn, beside an MHR head before and after a marker
//! sculpt and precision layer from frg-facesolve; the solves print their target, achieved and residual tables.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use form3d_view::{Camera, Gpu, GpuOptions, Material, MeshData, Rgb, Scene, SkinMethod, Style, Viewport, ViewportOptions};
use frg_body::{BodyModel, Options, Pose, Preset, Shape};
use frg_core::{Document, Joint, Node, SkinSet, Skeleton};
use frg_facesolve::{drag_delta, fair, Face, MarkerSolve, Precision, LAMBDA};
use frg_measure::{Measurer, SolveOptions, Solved};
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

fn table(title: &str, solved: &Solved, stages: bool) {
    println!("{title}");
    println!("  {:<16} {:>9} {:>9} {:>9}", "tape", "target", "achieved", "residual");
    for (name, target, got, res) in &solved.pins {
        println!("  {name:<16} {target:>9.2} {got:>9.2} {res:>+9.3}");
    }
    let worst = solved.pins.iter().map(|p| p.3.abs()).fold(0.0f32, f32::max);
    let rms = (solved.pins.iter().map(|p| p.3 * p.3).sum::<f32>() / solved.pins.len().max(1) as f32).sqrt();
    println!("  residuals (cm): largest {worst:.3}, rms {rms:.3}");
    if stages {
        for s in &solved.stages {
            println!("  stage {:<12} {:>2} pins {:>2} variables  largest residual {:.3} cm", s.group.name(), s.pins, s.variables, s.worst_cm);
        }
    }
}

fn head_mesh(body: &frg_body::Evaluated, face: &Face) -> (MeshData, Vec3) {
    let mut keep = vec![u32::MAX; body.positions.len()];
    let mut mesh = MeshData::default();
    for v in &face.head.vertices {
        if face.head.mask[*v as usize] >= 0.5 {
            keep[*v as usize] = mesh.positions.len() as u32;
            mesh.positions.push(body.positions[*v as usize]);
            mesh.normals.push(body.normals[*v as usize]);
            mesh.uvs.push([0.0, 0.0]);
        }
    }
    for t in body.indices.chunks_exact(3) {
        let m = [keep[t[0] as usize], keep[t[1] as usize], keep[t[2] as usize]];
        if m.iter().all(|i| *i != u32::MAX) {
            mesh.indices.extend_from_slice(&m);
        }
    }
    let centre = mesh.positions.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / mesh.positions.len().max(1) as f32;
    (mesh, centre)
}

const FACE_BASE: usize = 1;

fn sculpt(model: &BodyModel) -> Result<(Face, Vec<Vec3>), Box<dyn std::error::Error>> {
    let face = Face::new(model)?;
    let k = face.basis.columns.len();
    let u = 1.0 / model.metres_per_unit;
    let mm = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * (0.001 * u);
    let marker = |name: &str| face.marker(name).ok_or_else(|| format!("no marker {name}"));
    let dragged = [marker("nose_tip")?, marker("chin")?, marker("cheek_l")?, marker("cheek_r")?];
    let pinned: Vec<usize> = ["head_top", "forehead", "nose_bridge", "eye_l", "eye_r", "ear_l", "ear_r"].iter().map(|n| marker(n)).collect::<Result<_, _>>()?;
    let solve = MarkerSolve::new(&face.basis, &face.landmarks, &dragged, &pinned, LAMBDA)?;
    let deeper = drag_delta(Vec3::X, Vec3::Y, 40.0, 6.0, 0.0002 * u, 1.0, Quat::IDENTITY, true);
    let targets = [mm(0.0, -3.0, 9.0), deeper, mm(3.5, 0.0, 2.5), mm(-3.5, 0.0, 2.5)];
    let coefficients = solve.solve(&face.basis, &vec![0.0; k], &targets);
    let moved = solve.motion(&coefficients);
    println!("{} face: marker sculpt over {} ({} columns, lambda {LAMBDA}), {} markers, in mm", model.name, face.basis.source, k, face.landmarks.len());
    println!("  {:<10} {:>24} {:>24} {:>9}", "marker", "target", "achieved", "residual");
    let to_mm = |v: Vec3| v / (0.001 * u);
    for (m, t) in dragged.iter().zip(&targets) {
        let (t, a) = (to_mm(*t), to_mm(moved[*m]));
        println!("  {:<10} {:>24} {:>24} {:>9.3}", face.landmarks[*m].name, format!("{:.2?}", t.to_array()), format!("{:.2?}", a.to_array()), (t - a).length());
    }
    let drift = pinned.iter().map(|m| to_mm(moved[*m]).length()).fold(0.0f32, f32::max);
    println!("  pinned markers ({}): largest drift {drift:.2e} mm", pinned.len());
    let rest = model.rest_standing(&Shape::default())?;
    let mut precision = Precision::new(u);
    for (name, o) in [("lip_upper", mm(0.0, 0.0, 3.5)), ("brow_l", mm(0.0, 3.0, 2.0)), ("brow_r", mm(0.0, 3.0, 2.0))] {
        precision.add(face.landmarks[marker(name)?].vertex, precision.default_radius() * 0.6, o)?;
    }
    precision.factor(&rest)?;
    let mut layer = precision.displacement(&rest, &face.head.mask)?;
    let worst = |layer: &[Vec3]| precision.handles.iter().map(|h| to_mm(layer[h.vertex as usize] - h.offset).length()).fold(0.0f32, f32::max);
    let solved = worst(&layer);
    let core: Vec<f32> = face.head.mask.iter().map(|m| if *m >= 0.5 { *m } else { 0.0 }).collect();
    fair(&rest, model.triangles(), &mut layer, &core, 2, 0.3);
    println!("  precision layer: {} handles, residual at handles {solved:.2e} mm solved, {:.3} mm after 2 fairing passes", precision.handles.len(), worst(&layer));
    let offsets = face.offsets(&coefficients, Some(&layer));
    Ok((face, offsets))
}

fn measure_and_face(gpu: &Gpu, folder: &Path, out: &str) -> Result<(), Box<dyn std::error::Error>> {
    let read = |name: &str| -> Result<BodyModel, Box<dyn std::error::Error>> { Ok(BodyModel::from_bytes(&std::fs::read(folder.join("bodies").join(name))?)?) };
    let mpfb = read("mpfb2.f3body")?;
    let mhr = read("mhr-lod1.f3body")?;
    let mut scene = Scene::new();
    let prior = Shape::default();
    let measurer = Measurer::new(&mpfb, &prior)?;
    let sets = [
        ("mpfb2 to tape set A", map(&[("height", 164.0), ("shoulder_width", 36.5), ("inseam", 75.0), ("neck", 31.5), ("chest", 88.0), ("waist", 67.0), ("hip", 96.0), ("arm_length", 54.0), ("upper_arm", 27.0), ("thigh", 54.0), ("calf", 34.5), ("wrist", 14.5), ("head", 55.0)]), Rgb::bytes(214, 168, 140)),
        ("mpfb2 to tape set B", map(&[("height", 186.0), ("shoulder_width", 45.0), ("inseam", 87.0), ("neck", 40.0), ("chest", 110.0), ("waist", 90.0), ("hip", 104.0), ("arm_length", 62.0), ("upper_arm", 34.0), ("thigh", 59.0), ("calf", 40.0), ("wrist", 17.5), ("head", 58.5)]), Rgb::bytes(176, 128, 100)),
    ];
    for (i, (title, pins, colour)) in sets.into_iter().enumerate() {
        let solved = measurer.solve(&prior, &pins, &SolveOptions::default())?;
        table(title, &solved, true);
        let body = mpfb.evaluate(&solved.shape, &Pose::default(), &Options { height_m: solved.height_m, ..Default::default() })?;
        let mesh = mpfb.render_mesh(&body);
        let at = Vec3::new(-1.3 + 0.75 * i as f32, 0.0, 0.0);
        let id = scene.add_mesh(title, MeshData { positions: mesh.positions, normals: mesh.normals, uvs: mesh.uvs, indices: mesh.indices }, Material { base_color: colour, roughness: 0.55, ..Default::default() })?;
        scene.set_transform(id, Mat4::from_translation(at));
        let tapes: Vec<Vec<[f32; 3]>> = measurer.polylines(&solved.shape, solved.height_m)?.into_iter().filter(|(n, _)| n != "height").map(|(_, pts)| pts.into_iter().map(|p| (p + at).to_array()).collect()).collect();
        scene.add_strands(tapes, Rgb::bytes(242, 196, 64), Rgb::bytes(242, 196, 64));
    }

    let mut sculpts = Vec::new();
    for model in [&mhr, &mpfb] {
        sculpts.push(sculpt(model)?);
    }
    let (face, offsets) = sculpts.swap_remove(FACE_BASE);
    let model = [&mhr, &mpfb][FACE_BASE];
    let opts = Options { height_m: Some(1.75), ..Default::default() };
    let plain = model.evaluate(&prior, &Pose::default(), &opts)?;
    let sculpted = model.evaluate_with(&prior, &Pose::default(), &opts, &offsets)?;
    for (i, (name, body, colour)) in [("head", &plain, Rgb::bytes(196, 150, 128)), ("head sculpted", &sculpted, Rgb::bytes(204, 142, 116))].into_iter().enumerate() {
        let (mesh, centre) = head_mesh(body, &face);
        let place = Mat4::from_translation(Vec3::new(0.55 + 0.75 * i as f32, 0.75, 0.0)) * Mat4::from_scale(Vec3::splat(3.0)) * Mat4::from_translation(-centre);
        let id = scene.add_mesh(name, mesh, Material { base_color: colour, roughness: 0.5, ..Default::default() })?;
        scene.set_transform(id, place);
        let dots: Vec<Vec<[f32; 3]>> = face
            .landmarks
            .iter()
            .map(|l| {
                let p = Vec3::from(body.positions[l.vertex as usize]);
                let n = Vec3::from(body.normals[l.vertex as usize]);
                vec![place.transform_point3(p).to_array(), place.transform_point3(p + n * 0.006).to_array()]
            })
            .collect();
        scene.add_strands(dots, Rgb::bytes(90, 200, 255), Rgb::bytes(90, 200, 255));
    }
    let camera = {
        let mut c = Camera { yaw: 0.12, pitch: 0.08, orthographic: true, ..Default::default() };
        if let Some(b) = scene.bounds(false) {
            c.frame(b, WIDTH as f32 / HEIGHT as f32);
            c.distance *= 0.6;
        }
        c
    };
    let mut viewport = Viewport::new(gpu, Style::default(), ViewportOptions::default());
    let frame = viewport.render_rgba(gpu, &scene, &camera, WIDTH, HEIGHT)?;
    std::fs::write(out, png(frame.width, frame.height, &frame.rgba))?;
    println!("wrote {out} ({}x{})", frame.width, frame.height);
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
    let folder = std::env::args().nth(2).or_else(|| std::env::var("FORM3D_BODIES").ok());
    if let Some(folder) = &folder {
        bodies(&mut scene, Path::new(folder))?;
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
    if let Some(folder) = &folder {
        let second = format!("{}-measure-face.png", out.strip_suffix(".png").unwrap_or(&out));
        measure_and_face(&gpu, Path::new(folder), &second)?;
    }
    Ok(())
}
