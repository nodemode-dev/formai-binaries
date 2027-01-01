use std::collections::HashMap;

use glam::Vec3;

use crate::build::tidy;
use crate::gltf::{neighbour, picture, Uri};
use crate::{Alpha, FigMaterial, FigMesh, FigTexture, Figure, Wrap};

const MAX_MESHES: usize = 512;
const MAX_POINTS: usize = 40_000_000;

type Corner = [i32; 3];

#[derive(Default)]
struct Part {
    object: String,
    material: Option<usize>,
    corners: Vec<Corner>,
    faces: Vec<[u32; 3]>,
    seen: HashMap<Corner, u32>,
}

fn floats<const N: usize>(words: &mut std::str::SplitAsciiWhitespace, or: [f32; N]) -> (usize, [f32; N]) {
    let (mut out, mut n) = (or, 0);
    for (slot, w) in out.iter_mut().zip(words) {
        *slot = w.parse().unwrap_or(f32::NAN);
        n += 1;
    }
    (n, out)
}

fn lines(text: &str) -> impl Iterator<Item = std::borrow::Cow<'_, str>> {
    let mut it = text.lines();
    std::iter::from_fn(move || {
        let first = it.next()?;
        if !first.ends_with('\\') {
            return Some(std::borrow::Cow::Borrowed(first));
        }
        let mut whole = first.trim_end_matches('\\').to_string();
        for next in it.by_ref() {
            whole.push(' ');
            whole.push_str(next.trim_end_matches('\\'));
            if !next.ends_with('\\') {
                break;
            }
        }
        Some(std::borrow::Cow::Owned(whole))
    })
}

