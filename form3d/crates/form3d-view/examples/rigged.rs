//! Poses a 100,000 triangle creature with 60 joints and 20 morph targets on the GPU, writes a picture of it, and
//! prints what the rig costs and how far it is from the same pose worked out on the CPU:
//! `cargo run -p form3d-view --release --example rigged [out.png]`.
//! In the picture: the creature at rest, blended linearly, and blended as dual quaternions with a tuft of hair that
//! follows its top joint.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::Instant;

use form3d_view::{Camera, Fibres, Gpu, GpuOptions, Material, MeshData, MorphTarget, ObjectId, Rgb, RigMesh, Scene, SkinMethod, StrandsRig, Style, Viewport, ViewportOptions};
use frg_core::{Document, Joint, Morph, Node, SkinSet, Skeleton};
use glam::{Mat4, Quat, Vec3};

const WIDTH: u32 = 1440;
const HEIGHT: u32 = 760;
const SPINE: usize = 12;
const ARMS: usize = 8;
const ARM_JOINTS: usize = 6;
const JOINTS: usize = SPINE + ARMS * ARM_JOINTS;
const FOOT: f32 = 0.34;
const TALL: f32 = 0.9;
const REACH: f32 = 0.85;
const FRAMES: usize = 60;

type Error = Box<dyn std::error::Error>;

fn joint_rest(j: usize) -> (Option<usize>, Vec3) {
    if j < SPINE {
        return (j.checked_sub(1), Vec3::Y * (FOOT + TALL * j as f32 / SPINE as f32));
    }
    let (arm, k) = ((j - SPINE) / ARM_JOINTS, (j - SPINE) % ARM_JOINTS);
    (Some(if k == 0 { 0 } else { j - 1 }), Vec3::Y * FOOT + outward(arm) * (0.1 + REACH * k as f32 / ARM_JOINTS as f32))
}

fn outward(arm: usize) -> Vec3 {
    let a = TAU * (arm as f32 + 0.5) / ARMS as f32;
    Vec3::new(a.sin(), 0.0, a.cos())
}

/// A tube of `bands` by `segments` quads along a chain of `count` joints from `first`, with each vertex held by the
/// joints nearest to it, as many as `wide` allows.
struct Tube {
    first: usize,
    count: usize,
    from: Vec3,
    along: Vec3,
    bands: u32,
    segments: u32,
    wide: f32,
}

fn tube(out: &mut RigMesh, colours: &mut Vec<[f32; 4]>, t: &Tube, radius: impl Fn(f32) -> f32, colour: impl Fn(f32, f32) -> Vec3) {
    let way = t.along.normalize();
    let side = if way.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let (u, w) = (side, way.cross(side));
    let base = out.mesh.positions.len() as u32;
    let more = out.more.get_or_insert_with(Default::default);
    for b in 0..=t.bands {
        let s = b as f32 / t.bands as f32;
        for k in 0..=t.segments {
            let a = TAU * (k % t.segments) as f32 / t.segments as f32;
            let p = t.from + t.along * s + (u * a.cos() + w * a.sin()) * radius(s);
            out.mesh.positions.push(p.to_array());
            out.mesh.uvs.push([k as f32 / t.segments as f32, s]);
            colours.push(colour(s, a).extend(1.0).to_array());
            let at = s * t.count as f32 - 0.5;
            let mut held: Vec<(u16, f32)> = (0..t.count).map(|j| ((t.first + j) as u16, (1.0 - ((at - j as f32) / t.wide).powi(2)).max(0.0).powi(3))).filter(|e| e.1 > 0.0).collect();
            held.sort_by(|a, b| b.1.total_cmp(&a.1));
            held.resize(8, (0, 0.0));
            let total: f32 = held.iter().map(|e| e.1).sum();
            let four = |from: usize| ([0, 1, 2, 3].map(|k| held[from + k].0), [0, 1, 2, 3].map(|k| held[from + k].1 / total));
            let (a, b) = (four(0), four(4));
            out.joints.push(a.0);
            out.weights.push(a.1);
            more.0.push(b.0);
            more.1.push(b.1);
        }
    }
    let row = t.segments + 1;
    for b in 0..t.bands {
        for k in 0..t.segments {
            let (a, c) = (base + b * row + k, base + (b + 1) * row + k);
            out.mesh.indices.extend([a, a + 1, c, a + 1, c + 1, c]);
        }
    }
}

