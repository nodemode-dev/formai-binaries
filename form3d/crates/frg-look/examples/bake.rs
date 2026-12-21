//! Bakes the form3d-looks data pack from its spec:
//! `cargo run -p frg-look --release --example bake -- <looks.json> <out folder>`.
//! Writes skin tiles, pore and fine-line sets, makeup masks and the pigment and colour tables as PNG and JSON,
//! with `catalogue.json` describing every file. Deterministic: the same spec gives the same bytes.

use std::collections::BTreeMap;
use std::path::Path;

use frg_look::eye::palette_image;
use frg_look::makeup::{preset, FaceChart, KINDS};
use frg_look::spectral::{cmf, srgb_encode, wavelength, SAMPLES};
use frg_look::{color, detail, pigment, CurvatureLut, Image, Pigment, Profile, TileParams};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Spec {
    version: String,
    tiles: BTreeMap<String, TileParams>,
    pores: BTreeMap<String, TileParams>,
    lines: BTreeMap<String, TileParams>,
    mask_size: usize,
    pigment_grid: Grid,
    lut: Lut,
    palette: [usize; 2],
}

#[derive(Deserialize)]
struct Grid {
    melanin: Vec<f32>,
    eumelanin: Vec<f32>,
    epidermis_um: Vec<f32>,
    hemoglobin: Vec<f32>,
    oxygenation: Vec<f32>,
}

#[derive(Deserialize)]
struct Lut {
    width: usize,
    height: usize,
    curvature_max: f32,
    range: f32,
}

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (n, v) in t.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *v = c;
    }
    t
}