pub(crate) fn read(bytes: &[u8], side: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Figure, String> {
    if bytes.iter().take(2048).any(|b| *b == 0) {
        return Err("This is not an OBJ file that can be read.".into());
    }
    let text = String::from_utf8_lossy(bytes);
    let mut figure = Figure::empty("");
    let (mut at, mut uv, mut normal): (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<[f32; 3]>) = Default::default();
    let mut tint: Vec<[f32; 3]> = Vec::new();
    let mut parts: Vec<Part> = Vec::new();
    let mut index_of: HashMap<(String, Option<usize>), usize> = HashMap::new();
    let (mut object, mut group, mut material, mut bad) = (String::new(), String::new(), None, 0usize);
    let mut now: Option<usize> = None;
    let mut face: Vec<Corner> = Vec::new();
    for line in lines(&text) {
        let line = line.trim();
        let mut words = line.split_ascii_whitespace();
        let Some(head) = words.next() else { continue };
        let rest = line[head.len()..].trim();
        match head {
            "v" => {
                let (n, v) = floats::<7>(&mut words, [0.0; 7]);
                at.push([v[0], v[1], v[2]]);
                if n >= 6 {
                    tint.resize(at.len() - 1, [1.0; 3]);
                    tint.push([v[3], v[4], v[5]]);
                }
                if at.len() > MAX_POINTS {
                    return Err("This file is too large to open.".into());
                }
            }
            "vt" => {
                let (_, v) = floats::<2>(&mut words, [0.0; 2]);
                uv.push([v[0], 1.0 - v[1]]);
            }
            "vn" => normal.push(floats::<3>(&mut words, [0.0; 3]).1),
            "o" => {
                object = rest.chars().take(200).collect();
                now = None;
            }
            "g" => {
                group = rest.chars().take(200).collect();
                now = None;
            }
            "usemtl" => {
                material = Some(match figure.materials.iter().position(|m| m.name == rest) {
                    Some(i) => i,
                    None => {
                        figure.materials.push(FigMaterial::plain(rest));
                        figure.materials.len() - 1
                    }
                });
                now = None;
            }
            "mtllib" => match neighbour(rest).map(|n| (side(&n), n)) {
                Some((Some(b), _)) => mtl(&String::from_utf8_lossy(&b), side, &mut figure),
                Some((None, n)) => figure.note(format!("\"{n}\" is missing, so the colours and pictures are not loaded.")),
                None => figure.note("The material file points outside its own folder and was not read."),
            },
            "f" => {
                face.clear();
                let mut ok = true;
                for w in words {
                    let mut ids = w.split('/');
                    let mut pick = |len: usize| -> Option<i32> {
                        let t = ids.next().filter(|t| !t.is_empty())?;
                        let i: i64 = t.parse().ok()?;
                        let i = if i < 0 { len as i64 + i } else { i - 1 };
                        (i >= 0 && i < len as i64).then_some(i as i32)
                    };
                    let (p, t, n) = (pick(at.len()), pick(uv.len()), pick(normal.len()));
                    match p {
                        Some(p) => face.push([p, t.unwrap_or(-1), n.unwrap_or(-1)]),
                        None => ok = false,
                    }
                }
                if !ok || face.len() < 3 {
                    bad += 1;
                    continue;
                }
                let k = match now {
                    Some(k) => k,
                    None => {
                        let mut name = if object.is_empty() { group.clone() } else { object.clone() };
                        if index_of.len() >= MAX_MESHES {
                            name = String::new();
                        }
                        let k = *index_of.entry((name.clone(), material)).or_insert_with(|| {
                            parts.push(Part { object: name, material, ..Part::default() });
                            parts.len() - 1
                        });
                        now = Some(k);
                        k
                    }
                };
                let part = &mut parts[k];
                let ids: Vec<u32> = face
                    .iter()
                    .map(|c| {
                        *part.seen.entry(*c).or_insert_with(|| {
                            part.corners.push(*c);
                            part.corners.len() as u32 - 1
                        })
                    })
                    .collect();
                let points: Vec<Vec3> = face.iter().map(|c| Vec3::from(at[c[0] as usize])).collect();
                part.faces.extend(split_face(&points).into_iter().map(|t| t.map(|i| ids[i])));
            }
            _ => {}
        }
    }
    if at.is_empty() || parts.is_empty() {
        return Err("There is no surface in this OBJ file, so there is no character to open.".into());
    }
    if bad > 0 {
        figure.note(format!("{} damaged and left out.", crate::health::many(bad, "face in the file was", "faces in the file were")));
    }
    let single = parts.len() == 1;
    for (i, p) in parts.into_iter().enumerate() {
        let label = p.material.map(|m| figure.materials[m].name.clone()).unwrap_or_default();
        let name = match (p.object.is_empty(), label.is_empty()) {
            (false, _) => p.object.clone(),
            (true, false) => label,
            _ if single => "Model".into(),
            _ => format!("Part {}", i + 1),
        };
        let has_uv = p.corners.iter().any(|c| c[1] >= 0);
        let has_normal = p.corners.iter().all(|c| c[2] >= 0);
        let mut m = FigMesh {
            name,
            node: p.object,
            source: i,
            material: p.material,
            positions: p.corners.iter().map(|c| at[c[0] as usize]).collect(),
            uvs: if has_uv { p.corners.iter().map(|c| uv.get(c[1] as usize).copied().unwrap_or([0.0; 2])).collect() } else { Vec::new() },
            normals: if has_normal { p.corners.iter().map(|c| Vec3::from(normal[c[2] as usize]).normalize_or(Vec3::Y).to_array()).collect() } else { Vec::new() },
            triangles: p.faces,
            ..FigMesh::default()
        };
        if !tint.is_empty() {
            m.colours = p.corners.iter().map(|c| tint.get(c[0] as usize).map_or([1.0; 4], |t| [linear(t[0]), linear(t[1]), linear(t[2]), 1.0])).collect();
        }
        tidy(&mut m, &mut figure);
        figure.meshes.push(m);
    }
    crate::material::bake_transforms(&mut figure);
    Ok(figure)
}

fn linear(c: f32) -> f32 {
    let c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 1.0 };
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn split_face(p: &[Vec3]) -> Vec<[usize; 3]> {
    match p.len() {
        3 => return vec![[0, 1, 2]],
        4 if (p[0] - p[2]).length_squared() <= (p[1] - p[3]).length_squared() => return vec![[0, 1, 2], [0, 2, 3]],
        4 => return vec![[0, 1, 3], [1, 2, 3]],
        n if n > 256 => return (1..n - 1).map(|i| [0, i, i + 1]).collect(),
        _ => {}
    }
    let normal = (0..p.len()).fold(Vec3::ZERO, |s, i| s + p[i].cross(p[(i + 1) % p.len()]));
    let mut left: Vec<usize> = (0..p.len()).collect();
    let mut out = Vec::with_capacity(p.len() - 2);
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let [a, b, c] = [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
            if (p[b] - p[a]).cross(p[c] - p[b]).dot(normal) <= 0.0 {
                return false;
            }
            left.iter().all(|&q| {
                q == a || q == b || q == c || {
                    let inside = |u: usize, v: usize| (p[v] - p[u]).cross(p[q] - p[u]).dot(normal) >= 0.0;
                    !(inside(a, b) && inside(b, c) && inside(c, a))
                }
            })
        });
        let i = ear.unwrap_or(1);
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

fn mtl(text: &str, side: &dyn Fn(&str) -> Option<Vec<u8>>, figure: &mut Figure) {
    let mut now: Option<usize> = None;
    let mut pictures: HashMap<String, Option<usize>> = HashMap::new();
    for line in lines(text) {
        let line = line.trim();
        let mut words = line.split_ascii_whitespace();
        let Some(head) = words.next() else { continue };
        let rest = line[head.len()..].trim();
        let key = head.to_ascii_lowercase();
        if key == "newmtl" {
            now = Some(match figure.materials.iter().position(|m| m.name == rest) {
                Some(i) => i,
                None => {
                    figure.materials.push(FigMaterial::plain(rest));
                    figure.materials.len() - 1
                }
            });
            continue;
        }
        let Some(i) = now else { continue };
        let one = |w: &mut std::str::SplitAsciiWhitespace, or: f32| w.next().and_then(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite()).unwrap_or(or);
        match key.as_str() {
            "kd" => {
                let (_, c) = floats::<3>(&mut words, [1.0; 3]);
                let a = figure.materials[i].base[3];
                figure.materials[i].base = [linear(c[0]), linear(c[1]), linear(c[2]), a];
            }
            "ke" => figure.materials[i].emissive = floats::<3>(&mut words, [0.0; 3]).1.map(|v| if v.is_finite() { v } else { 0.0 }),
            "d" | "tr" => {
                let v = one(&mut words, 1.0).clamp(0.0, 1.0);
                let a = if key == "d" { v } else { 1.0 - v };
                figure.materials[i].base[3] = a;
                if a < 0.999 {
                    figure.materials[i].alpha = Alpha::Blend;
                }
            }
            "ns" => figure.materials[i].roughness = (2.0 / (one(&mut words, 0.0).max(0.0) + 2.0)).sqrt().sqrt().clamp(0.05, 1.0),
            "pr" => figure.materials[i].roughness = one(&mut words, 1.0).clamp(0.0, 1.0),
            "pm" => figure.materials[i].metallic = one(&mut words, 0.0).clamp(0.0, 1.0),
            "pc" => figure.materials[i].clearcoat = one(&mut words, 0.0).clamp(0.0, 1.0),
            "ni" => figure.materials[i].ior = one(&mut words, 1.5).clamp(1.0, 3.0),
            _ => {
                let slot = match key.as_str() {
                    "map_kd" => 0,
                    "map_bump" | "bump" | "norm" | "map_kn" => 1,
                    "map_pr" => 2,
                    "map_pm" => 3,
                    "map_ke" => 4,
                    "map_d" => 5,
                    _ => continue,
                };
                let Some((name, offset, scale)) = picture_name(rest) else { continue };
                let image = *pictures.entry(name.clone()).or_insert_with(|| match crate::gltf::open_uri(&name, side) {
                    Uri::Bytes(b, _) => {
                        let short = name.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
                        figure.images.push(picture(short, String::new(), b));
                        Some(figure.images.len() - 1)
                    }
                    Uri::Missing(n) => {
                        figure.note(format!("The picture \"{n}\" is missing."));
                        None
                    }
                    Uri::Refused(_) => {
                        figure.note("A picture lies outside the model's own folder and was not read.");
                        None
                    }
                });
                let Some(image) = image else { continue };
                let t = FigTexture { image, set: 0, offset, scale, rotation: 0.0, wrap: [Wrap::Repeat; 2] };
                let m = &mut figure.materials[i];
                match slot {
                    0 => {
                        m.base_texture = Some(t);
                        m.base = [1.0, 1.0, 1.0, m.base[3]];
                    }
                    1 if key == "norm" || key == "map_kn" || name.to_ascii_lowercase().contains("normal") || name.to_ascii_lowercase().contains("nrm") => m.normal_texture = Some(t),
                    1 => figure.note("A bump picture was left out. Only normal maps are shown."),
                    2 => {
                        m.roughness_texture = Some(t);
                        m.roughness = 1.0;
                    }
                    3 => {
                        m.metal_texture = Some(t);
                        m.metallic = 1.0;
                    }
                    4 => {
                        m.emissive_texture = Some(t);
                        if m.emissive == [0.0; 3] {
                            m.emissive = [1.0; 3];
                        }
                    }
                    _ => {
                        m.alpha = Alpha::Cutout;
                        if m.base_texture.is_none_or(|b| b.image != image) {
                            figure.note("The cut-out picture of a material is a separate file. It may show as solid.");
                        }
                    }
                }
            }
        }
    }
}

fn picture_name(rest: &str) -> Option<(String, [f32; 2], [f32; 2])> {
    let (mut offset, mut scale) = ([0.0f32; 2], [1.0f32; 2]);
    let mut left = rest.trim();
    while left.starts_with('-') {
        let flag = left.split_ascii_whitespace().next()?;
        left = left[flag.len()..].trim_start();
        let most = match flag {
            "-o" | "-s" | "-t" => 3,
            "-mm" => 2,
            _ => 1,
        };
        for k in 0..most {
            let Some(w) = left.split_ascii_whitespace().next() else { break };
            let value = w.parse::<f32>().ok().filter(|v| v.is_finite());
            if most > 1 && value.is_none() {
                break;
            }
            if let (Some(v), true) = (value, k < 2) {
                match flag {
                    "-o" => offset[k] = v,
                    "-s" => scale[k] = v,
                    _ => {}
                }
            }
            left = left[w.len()..].trim_start();
        }
    }
    (!left.is_empty()).then(|| (left.to_string(), [offset[0], 1.0 - scale[1] - offset[1]], scale))
}