fn swell(name: String, mesh: &MeshData, centre: Vec3, size: f32, by: f32) -> MorphTarget {
    let mut m = MorphTarget { name, ..Default::default() };
    for (v, (p, n)) in mesh.positions.iter().zip(&mesh.normals).enumerate() {
        let d = Vec3::from(*p).distance(centre) / size;
        if d < 1.0 {
            m.vertices.push(v as u32);
            m.deltas.push((Vec3::from(*n) * by * (1.0 - d * d).powi(2)).to_array());
        }
    }
    m
}

/// The creature: a mantle on a spine of 12 joints and eight arms of 6, and 20 swellings as morph targets. `wide`
/// sets how many joints share a vertex.
fn creature(wide: f32, dual_quaternion: bool) -> (RigMesh, Vec<[f32; 4]>) {
    let mut rig = RigMesh { dual_quaternion, ..Default::default() };
    let mut colours = Vec::new();
    let mantle = Tube { first: 0, count: SPINE, from: Vec3::Y * (FOOT - 0.1), along: Vec3::Y * (TALL + 0.1), bands: 125, segments: 80, wide };
    let dome = |s: f32| 0.24 * (1.0 - (2.0 * s - 1.0).abs().powf(2.6)).max(0.0).powf(0.55) * (0.72 + 0.5 * (s * 2.6).sin());
    tube(&mut rig, &mut colours, &mantle, dome, |s, a| Vec3::new(0.62, 0.2, 0.16).lerp(Vec3::new(0.9, 0.52, 0.3), (0.5 + 0.5 * (a * 7.0).sin() * (s * 30.0).cos()) * 0.6));
    for arm in 0..ARMS {
        let t = Tube { first: SPINE + arm * ARM_JOINTS, count: ARM_JOINTS, from: Vec3::Y * FOOT + outward(arm) * 0.03, along: outward(arm) * (REACH + 0.1), bands: 125, segments: 40, wide };
        tube(&mut rig, &mut colours, &t, |s| (0.085 * (1.0 - s) + 0.018) * (1.0 - s.powi(24)), |s, a| Vec3::new(0.62, 0.2, 0.16).lerp(Vec3::new(0.95, 0.78, 0.62), if a.cos() < -0.3 { 0.8 } else { 0.25 * s }));
    }
    rig.mesh.compute_normals();
    let mut morphs: Vec<MorphTarget> = (0..12)
        .map(|k| {
            let a = TAU * k as f32 * 0.382;
            let y = FOOT + 0.25 + 0.045 * k as f32;
            swell(format!("swell {k}"), &rig.mesh, Vec3::new(0.2 * a.sin(), y, 0.2 * a.cos()), 0.13, 0.07)
        })
        .collect();
    morphs.extend((0..ARMS).map(|arm| swell(format!("arm {arm}"), &rig.mesh, Vec3::Y * FOOT + outward(arm) * 0.45, 0.14, 0.05)));
    rig.morphs = Arc::new(morphs);
    (rig, colours)
}

