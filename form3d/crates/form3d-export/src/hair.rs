use frg_core::Mesh;
use frg_groom::{Fibres, Groom, Lashes, Ribbons};
use glam::{Mat4, Vec3};

use crate::character::{rigid, Character, Part};
use crate::curves::{Curve, Curves};
use crate::surface::{Surface, Texture};

/// frg-groom's fibres as curves in the body's frame: the head frame's points moved by `origin` (the head joint's
/// position on the body the head was taken from, `frg_groom::Head::origin`), every per-point and per-fibre value
/// carried over, guides flagged.
pub fn curves_from_fibres(name: &str, f: &Fibres, origin: Vec3) -> Curves {
    let s = f.samples;
    let curves = (0..f.count())
        .map(|i| {
            let r = i * s..(i + 1) * s;
            Curve {
                points: f.points[r.clone()].iter().map(|p| (Vec3::from(*p) + origin).to_array()).collect(),
                radius: f.radius[r.clone()].to_vec(),
                color: f.colour[r].to_vec(),
                root_uv: f.root_uv[i],
                lock: f.lock[i],
                guide: f.is_guide[i],
            }
        })
        .collect();
    Curves { name: name.into(), curves }
}

/// A groom's guides as curves (guide flag set), tapered from the groom's fibre width and coloured by its pigment,
/// in the body's frame.
pub fn curves_from_guides(g: &Groom, origin: Vec3) -> Curves {
    let colour = g.pigment.colour();
    let curves = g
        .guides
        .iter()
        .map(|guide| {
            let pts: Vec<[f32; 3]> = guide.stations().iter().map(|p| (*p + origin).to_array()).collect();
            let mut c = Curve::tapered(pts, 0.5 * g.width * guide.thickness.max(0.05), 0.04 * g.width, colour);
            c.lock = guide.lock;
            c.guide = true;
            c
        })
        .collect();
    Curves { name: format!("{} guides", g.name), curves }
}

/// A card texture for hair locks: strands down the card as alpha, tapered toward the tip, from a fixed seed, so
/// every export carries the same bytes. White, for the vertex colours to tint.
pub fn card_texture(width: u32, height: u32, strands: u32) -> Texture {
    let (w, h) = (width.max(8), height.max(8));
    let mut a = vec![0.0f32; (w * h) as usize];
    let mut x = 0x2545_F491u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as f32 / u32::MAX as f32
    };
    for _ in 0..strands {
        let centre = next() * w as f32;
        let wave = next() * 0.04;
        let phase = next() * std::f32::consts::TAU;
        let end = 0.7 + 0.3 * next();
        let thick = 0.6 + 0.9 * next();
        for row in 0..h {
            let t = (row as f32 + 0.5) / h as f32;
            if t > end {
                break;
            }
            let c = centre + (t * 9.0 + phase).sin() * wave * w as f32;
            let half = thick * (1.0 - 0.92 * (t / end).powi(4)) * 0.5;
            for col in 0..w {
                let d = ((col as f32 + 0.5) - c).abs();
                let cover = (half + 0.5 - d).clamp(0.0, 1.0);
                let i = (row * w + col) as usize;
                a[i] = 1.0 - (1.0 - a[i]) * (1.0 - cover);
            }
        }
    }
    let rgba = a.iter().flat_map(|v| [255, 255, 255, (v * 255.0 + 0.5) as u8]).collect();
    Texture { width: w, height: h, rgba }
}

