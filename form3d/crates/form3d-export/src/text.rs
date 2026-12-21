use std::fmt::Write as _;

use frg_body::{SliderTable, SliderValues};
use frg_measure::Reading;

/// A posed surface for OBJ: positions and normals in metres in world space (an evaluated body's `render_mesh`, a
/// placed part), texture coordinates when it has them, triangles, and the material name its faces use.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ObjMesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material: Option<String>,
}

fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_whitespace() || c.is_control() { '_' } else { c }).collect();
    if s.is_empty() {
        "part".into()
    } else {
        s
    }
}

fn num(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// A Wavefront OBJ of posed surfaces: one object per mesh with `v`, `vn` and `vt` lines and triangles with
/// one-based indices that count on across meshes, `usemtl` where a mesh names a material and `mtllib` when one is
/// given. Lines end in a line feed; floats keep six decimals (a micrometre in metres).
pub fn obj(meshes: &[ObjMesh], mtllib: Option<&str>) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(out, "# form3d form3d-export, metres, Y up");
    if let Some(lib) = mtllib {
        let _ = writeln!(out, "mtllib {}", clean(lib));
    }
    let (mut base_v, mut base_n, mut base_t) = (1usize, 1usize, 1usize);
    for m in meshes {
        let n = m.positions.len();
        if m.indices.len() % 3 != 0 || m.indices.iter().any(|i| *i as usize >= n) {
            return Err(format!("mesh {}: its indices are not whole triangles within its vertices", m.name));
        }
        let has_n = m.normals.len() == n && n > 0;
        let has_t = m.uvs.len() == n && n > 0;
        let _ = writeln!(out, "o {}", clean(&m.name));
        for p in &m.positions {
            let _ = writeln!(out, "v {:.6} {:.6} {:.6}", num(p[0]), num(p[1]), num(p[2]));
        }
        if has_t {
            for t in &m.uvs {
                let _ = writeln!(out, "vt {:.6} {:.6}", num(t[0]), num(t[1]));
            }
        }
        if has_n {
            for v in &m.normals {
                let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", num(v[0]), num(v[1]), num(v[2]));
            }
        }
        if let Some(mat) = &m.material {
            let _ = writeln!(out, "usemtl {}", clean(mat));
        }
        for t in m.indices.as_chunks::<3>().0 {
            out.push('f');
            for i in t {
                let i = *i as usize;
                let (v, vt, vn) = (base_v + i, base_t + i, base_n + i);
                let _ = match (has_t, has_n) {
                    (true, true) => write!(out, " {v}/{vt}/{vn}"),
                    (true, false) => write!(out, " {v}/{vt}"),
                    (false, true) => write!(out, " {v}//{vn}"),
                    (false, false) => write!(out, " {v}"),
                };
            }
            out.push('\n');
        }
        base_v += n;
        if has_t {
            base_t += n;
        }
        if has_n {
            base_n += n;
        }
    }
    Ok(out)
}

/// A material library for `obj`: one plain material per name, its linear base colour and roughness as the diffuse
/// colour and a Phong exponent.
pub fn mtl(materials: &[(String, [f32; 3], f32)]) -> String {
    let mut out = String::from("# form3d form3d-export\n");
    for (name, c, rough) in materials {
        let r = num(*rough).clamp(0.0, 1.0);
        let shininess = (2.0 / (r * r * r * r).max(1e-4) - 2.0).clamp(0.0, 1000.0);
        let _ = writeln!(out, "newmtl {}\nKd {:.6} {:.6} {:.6}\nKs 0.040000 0.040000 0.040000\nNs {:.3}\nd 1.0\nillum 2", clean(name), num(c[0]), num(c[1]), num(c[2]), shininess);
    }
    out
}

fn field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn number(v: Option<f32>) -> String {
    match v {
        Some(v) if v.is_finite() => format!("{v:.4}"),
        _ => String::new(),
    }
}

/// Measurements and sliders as CSV (RFC 4180, CRLF line ends, a header row): a `measurement` row per tape with its
/// label, group, the pinned target (empty when not pinned), the fitted value and the residual in centimetres; a
/// `slider` row per slider with its group, unit, minimum, maximum, default and value, in the units the user sees.
pub fn csv(readings: &[Reading], pins: &[(String, f32, f32, f32)], sliders: Option<(&SliderTable, &SliderValues)>) -> String {
    let mut rows = vec![["section", "id", "label", "group", "unit", "target", "fitted", "residual", "min", "max", "default", "value"].map(String::from).to_vec()];
    for r in readings {
        let pin = pins.iter().find(|p| p.0 == r.name);
        rows.push(vec![
            "measurement".into(),
            r.name.clone(),
            r.label.clone(),
            r.group.name().into(),
            "cm".into(),
            number(pin.map(|p| p.1)),
            number(Some(r.cm)),
            number(pin.map(|p| p.3)),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ]);
    }
    for (name, target, fitted, residual) in pins.iter().filter(|p| !readings.iter().any(|r| r.name == p.0)) {
        rows.push(vec!["measurement".into(), name.clone(), name.clone(), String::new(), "cm".into(), number(Some(*target)), number(Some(*fitted)), number(Some(*residual)), String::new(), String::new(), String::new(), String::new()]);
    }
    if let Some((table, values)) = sliders {
        for s in &table.sliders {
            let v = s.clamp(values.values.get(&s.id).copied().unwrap_or(s.default));
            rows.push(vec![
                "slider".into(),
                s.id.clone(),
                s.name.clone(),
                s.group.clone(),
                s.unit.clone(),
                String::new(),
                String::new(),
                String::new(),
                number(Some(s.to_display(s.min))),
                number(Some(s.to_display(s.max))),
                number(Some(s.to_display(s.default))),
                number(Some(s.to_display(v))),
            ]);
            if s.sides {
                for side in ["left", "right"] {
                    if let Some(sv) = values.values.get(&format!("{}.{side}", s.id)) {
                        rows.push(vec!["slider".into(), format!("{}.{side}", s.id), format!("{} ({side})", s.name), s.group.clone(), s.unit.clone(), String::new(), String::new(), String::new(), number(Some(s.to_display(s.min))), number(Some(s.to_display(s.max))), number(Some(s.to_display(s.default))), number(Some(s.to_display(s.clamp(*sv))))]);
                    }
                }
            }
        }
    }
    let mut out = String::new();
    for row in rows {
        out.push_str(&row.iter().map(|f| field(f)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}