fn document(rig: &RigMesh) -> Document {
    let n = rig.mesh.positions.len();
    let mut mesh = frg_core::Mesh { name: "creature".into(), positions: rig.mesh.positions.clone(), normals: rig.mesh.normals.clone(), uvs: rig.mesh.uvs.clone(), indices: rig.mesh.indices.clone(), ..Default::default() };
    mesh.skin = vec![SkinSet { joints: rig.joints.clone(), weights: rig.weights.clone() }];
    if let Some((j, w)) = rig.more.as_ref().filter(|m| m.1.iter().flatten().any(|w| *w > 0.0)) {
        mesh.skin.push(SkinSet { joints: j.clone(), weights: w.clone() });
    }
    for m in rig.morphs.iter() {
        let mut dense = vec![[0.0; 3]; n];
        for (v, d) in m.vertices.iter().zip(&m.deltas) {
            dense[*v as usize] = *d;
        }
        mesh.morphs.push(Morph { name: m.name.clone(), normals: vec![[0.0; 3]; n], positions: dense });
    }
    let mut nodes: Vec<Node> = Vec::new();
    let mut joints = Vec::new();
    for j in 0..JOINTS {
        let (parent, at) = joint_rest(j);
        let local = at - parent.map_or(Vec3::ZERO, |p| joint_rest(p).1);
        nodes.push(Node { name: format!("joint {j}"), parent, translation: local.to_array(), ..Default::default() });
        if let Some(p) = parent {
            nodes[p].children.push(j);
        }
        joints.push(Joint { name: format!("joint {j}"), node: j, parent, inverse_bind: Mat4::from_translation(-at).to_cols_array() });
    }
    Document { name: "creature".into(), meshes: vec![mesh], nodes, skeleton: Some(Skeleton { joints }), ..Default::default() }
}

/// The pose at a moment: joint locals and morph weights.
fn moment(rest: &[Mat4], time: f32) -> (Vec<Mat4>, Vec<f32>) {
    let mut locals = rest.to_vec();
    for (j, l) in locals.iter_mut().enumerate() {
        let turn = if j < SPINE {
            Quat::from_rotation_z(0.07 * (time + 0.3 * j as f32).sin()) * Quat::from_rotation_y(0.1)
        } else {
            let (arm, k) = ((j - SPINE) / ARM_JOINTS, (j - SPINE) % ARM_JOINTS);
            let across = outward(arm).cross(Vec3::Y);
            let lift = if k == 0 { -0.25 } else { 0.5 * (time + 0.8 * arm as f32 + 0.5 * k as f32).sin() + 0.2 };
            Quat::from_axis_angle(across, lift) * Quat::from_axis_angle(outward(arm), 0.25) * Quat::from_rotation_y(0.18 * (time + arm as f32).cos())
        };
        *l *= Mat4::from_quat(turn);
    }
    (locals, (0..20).map(|k| (0.5 + 0.5 * (time * 1.7 + 1.1 * k as f32).sin()).powi(2)).collect())
}

fn tuft() -> Fibres {
    let mut f = Fibres::default();
    let golden = TAU * 0.381_966;
    for i in 0..2400 {
        let (r, a) = (0.1 * ((i as f32 + 0.5) / 2400.0).sqrt(), i as f32 * golden);
        let mut p = Vec3::new(r * a.cos(), FOOT + TALL - 0.055 - 1.8 * r * r, r * a.sin());
        let mut way = (Vec3::new(a.cos() * r * 9.0, 1.0, a.sin() * r * 9.0)).normalize();
        f.counts.push(14);
        for k in 0..14 {
            f.points.push(p.to_array());
            f.radius.push(0.0004 * (1.0 - 0.06 * k as f32));
            f.colors.push([0.05 + 0.02 * k as f32, 0.03 + 0.008 * k as f32, 0.02]);
            way = (way - Vec3::Y * 0.16).normalize();
            p += way * 0.016;
        }
    }
    f
}

fn furthest_mm(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    a.iter().zip(b).map(|(a, b)| Vec3::from(*a).distance(Vec3::from(*b))).fold(0.0, f32::max) * 1000.0
}

fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

struct Bench {
    viewport: Viewport,
    camera: Camera,
    target: wgpu::TextureView,
}

use form3d_view::wgpu;

impl Bench {
    fn new(gpu: &Gpu, camera: Camera) -> Bench {
        let target = gpu.device().create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 320, height: 180, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Bench { viewport: Viewport::new(gpu, Style::default(), ViewportOptions::default()), camera, target: target.create_view(&Default::default()) }
    }