/// One card per lock of the fibres: the lock's mean fibre (point by point) as the card's spine, lying across the
/// head (its side perpendicular to the spine and to the direction out from the head centre), as wide as the lock's
/// fibres spread across it (twice their spread, at least two fibre radii), the lock's mean colour as vertex colour,
/// u across the card and v from root to tip. In the body's frame (`origin` as for `curves_from_fibres`).
pub fn lock_cards(f: &Fibres, origin: Vec3, centre: Vec3) -> (Mesh, Vec<[f32; 4]>) {
    let s = f.samples;
    let mut locks: Vec<u32> = f.lock.clone();
    locks.sort_unstable();
    locks.dedup();
    let mut mesh = Mesh { name: "hair cards".into(), ..Default::default() };
    let mut colours = Vec::new();
    for lock in locks {
        let members: Vec<usize> = (0..f.count()).filter(|i| f.lock[*i] == lock && !f.is_guide[*i]).collect();
        if members.is_empty() {
            continue;
        }
        let m = members.len() as f32;
        let mean: Vec<Vec3> = (0..s).map(|k| members.iter().map(|i| Vec3::from(f.points[i * s + k])).sum::<Vec3>() / m).collect();
        let base = mesh.positions.len() as u32;
        for k in 0..s {
            let t = if k + 1 < s { mean[k + 1] - mean[k] } else { mean[k] - mean[k - 1] };
            let t = t.try_normalize().unwrap_or(Vec3::NEG_Y);
            let out = (mean[k] - centre).try_normalize().unwrap_or(Vec3::Z);
            let side = t.cross(out).try_normalize().unwrap_or(Vec3::X);
            let normal = side.cross(t).try_normalize().unwrap_or(out);
            let spread = (members.iter().map(|i| (Vec3::from(f.points[i * s + k]) - mean[k]).dot(side).powi(2)).sum::<f32>() / m).sqrt();
            let radius = members.iter().map(|i| f.radius[i * s + k]).fold(0.0f32, f32::max);
            let width = (2.0 * 2.0 * spread).max(4.0 * radius).max(1e-4);
            let colour = members.iter().map(|i| Vec3::from(f.colour[i * s + k])).sum::<Vec3>() / m;
            let v = k as f32 / (s - 1).max(1) as f32;
            for (sgn, u) in [(-0.5f32, 0.0f32), (0.5, 1.0)] {
                mesh.positions.push((mean[k] + side * (sgn * width) + origin).to_array());
                mesh.normals.push(normal.to_array());
                mesh.uvs.push([u, v]);
                colours.push([colour.x, colour.y, colour.z, 1.0]);
            }
        }
        for k in 0..s as u32 - 1 {
            let (a, b, c, d) = (base + 2 * k, base + 2 * k + 1, base + 2 * k + 2, base + 2 * k + 3);
            mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    (mesh, colours)
}

fn ribbon_mesh(name: &str, r: &Ribbons, origin: Vec3) -> (Mesh, Vec<[f32; 4]>) {
    let mesh = Mesh {
        name: name.into(),
        positions: r.positions.iter().map(|p| (Vec3::from(*p) + origin).to_array()).collect(),
        normals: r.normals.clone(),
        uvs: r.uvs.clone(),
        indices: r.indices.clone(),
        ..Default::default()
    };
    let colours = r.colour.iter().zip(&r.alpha).map(|(c, a)| [c[0], c[1], c[2], *a]).collect();
    (mesh, colours)
}

/// The hair of a character as rigid parts on its head joint, for game engines that draw cards: lock cards from the
/// fibres with a strand alpha texture, the brows' ribbons with their vertex alpha, the lashes' cards with their
/// coverage map. Everything comes in frg-groom's head frame and is moved by `origin` (`frg_groom::Head::origin`);
/// `centre` is the head centre in the body's frame the cards lie across. Returns the parts added.
pub fn add_hair(c: &mut Character, head: usize, origin: Vec3, centre: Vec3, fibres: Option<&Fibres>, brows: Option<&Ribbons>, lashes: Option<&Lashes>) -> Result<Vec<usize>, String> {
    if head >= c.joints.len() {
        return Err(format!("joint {head} is not in the character"));
    }
    let j = head as u16;
    let mut added = Vec::new();
    let mut put = |c: &mut Character, mesh: Mesh, colours: Vec<[f32; 4]>, surface: Surface| {
        if mesh.positions.is_empty() {
            return;
        }
        let s = c.add_surface(surface);
        let mut m = rigid(&mesh.name, &mesh.positions, &mesh.normals, &mesh.indices, Mat4::IDENTITY, j);
        m.uvs = mesh.uvs;
        added.push(c.add_part(Part { mesh: m, colors: Some(colours), surface: Some(s), reduced: None }));
    };
    if let Some(f) = fibres {
        let (mesh, col) = lock_cards(f, origin, centre);
        let mut s = Surface::plain("hair cards", [1.0; 3], 0.45);
        s.texture = Some(card_texture(64, 256, 48));
        s.alpha_cutoff = Some(0.35);
        s.double_sided = true;
        put(c, mesh, col, s);
    }
    if let Some(b) = brows {
        let (mesh, col) = ribbon_mesh("brows", b, origin);
        let mut s = Surface::plain("brows", [1.0; 3], 0.5);
        s.blend = true;
        s.double_sided = true;
        put(c, mesh, col, s);
    }
    if let Some(l) = lashes {
        let (mesh, col) = ribbon_mesh("lashes", &l.cards, origin);
        let col = col.into_iter().map(|_| [1.0, 1.0, 1.0, 1.0]).collect();
        let mut s = Surface::plain("lashes", [1.0; 3], 0.5);
        let px = l.coverage.len() / 4;
        let w = l.map[0].max(16);
        if w > 0 && px > 0 && px % w as usize == 0 {
            s.texture = Some(Texture { width: w, height: (px / w as usize) as u32, rgba: l.coverage.clone() });
        }
        s.blend = true;
        s.double_sided = true;
        put(c, mesh, col, s);
    }
    Ok(added)
}
