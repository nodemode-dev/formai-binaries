//! Renders textured things under the key light with every `Quality` part on, and once with all of them off:
//! `cargo run -p form3d-view --release --example textured [folder]` writes `textured-full.png`, `textured-plain.png`,
//! `textured-eye.png` and, under one studio softbox in place of the rig, `textured-softbox.png`, and prints what the
//! frames cost.
//! In the picture: a striped cloth hung over a ball, a tiled floor with a normal map, a leaf card cut out by its
//! alpha, a sheet of tinted glass, a lacquered and a metal ball, a wet eye with its line of tears, and a tuft of hair
//! that casts and receives shadow.

use std::f32::consts::{PI, TAU};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use form3d_view::{AreaLight, AreaShape, StudioLights, Camera, Fibres, Gpu, GpuOptions, Material, MeshData, Quality, Rgb, Scene, Style, TextureData, TextureId, TextureSet, Viewport, ViewportOptions};
use glam::{Mat4, Quat, Vec3};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const EYE: Vec3 = Vec3::new(0.62, 0.34, 0.5);
const EYE_RADIUS: f32 = 0.11;

type Error = Box<dyn std::error::Error>;

fn picture(size: u32, srgb: bool, of: impl Fn(f32, f32) -> [f32; 4]) -> TextureData {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let c = of((x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32);
            rgba.extend(c.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
        }
    }
    TextureData { width: size, height: size, rgba: Arc::new(rgba), srgb }
}

fn stripes(u: f32, v: f32) -> [f32; 4] {
    let weave = 0.94 + 0.06 * ((u * 900.0).sin() * (v * 900.0).sin());
    let c = if (v * 14.0).fract() < 0.42 { [0.09, 0.1, 0.16] } else { [0.93, 0.9, 0.84] };
    [c[0] * weave, c[1] * weave, c[2] * weave, 1.0]
}

fn groove(t: f32) -> f32 {
    let d = (t.fract() - 0.5).abs() - 0.46;
    if d > 0.0 { (d / 0.04).min(1.0) * (t.fract() - 0.5).signum() } else { 0.0 }
}

fn tile_normal(u: f32, v: f32) -> [f32; 4] {
    let n = Vec3::new(groove(u) * 0.8, -groove(v) * 0.8, 1.0).normalize();
    [n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5, 1.0]
}

fn tile_rough(u: f32, v: f32) -> [f32; 4] {
    let gap = groove(u).abs().max(groove(v).abs());
    [1.0, 0.35 + 0.6 * gap, 0.0, 1.0]
}

fn leaf(u: f32, v: f32) -> [f32; 4] {
    let (x, y) = ((u * 3.0).fract() * 2.0 - 1.0, (v * 3.0).fract());
    let wide = 0.8 * (y * PI).sin().powf(0.7) * (1.0 - 0.35 * y);
    let vein = if x.abs() < 0.03 || ((y * 9.0 - x.abs() * 3.0).fract() < 0.08) { 1.25 } else { 1.0 };
    [0.16 * vein, 0.42 * vein, 0.14 * vein, if x.abs() < wide && y > 0.02 && y < 0.98 { 1.0 } else { 0.0 }]
}

fn iris(u: f32, v: f32) -> [f32; 4] {
    let (x, y) = ((u - 0.5) * 4.0, (v - 0.5) * 2.0);
    let r = x.hypot(y);
    let ray = 0.8 + 0.2 * (y.atan2(x) * 46.0).sin();
    let c = if r < 0.1 {
        [0.01, 0.01, 0.01]
    } else if r < 0.27 {
        [0.24 * ray, 0.42 * ray, 0.46 * ray]
    } else if r < 0.3 {
        [0.1, 0.14, 0.16]
    } else {
        [0.93, 0.9, 0.88]
    };
    [c[0], c[1], c[2], 1.0]
}