    /// The middle of `FRAMES` frames' CPU milliseconds: `change` the scene, upload and record. The GPU's own work is
    /// waited for outside the clock, since a software adapter shares the processor.
    fn run(&mut self, gpu: &Gpu, scene: &mut Scene, mut change: impl FnMut(&mut Scene, f32) -> Result<(), Error>) -> Result<(f64, f64), Error> {
        let (mut posing, mut sending) = (Vec::new(), Vec::new());
        for k in 0..FRAMES + 4 {
            let clock = Instant::now();
            change(scene, k as f32 * 0.05)?;
            let posed = clock.elapsed().as_secs_f64() * 1e3;
            let mut encoder = gpu.device().create_command_encoder(&Default::default());
            self.viewport.encode(gpu, &mut encoder, &self.target, wgpu::TextureFormat::Rgba8UnormSrgb, 320, 180, scene, &self.camera);
            let all = clock.elapsed().as_secs_f64() * 1e3;
            gpu.queue().submit([encoder.finish()]);
            gpu.device().poll(wgpu::PollType::wait_indefinitely())?;
            if k >= 4 {
                posing.push(posed);
                sending.push(all - posed);
            }
        }
        Ok((middle(posing), middle(sending)))
    }
}

fn say(what: &str, (pose, send): (f64, f64)) -> f64 {
    println!("  {what:<58} {pose:>8.3} {send:>8.3} {:>8.3}", pose + send);
    pose + send
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }))
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let raw: Vec<u8> = rgba.chunks_exact(width as usize * 4).flat_map(|row| std::iter::once(0).chain(row.iter().copied())).collect();
    let mut z = vec![0x78, 0x01];
    let blocks = raw.chunks(65_535);
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        let len = block.len() as u16;
        z.push(u8::from(i == last));
        z.extend(len.to_le_bytes().into_iter().chain((!len).to_le_bytes()));
        z.extend_from_slice(block);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), x| ((a + u32::from(*x)) % 65_521, (b + (a + u32::from(*x)) % 65_521) % 65_521));
    z.extend(((b << 16) | a).to_be_bytes());
    let header: Vec<u8> = [width, height].into_iter().flat_map(u32::to_be_bytes).chain([8, 6, 0, 0, 0]).collect();
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    for (kind, data) in [(b"IHDR", &header), (b"IDAT", &z), (b"IEND", &Vec::new())] {
        let body: Vec<u8> = kind.iter().chain(data).copied().collect();
        out.extend((data.len() as u32).to_be_bytes());
        out.extend_from_slice(&body);
        out.extend(crc32(&body).to_be_bytes());
    }
    out
}