fn png(width: usize, height: usize, channels: usize, depth16: bool, samples: &[u8]) -> Vec<u8> {
    let row = width * channels * if depth16 { 2 } else { 1 };
    let mut raw = Vec::with_capacity(height * (row + 1));
    for y in 0..height {
        raw.push(0);
        raw.extend_from_slice(&samples[y * row..(y + 1) * row]);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let n = b.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut s) = (1u32, 0u32);
    for d in &raw {
        a = (a + *d as u32) % 65_521;
        s = (s + a) % 65_521;
    }
    z.extend_from_slice(&((s << 16) | a).to_be_bytes());
    let table = crc_table();
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = 0xffff_ffffu32;
        for b in kind.iter().chain(data) {
            c = table[((c ^ *b as u32) & 0xff) as usize] ^ (c >> 8);
        }
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&(c ^ 0xffff_ffff).to_be_bytes());
    };
    let colour = match channels {
        1 => 0u8,
        2 => 4,
        3 => 2,
        _ => 6,
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[if depth16 { 16 } else { 8 }, colour, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn png8(img: &Image) -> Vec<u8> {
    png(img.width, img.height, img.channels, false, &img.to_u8())
}

fn png16(img: &Image) -> Vec<u8> {
    let bytes: Vec<u8> = img.to_u16().iter().flat_map(|v| v.to_be_bytes()).collect();
    png(img.width, img.height, img.channels, true, &bytes)
}

fn encoded(img: &Image) -> Image {
    let mut out = img.clone();
    for v in &mut out.data {
        *v = srgb_encode(*v);
    }
    out
}

fn write(out: &Path, name: &str, bytes: &[u8], catalogue: &mut BTreeMap<String, Value>, about: Value) -> std::io::Result<()> {
    let path = out.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, bytes)?;
    catalogue.insert(name.to_string(), about);
    Ok(())
}

fn round(v: f32) -> f64 {
    (v as f64 * 1e6).round() / 1e6
}

fn val<T: serde::Serialize>(t: &T) -> Value {
    serde_json::to_string(t).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("usage: bake <looks.json> <out folder>".into());
    }
    let spec: Spec = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let out = Path::new(&args[2]);
    std::fs::create_dir_all(out)?;
    let mut cat = BTreeMap::new();

    for (name, p) in &spec.tiles {
        let t = detail::tile(p);
        let (lo, hi) = t.height.min_max(0);
        let mut h = t.height.clone();
        for v in &mut h.data {
            *v = (*v - lo) / (hi - lo).max(1e-9);
        }
        let about = |what: &str| json!({ "kind": "skin tile", "map": what, "tile_mm": val(&p.tile_mm), "texel_mm": val(&t.texel_mm), "params": val(p) });
        write(out, &format!("tiles/{name}/height.png"), &png16(&h), &mut cat, json!({ "kind": "skin tile", "map": "height", "encoding": "16-bit grey, 0 is the lowest and 1 the highest point", "height_mm": [round(lo), round(hi)], "tile_mm": val(&p.tile_mm), "texel_mm": val(&t.texel_mm), "params": val(p) }))?;
        write(out, &format!("tiles/{name}/normal.png"), &png8(&t.normal), &mut cat, about("tangent-space normal, x right, y up, encoded (n + 1) / 2"))?;
        write(out, &format!("tiles/{name}/cavity.png"), &png8(&t.cavity), &mut cat, about("cavity, 1 open skin, 0 deep"))?;
        write(out, &format!("tiles/{name}/roughness.png"), &png8(&t.roughness), &mut cat, about("roughness modulation, 0.5 unchanged"))?;
    }
    for (name, p) in &spec.pores {
        write(out, &format!("pores/{name}.png"), &png8(&detail::pore_set(p)), &mut cat, json!({ "kind": "pore set", "encoding": "8-bit grey pit depth, 0 to 1", "tile_mm": val(&p.tile_mm), "params": val(p) }))?;
    }
    for (name, p) in &spec.lines {
        write(out, &format!("lines/{name}.png"), &png8(&detail::line_set(p)), &mut cat, json!({ "kind": "fine-line set", "encoding": "8-bit grey furrow depth, 0 to 1", "tile_mm": val(&p.tile_mm), "params": val(p) }))?;
    }

    let chart = FaceChart::default();
    for kind in KINDS {
        let recipe = preset(kind, &chart);
        write(out, &format!("masks/{}.png", kind.name()), &png8(&recipe.render(spec.mask_size)), &mut cat, json!({ "kind": "makeup mask", "product": kind.name(), "encoding": "8-bit grey coverage over the face chart, x -1.2 to 1.2 left to right, y 0.65 to -1.75 top to bottom", "recipe": val(&recipe) }))?;
    }

    let g = &spec.pigment_grid;
    let mut entries = Vec::new();
    for m in &g.melanin {
        for e in &g.eumelanin {
            for d in &g.epidermis_um {
                for h in &g.hemoglobin {
                    for o in &g.oxygenation {
                        let p = Pigment { melanin: *m, eumelanin: *e, epidermis_um: *d, hemoglobin: *h, oxygenation: *o };
                        let c = color(&p);
                        entries.push(json!([round(*m), round(*e), round(*d), round(*h), round(*o), c.linear_srgb.map(round), c.acescg.map(round)]));
                    }
                }
            }
        }
    }
    let table = json!({
        "about": "frg-look's pigment model under the equal-energy illuminant: each entry is melanin, eumelanin share, epidermis um, hemoglobin, oxygenation, then linear sRGB and ACEScg",
        "axes": { "melanin": val(&g.melanin), "eumelanin": val(&g.eumelanin), "epidermis_um": val(&g.epidermis_um), "hemoglobin": val(&g.hemoglobin), "oxygenation": val(&g.oxygenation) },
        "entries": entries,
    });
    write(out, "tables/pigment.json", (serde_json::to_string(&table)? + "\n").as_bytes(), &mut cat, json!({ "kind": "pigment table", "entries": g.melanin.len() * g.eumelanin.len() * g.epidermis_um.len() * g.hemoglobin.len() * g.oxygenation.len() }))?;

    let rows: Vec<Value> = (0..SAMPLES)
        .map(|i| {
            let l = wavelength(i);
            json!([l, cmf(l).map(round), round(pigment::eumelanin(l)), round(pigment::pheomelanin(l)), round(pigment::baseline(l)), round(pigment::scattering(l)), round(pigment::oxyhemoglobin(l)), round(pigment::deoxyhemoglobin(l))])
        })
        .collect();
    let spectra = json!({
        "about": "every 5 nm from 400 to 700 nm: wavelength nm, the CIE 1931 colour matching fit of Wyman, Sloan and Shirley (2013), eumelanin, pheomelanin and baseline absorption mm^-1 and epidermal reduced scattering mm^-1 (the published laws of Donner and Jensen 2006), and oxy- and deoxyhemoglobin molar extinction cm^-1 M^-1 from frg-look's own analytic band model (not measured data)",
        "columns": ["nm", "cmf_xyz", "eumelanin", "pheomelanin", "baseline", "scattering", "oxyhemoglobin", "deoxyhemoglobin"],
        "rows": rows,
    });
    write(out, "tables/spectra.json", (serde_json::to_string(&spectra)? + "\n").as_bytes(), &mut cat, json!({ "kind": "spectral table", "rows": SAMPLES }))?;

    let profile = Profile::skin(&Pigment::default());
    let lut = CurvatureLut::bake(&profile, spec.lut.width, spec.lut.height, spec.lut.curvature_max);
    let biased = lut.biased(spec.lut.range);
    let img = Image { width: lut.width, height: lut.height, channels: 3, data: biased.iter().flat_map(|c| c.iter().copied()).collect() };
    write(out, "tables/curvature-lut.png", &png16(&img), &mut cat, json!({ "kind": "curvature lookup", "encoding": "16-bit RGB, value 0.5 + delta / (2 range): the signed change from Lambert", "range": val(&spec.lut.range), "u": "cos(theta) from -1 to 1", "v": format!("curvature from 0 to {} mm^-1, top to bottom", spec.lut.curvature_max), "pigment": val(&Pigment::default()), "profile": val(&profile) }))?;

    write(out, "tables/iris-palette.png", &png8(&encoded(&palette_image(spec.palette[0], spec.palette[1]))), &mut cat, json!({ "kind": "iris palette", "encoding": "8-bit sRGB, u left to right (slate blue, sage, hazel, warm brown), brightness rising upwards" }))?;

    let catalogue = json!({ "pack": "form3d-looks", "version": spec.version, "generator": format!("frg-look {} bake example", env!("CARGO_PKG_VERSION")), "files": cat });
    std::fs::write(out.join("catalogue.json"), serde_json::to_string_pretty(&catalogue)? + "\n")?;
    println!("baked {} files into {}", cat.len() + 1, out.display());
    Ok(())
}