fn sheet(columns: u32, rows: u32, of: impl Fn(f32, f32) -> Vec3) -> MeshData {
    let mut m = MeshData::default();
    for r in 0..=rows {
        for c in 0..=columns {
            let (u, v) = (c as f32 / columns as f32, r as f32 / rows as f32);
            m.positions.push(of(u, v).to_array());
            m.uvs.push([u, v]);
        }
    }
    let row = columns + 1;
    for r in 0..rows {
        for c in 0..columns {
            let (a, b) = (r * row + c, (r + 1) * row + c);
            m.indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    m.compute_normals();
    m
}

fn cloth(u: f32, v: f32) -> Vec3 {
    let (x, z) = ((u - 0.5) * 1.15, (v - 0.5) * 1.15);
    let r = x.hypot(z);
    let over = 0.33f32;
    let hang = (r - over * 0.9).max(0.0);
    let fold = (z.atan2(x) * 9.0).sin() * 0.16 * hang;
    let k = if r > over * 0.9 { (over * 0.9 + hang * 0.28 + fold) / r } else { 1.0 };
    let y = if r < over * 0.9 { (over * over - r * r).sqrt() } else { over * 0.436 - hang * 0.93 };
    Vec3::new(x * k, y.max(-0.37), z * k)
}

fn tuft(at: Vec3) -> Fibres {
    let mut f = Fibres::default();
    for i in 0..2600u32 {
        let (a, t) = (i as f32 * 2.399_963, (i as f32 + 0.5) / 2600.0);
        let root = at + Vec3::new(a.cos(), 0.0, a.sin()) * 0.1 * t.sqrt();
        let lean = Vec3::new(a.cos(), 0.0, a.sin()) * t.sqrt();
        f.counts.push(12);
        for k in 0..12 {
            let s = k as f32 / 11.0;
            let p = root + Vec3::Y * (0.34 * s - 0.17 * s * s * (0.6 + t)) + lean * 0.2 * s * s + Vec3::new((s * 9.0 + a).sin(), 0.0, (s * 8.0 + a).cos()) * 0.006 * s;
            f.points.push(p.to_array());
            f.radius.push(0.00035 * (1.0 - 0.7 * s));
            f.colors.push([0.3, 0.13, 0.05]);
        }
    }
    f
}

fn rim() -> Vec<[f32; 3]> {
    (0..72)
        .map(|i| {
            let a = TAU * i as f32 / 72.0;
            let (x, y) = (a.cos() * 0.86, a.sin() * (0.42 - 0.1 * a.cos().powi(2)));
            (EYE + Vec3::new(x, y, (1.0 - x * x - y * y).max(0.0).sqrt()) * EYE_RADIUS * 1.02).to_array()
        })
        .collect()
}

fn lids() -> MeshData {
    let edge = rim();
    sheet(72, 14, |u, v| {
        let p = Vec3::from(edge[(u * 72.0).round() as usize % 72]) - EYE;
        let out = Vec3::new(p.x, p.y, 0.0).normalize();
        let wide = (p.normalize() * (1.0 - v) + out * v).normalize();
        EYE + wide * EYE_RADIUS * (1.02 + 0.22 * (v * 5.0).min(1.0).powf(0.6)) - Vec3::Z * EYE_RADIUS * 0.2 * v
    })
}

fn build(scene: &mut Scene) -> Result<(), Error> {
    let add = |scene: &mut Scene, t: TextureData| -> Result<TextureId, Error> { Ok(scene.add_texture(t)?) };
    let (striped, normal, rough, leaves, eye) = (add(scene, picture(1024, true, stripes))?, add(scene, picture(256, false, tile_normal))?, add(scene, picture(256, false, tile_rough))?, add(scene, picture(512, true, leaf))?, add(scene, picture(1024, true, iris))?);

    let mut floor = sheet(1, 1, |u, v| Vec3::new((u - 0.5) * 3.2, 0.0, (v - 0.5) * 3.2));
    floor.uvs.iter_mut().for_each(|t| *t = t.map(|x| x * 12.0));
    let floor = scene.add_mesh("floor", floor, Material { base_color: Rgb::bytes(178, 168, 156), roughness: 1.0, ..Default::default() })?;
    scene.set_textures(floor, TextureSet { normal: Some(normal), metal_rough: Some(rough), ..Default::default() })?;

    let under = scene.add_mesh("ball under the cloth", MeshData::uv_sphere(0.24, 48, 32), Material { base_color: Rgb::bytes(150, 90, 70), ..Default::default() })?;
    let over = scene.add_mesh("cloth", sheet(160, 160, cloth), Material { base_color: Rgb::new(1.0, 1.0, 1.0), roughness: 0.9, ..Default::default() })?;
    scene.set_textures(over, TextureSet { base: Some(striped), double_sided: true, ..Default::default() })?;
    for id in [under, over] {
        scene.set_transform(id, Mat4::from_translation(Vec3::new(-0.55, 0.4, 0.0)));
    }

    let card = scene.add_mesh("leaves", sheet(8, 8, |u, v| Vec3::new((u - 0.5) * 0.7, (1.0 - v) * 0.7, 0.05 * (u * PI).sin())), Material { base_color: Rgb::new(1.0, 1.0, 1.0), roughness: 0.6, ..Default::default() })?;
    scene.set_textures(card, TextureSet { base: Some(leaves), alpha_cutoff: Some(0.5), double_sided: true, ..Default::default() })?;
    scene.set_transform(card, Mat4::from_rotation_translation(Quat::from_rotation_y(0.5), Vec3::new(0.35, 0.02, -0.55)));

    let lacquer = scene.add_mesh("lacquered ball", MeshData::uv_sphere(0.16, 64, 40), Material { base_color: Rgb::bytes(150, 24, 28), roughness: 0.55, ..Default::default() })?;
    scene.set_textures(lacquer, TextureSet { clearcoat: 1.0, ..Default::default() })?;
    scene.set_transform(lacquer, Mat4::from_translation(Vec3::new(0.08, 0.16, 0.42)));
    let metal = scene.add_mesh("metal ball", MeshData::uv_sphere(0.13, 64, 40), Material { base_color: Rgb::bytes(226, 184, 110), metallic: 1.0, roughness: 0.22, ..Default::default() })?;
    scene.set_transform(metal, Mat4::from_translation(Vec3::new(-0.25, 0.13, 0.72)));

    let pane = scene.add_mesh("glass", MeshData::cuboid([0.16, 0.22, 0.006]), Material { base_color: Rgb::bytes(70, 120, 150), roughness: 0.1, ..Default::default() })?;
    scene.set_colors(pane, Some(vec![[1.0, 1.0, 1.0, 0.3]; 24]))?;
    scene.set_textures(pane, TextureSet { blend: true, clearcoat: 1.0, double_sided: true, ..Default::default() })?;
    scene.set_transform(pane, Mat4::from_rotation_translation(Quat::from_rotation_y(-0.35), Vec3::new(1.02, 0.222, -0.1)));

    let ball = scene.add_mesh("eye", MeshData::uv_sphere(EYE_RADIUS, 64, 40), Material { base_color: Rgb::new(1.0, 1.0, 1.0), roughness: 0.25, ..Default::default() })?;
    scene.set_textures(ball, TextureSet { base: Some(eye), clearcoat: 1.0, ..Default::default() })?;
    scene.set_transform(ball, Mat4::from_rotation_translation(Quat::from_rotation_y(PI), EYE));
    let skin = scene.add_mesh("eyelids", lids(), Material { base_color: Rgb::bytes(206, 150, 128), roughness: 0.5, ..Default::default() })?;
    scene.set_textures(skin, TextureSet { clearcoat: 0.05, double_sided: true, ..Default::default() })?;
    scene.add_tear_line("tears", MeshData::tear_line(&rim(), EYE.to_array(), EYE_RADIUS, EYE_RADIUS * 0.06))?;

    scene.add_fibres(tuft(Vec3::new(0.02, 0.0, -0.3)), 0)?;
    Ok(())
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }))
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * 4 + 1) as usize * height as usize);
    for row in rgba.chunks_exact(width as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks = raw.len().div_ceil(65_535);
    for (i, block) in raw.chunks(65_535).enumerate() {
        z.push(u8::from(i + 1 == blocks));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), x| {
        let a = (a + u32::from(*x)) % 65_521;
        (a, (b + a) % 65_521)
    });
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let header = [&width.to_be_bytes()[..], &height.to_be_bytes()[..], &[8, 6, 0, 0, 0]].concat();
    for (kind, data) in [(b"IHDR", &header), (b"IDAT", &z), (b"IEND", &Vec::new())] {
        let body = [&kind[..], data].concat();
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    }
    out
}