fn main() -> Result<(), Error> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "form3d-view-rigged.png".into());
    let gpu = Gpu::open(&GpuOptions::default())?;
    let s = gpu.summary();
    println!("adapter: {} ({}, {}), compute {}", s.name, s.backend, s.device_type, if gpu.compute() { "yes" } else { "no" });
    let material = Material { base_color: Rgb::new(1.0, 1.0, 1.0), roughness: 0.42, ..Default::default() };

    let (rig, colours) = creature(2.0, false);
    println!("mesh: {} triangles, {} vertices, {JOINTS} joints, {} morph targets moving {} vertices in all", rig.mesh.triangle_count(), rig.mesh.positions.len(), rig.morphs.len(), rig.morphs.iter().map(|m| m.vertices.len()).sum::<usize>());
    let doc = Arc::new(document(&rig));
    let skel = frg_drive::Skel::new(&doc).ok_or("no skeleton")?;
    let rest = frg_drive::rest_locals(&doc);

    let mut camera = Camera { yaw: 0.35, pitch: 0.34, ..Default::default() };
    let mut checker = Viewport::new(&gpu, Style::default(), ViewportOptions::default());
    println!("furthest vertex, in millimetres, over 5 poses: the GPU from its CPU twin, and from frg-drive's evaluation");
    for (wide, dual) in [(2.0, false), (2.0, true), (3.6, false), (3.6, true)] {
        let (rig, _) = creature(wide, dual);
        let most = rig.weights.iter().zip(&rig.more.as_ref().ok_or("no further weights")?.1).map(|(a, b)| a.iter().chain(b).filter(|w| **w > 0.0).count()).max().unwrap_or(0);
        let doc = document(&rig);
        let mut scene = Scene::new();
        let id = scene.add_rigged("creature", rig, material)?;
        let (mut twin, mut drive) = (0.0f32, 0.0f32);
        for k in 0..5 {
            let (locals, morphs) = moment(&rest, k as f32 * 1.3);
            scene.set_rig(id, Arc::new(skel.skin(&locals)), &morphs)?;
            let drawn = checker.drawn_positions(&gpu, &scene, id)?;
            twin = twin.max(furthest_mm(&drawn, &scene.rigged_positions(id).ok_or("not rigged")?));
            let request = frg_drive::preview::Request { mesh: 0, method: if dual { "dqs" } else { "lbs" }, iterations: 0, step: 0.0, compare: false };
            drive = drive.max(furthest_mm(&drawn, &frg_drive::preview::evaluate(&doc, &locals, &morphs, &request)?.positions));
        }
        println!("  {} blend, up to {most} joints a vertex: {twin:.5} and {drive:.5}", if dual { "dual quaternion" } else { "linear" });
        let posed = scene.rigged_positions(id).ok_or("not rigged")?;
        let raised: Vec<[f32; 3]> = posed.iter().map(|p| [p[0], p[1] + 0.1, p[2]]).collect();
        scene.set_shape(id, raised.clone(), None)?;
        let over = furthest_mm(&checker.drawn_positions(&gpu, &scene, id)?, &raised);
        let (locals, morphs) = moment(&rest, 5.2);
        scene.set_rig(id, Arc::new(skel.skin(&locals)), &morphs)?;
        let back = furthest_mm(&checker.drawn_positions(&gpu, &scene, id)?, &posed);
        scene.set_colors(id, Some(vec![[0.5, 0.5, 0.5, 1.0]; posed.len()]))?;
        let painted = furthest_mm(&checker.drawn_positions(&gpu, &scene, id)?, &posed);
        println!("    a shape set over the pose: {over:.5}; posed again: {back:.5}; painted while posed: {painted:.5}");
    }

    let mut scene = Scene::new();
    let add = |scene: &mut Scene, dual: bool| -> Result<ObjectId, Error> {
        let id = scene.add_rigged("creature", RigMesh { dual_quaternion: dual, ..rig.clone() }, material)?;
        scene.set_colors(id, Some(colours.clone()))?;
        Ok(id)
    };
    let id = add(&mut scene, false)?;
    if let Some(b) = scene.bounds(false) {
        camera.frame(b, 320.0 / 180.0);
    }
    println!("CPU milliseconds a frame, the middle of {FRAMES}: to pose, to upload and record, together");
    let mut bench = Bench::new(&gpu, camera);
    let mut pose_rig = |scene: &mut Scene, t: f32| -> Result<(), Error> {
        let (locals, morphs) = moment(&rest, t);
        Ok(scene.set_rig(id, Arc::new(skel.skin(&locals)), &morphs)?)
    };
    let new = say("set_rig, on the GPU", bench.run(&gpu, &mut scene, &mut pose_rig)?);
    bench.viewport.set_rig_on_cpu(true);
    say("set_rig, on the CPU (an adapter without compute)", bench.run(&gpu, &mut scene, &mut pose_rig)?);
    let mut old_scene = Scene::new();
    let old = old_scene.add_skinned("creature", doc.clone(), 0, SkinMethod::Linear, material)?;
    old_scene.set_colors(old, Some(colours.clone()))?;
    say("pose, positions and normals sent", bench.run(&gpu, &mut old_scene, |s, t| {
        let (locals, morphs) = moment(&rest, t);
        Ok(s.pose(old, &locals, Some(&morphs))?)
    })?);
    let before = say("pose, the whole mesh sent, as it was up to 0.18.0", bench.run(&gpu, &mut old_scene, |s, t| {
        let (locals, morphs) = moment(&rest, t);
        s.pose(old, &locals, Some(&morphs))?;
        Ok(s.set_shading(old, form3d_view::Shading::Standard)?)
    })?);
    println!("  set_rig is {:.0} times lighter than pose was", before / new);

    let top = Mat4::from_translation(Vec3::ZERO);
    let mut hairy = Scene::new();
    let body = add(&mut hairy, false)?;
    let hair = hairy.add_fibres(tuft(), 0)?;
    hairy.set_strands_rig(hair, Some(StrandsRig::Joint { object: body, joint: SPINE - 1 }))?;
    say("set_rig with 2,400 hairs that follow a joint", bench.run(&gpu, &mut hairy, |s, t| {
        let (locals, morphs) = moment(&rest, t);
        Ok(s.set_rig(body, Arc::new(skel.skin(&locals)), &morphs)?)
    })?);
    say("the same hairs built again every frame", bench.run(&gpu, &mut hairy, |s, t| {
        let (locals, morphs) = moment(&rest, t);
        s.set_rig(body, Arc::new(skel.skin(&locals)), &morphs)?;
        s.set_strands_look(hair, Rgb::new(1.0, 1.0, 1.0), Rgb::new(1.0, 1.0, 1.0), 1.0, top, true);
        Ok(())
    })?);

    let mut show = Scene::new();
    let places = [-2.0, 0.0, 2.0].map(|x| Mat4::from_translation(Vec3::new(x, 0.0, 0.0)));
    let three = [add(&mut show, false)?, add(&mut show, false)?, add(&mut show, true)?];
    let (locals, morphs) = moment(&rest, 2.1);
    let joints = Arc::new(skel.skin(&locals));
    for (k, id) in three.into_iter().enumerate() {
        show.set_transform(id, places[k]);
        if k > 0 {
            show.set_rig(id, joints.clone(), &morphs)?;
        }
    }
    for k in [0, 2] {
        let hair = show.add_fibres(tuft(), 0)?;
        show.set_strands_rig(hair, Some(StrandsRig::Joint { object: three[k], joint: SPINE - 1 }))?;
    }
    if let Some(b) = show.bounds(false) {
        camera.frame(b, WIDTH as f32 / HEIGHT as f32);
        camera.distance *= 0.48;
    }
    let mut viewport = Viewport::new(&gpu, Style::default(), ViewportOptions::default());
    let frame = viewport.render_rgba(&gpu, &show, &camera, WIDTH, HEIGHT)?;
    std::fs::write(&out, png(frame.width, frame.height, &frame.rgba))?;
    for _ in 0..3 {
        viewport.render_rgba(&gpu, &show, &camera, WIDTH, HEIGHT)?;
    }
    println!("wrote {out}; {:?}", viewport.timings());

    viewport.set_rig_on_cpu(true);
    let by_cpu = viewport.render_rgba(&gpu, &show, &camera, WIDTH, HEIGHT)?;
    let other = frame.rgba.iter().zip(&by_cpu.rgba).filter(|(a, b)| a.abs_diff(**b) > 2).count();
    println!("the same picture with the rig on the CPU: {other} of {} values differ by more than 2 of 255", frame.rgba.len());

    let tip = Vec3::from(show.rigged_positions(three[2]).ok_or("not rigged")?[5000]);
    let ndc = camera.view_projection(WIDTH as f32 / HEIGHT as f32).project_point3(places[2].transform_point3(tip));
    let (x, y) = ((ndc.x + 1.0) * 0.5 * WIDTH as f32, (1.0 - ndc.y) * 0.5 * HEIGHT as f32);
    match viewport.pick(&gpu, &show, &camera, x, y, WIDTH, HEIGHT)? {
        Some(p) => println!("pixel ({x:.0}, {y:.0}): object {} triangle {} at {:?}", p.object, p.triangle, p.position),
        None => println!("pixel ({x:.0}, {y:.0}): nothing"),
    }
    Ok(())
}