fn main() -> Result<(), Error> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let gpu = Gpu::open(&GpuOptions::default())?;
    println!("adapter: {} ({})", gpu.summary().name, gpu.summary().backend);
    let mut scene = Scene::new();
    build(&mut scene)?;
    let wide = Camera { target: Vec3::new(0.15, 0.26, 0.05), yaw: 0.28, pitch: 0.34, distance: 2.5, ..Default::default() };
    let close = Camera { target: EYE + Vec3::Z * EYE_RADIUS, yaw: 0.2, pitch: 0.05, distance: 0.55, ..Default::default() };
    let style = Style { background: Rgb::bytes(64, 66, 72), ..Default::default() };
    let mut viewport = Viewport::new(&gpu, style, ViewportOptions::default());
    let softbox = AreaLight { shape: AreaShape::Softbox { width: 0.9, height: 0.9 }, position: [1.9, 1.7, 1.2], target: [0.1, 0.2, 0.0], color: Rgb::bytes(255, 240, 222), intensity: 26.0 };
    for (name, camera, quality) in [("plain", wide, Quality::default()), ("full", wide, Quality::full()), ("eye", close, Quality::full()), ("softbox", wide, Quality::full())] {
        viewport.set_quality(quality);
        viewport.studio = (name == "softbox").then(|| StudioLights { lights: vec![softbox], ..Default::default() });
        let mut camera = camera;
        for turn in 0..4 {
            camera.yaw += if turn < 2 { 0.01 } else { 0.0 };
            let start = Instant::now();
            let frame = viewport.render_rgba(&gpu, &scene, &camera, WIDTH, HEIGHT)?;
            let what = ["first", "turned", "still", "still again"][turn];
            println!("{name}, {what}: {:.1} ms, {:?}", start.elapsed().as_secs_f32() * 1e3, viewport.timings());
            if turn == 3 {
                let out = Path::new(&folder).join(format!("textured-{name}.png"));
                std::fs::write(&out, png(frame.width, frame.height, &frame.rgba))?;
                println!("wrote {}", out.display());
            }
        }
    }
    Ok(())
}
