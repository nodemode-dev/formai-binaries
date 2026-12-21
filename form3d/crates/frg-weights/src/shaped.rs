use frg_core::{Mesh, SkinSet};

use crate::infl::{read, sort_desc, Infl};

pub const MAGIC: &[u8; 8] = b"F3SHAPEW";
pub const FORMAT: u16 = 1;
pub const MAX_INFLUENCES: usize = 12;

/// One influence of a shape-dependent weight set: its weight is `base` plus the dot product of `slopes` with the
/// body's global coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeInfluence {
    pub joint: u16,
    pub base: f32,
    pub slopes: Vec<f32>,
}

/// Skin weights that depend on the body's shape: per vertex, up to twelve influences, each a linear function of a
/// small set of named global body coordinates (slider values, macro values, identity components). Evaluating at a
/// shape drops weights below `floor`, keeps the strongest `limit`, sorts them strongest first and normalises them.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeWeights {
    pub coordinates: Vec<String>,
    pub floor: f32,
    pub limit: usize,
    pub vertices: Vec<Vec<ShapeInfluence>>,
}

/// How a shape-dependent set is fitted: `ridge` pulls the slopes toward zero (relative to the examples' spread),
/// `floor` drops influences that never reach it in any example, `limit` keeps the strongest that many per vertex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitOptions {
    pub ridge: f32,
    pub floor: f32,
    pub limit: usize,
}

impl Default for FitOptions {
    fn default() -> Self {
        FitOptions { ridge: 1e-3, floor: 0.005, limit: MAX_INFLUENCES }
    }
}

/// How well a fitted set reproduces its examples: the mean and the largest absolute weight difference over every
/// vertex, joint and example.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FitReport {
    pub mean: f32,
    pub max: f32,
}

fn cholesky(a: &mut [f64], n: usize) -> Result<(), String> {
    for j in 0..n {
        let mut d = a[j * n + j];
        for k in 0..j {
            d -= a[j * n + k] * a[j * n + k];
        }
        if d <= 0.0 {
            return Err("the shape examples do not span their coordinates; add examples or raise the ridge".into());
        }
        let d = d.sqrt();
        a[j * n + j] = d;
        for i in j + 1..n {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= a[i * n + k] * a[j * n + k];
            }
            a[i * n + j] = s / d;
        }
    }
    Ok(())
}

fn solve(l: &[f64], n: usize, b: &mut [f64]) {
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i * n + k] * b[k];
        }
        b[i] = s / l[i * n + i];
    }
    for i in (0..n).rev() {
        let mut s = b[i];
        for k in i + 1..n {
            s -= l[k * n + i] * b[k];
        }
        b[i] = s / l[i * n + i];
    }
}

impl ShapeWeights {
    /// One vertex's influences at a shape. When no influence reaches the floor, the vertex goes wholly to the
    /// influence with the largest weight at this shape (since 0.15.0; before, the largest base weight).
    pub fn vertex(&self, v: usize, g: &[f32]) -> Infl {
        self.vertex_or(v, g, None)
    }

    fn vertex_or(&self, v: usize, g: &[f32], fallback: Option<u16>) -> Infl {
        let Some(list) = self.vertices.get(v) else { return fallback.map(|j| vec![(j, 1.0)]).unwrap_or_default() };
        let all: Infl = list.iter().map(|i| (i.joint, i.base + i.slopes.iter().zip(g).map(|(s, x)| s * x).sum::<f32>())).collect();
        let mut out: Infl = all.iter().copied().filter(|(_, w)| w.is_finite() && *w >= self.floor).collect();
        sort_desc(&mut out);
        out.truncate(self.limit.clamp(1, MAX_INFLUENCES));
        let total: f32 = out.iter().map(|e| e.1).sum();
        if total > 0.0 {
            out.iter_mut().for_each(|e| e.1 /= total);
        } else if let Some(j) = fallback {
            out = vec![(j, 1.0)];
        } else if let Some(best) = all.iter().filter(|e| e.1.is_finite()).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))) {
            out = vec![(best.0, 1.0)];
        }
        out
    }

    /// Every vertex's influences at a shape, `g` in the order of `coordinates` (missing values read as zero; see
    /// `evaluate_checked` for the strict form).
    pub fn evaluate(&self, g: &[f32]) -> Vec<Infl> {
        (0..self.vertices.len()).map(|v| self.vertex(v, g)).collect()
    }

    /// Refuses a coordinate vector that is not one finite value per coordinate.
    pub fn check_coordinates(&self, g: &[f32]) -> Result<(), String> {
        if g.len() != self.coordinates.len() {
            return Err(format!("the weight set takes {} body coordinates, not {}", self.coordinates.len(), g.len()));
        }
        if let Some(k) = g.iter().position(|x| !x.is_finite()) {
            return Err(format!("body coordinate {} ({}) is not a finite number", k, self.coordinates[k]));
        }
        Ok(())
    }

    /// `evaluate` with `check_coordinates` first and, when given, a fallback skin (one list per vertex, strongest
    /// first, such as the base's own weights): a vertex where no influence reaches the floor goes wholly to its
    /// fallback skin's first joint.
    pub fn evaluate_checked(&self, g: &[f32], fallback: Option<&[Infl]>) -> Result<Vec<Infl>, String> {
        self.check_coordinates(g)?;
        if let Some(f) = fallback {
            if f.len() != self.vertices.len() {
                return Err(format!("the fallback skin has {} vertices and the weight set {}", f.len(), self.vertices.len()));
            }
        }
        Ok((0..self.vertices.len()).map(|v| self.vertex_or(v, g, fallback.and_then(|f| f[v].first().map(|e| e.0)))).collect())
    }

    /// The coordinate vector for named values; names it does not know are refused.
    pub fn coordinates_of(&self, values: &[(&str, f32)]) -> Result<Vec<f32>, String> {
        let mut g = vec![0.0; self.coordinates.len()];
        for (name, x) in values {
            let k = self.coordinates.iter().position(|c| c == name).ok_or_else(|| format!("the weight set has no coordinate {name}"))?;
            g[k] = *x;
        }
        Ok(g)
    }

    /// Writes the weights at a shape into a mesh's skin sets (as many four-wide sets as the limit needs).
    pub fn apply(&self, mesh: &mut Mesh, g: &[f32]) -> Result<(), String> {
        let n = mesh.positions.len();
        if n != self.vertices.len() {
            return Err(format!("the weight set has {} vertices and the mesh {n}", self.vertices.len()));
        }
        self.check_coordinates(g)?;
        let sets = self.limit.clamp(1, MAX_INFLUENCES).div_ceil(4);
        let mut skin: Vec<SkinSet> = (0..sets).map(|_| SkinSet { joints: vec![[0; 4]; n], weights: vec![[0.0; 4]; n] }).collect();
        for v in 0..n {
            for (slot, (j, w)) in self.vertex(v, g).into_iter().enumerate() {
                skin[slot / 4].joints[v][slot % 4] = j;
                skin[slot / 4].weights[v][slot % 4] = w;
            }
        }
        mesh.skin = skin;
        Ok(())
    }

    /// Fits a shape-dependent set to examples: each example is a body's coordinates and its weights per vertex (for
    /// instance auto weights computed on that shaped body). Per vertex and joint, the weight is fitted as an affine
    /// function of the coordinates by ridge-regularised least squares; the normal matrix is the same for every
    /// vertex and joint, so it is factored once. Influences below `floor` in every example are left out, and the
    /// strongest `limit` per vertex (by their largest example weight) are kept.
    pub fn fit(coordinates: Vec<String>, examples: &[(Vec<f32>, Vec<Infl>)], options: &FitOptions) -> Result<ShapeWeights, String> {
        let k = coordinates.len();
        let e = examples.len();
        if e == 0 {
            return Err("fitting shape-dependent weights needs at least one example".into());
        }
        let vertices = examples[0].1.len();
        if examples.iter().any(|x| x.0.len() != k || x.1.len() != vertices) {
            return Err("every example needs one value per coordinate and weights for every vertex".into());
        }
        let n = k + 1;
        let mean: Vec<f64> = (0..k).map(|c| examples.iter().map(|x| x.0[c] as f64).sum::<f64>() / e as f64).collect();
        let row = |x: &[f32]| -> Vec<f64> { std::iter::once(1.0).chain((0..k).map(|c| x[c] as f64 - mean[c])).collect() };
        let rows: Vec<Vec<f64>> = examples.iter().map(|x| row(&x.0)).collect();
        let mut m = vec![0.0f64; n * n];
        for r in &rows {
            for i in 0..n {
                for j in 0..n {
                    m[i * n + j] += r[i] * r[j];
                }
            }
        }
        let spread = (1..n).map(|i| m[i * n + i]).sum::<f64>() / k.max(1) as f64;
        let ridge = (options.ridge.max(0.0) as f64) * spread.max(1e-12) + 1e-12;
        for i in 1..n {
            m[i * n + i] += ridge;
        }
        cholesky(&mut m, n)?;
        let mut out = Vec::with_capacity(vertices);
        for v in 0..vertices {
            let mut joints: Vec<u16> = Vec::new();
            for x in examples {
                for (j, _) in &x.1[v] {
                    if !joints.contains(j) {
                        joints.push(*j);
                    }
                }
            }
            let mut list: Vec<(f32, ShapeInfluence)> = Vec::new();
            for j in joints {
                let ys: Vec<f64> = examples.iter().map(|x| x.1[v].iter().filter(|e| e.0 == j).map(|e| e.1 as f64).sum()).collect();
                let peak = ys.iter().cloned().fold(0.0f64, f64::max) as f32;
                if peak < options.floor {
                    continue;
                }
                let mut b = vec![0.0f64; n];
                for (r, y) in rows.iter().zip(&ys) {
                    for i in 0..n {
                        b[i] += r[i] * y;
                    }
                }
                solve(&m, n, &mut b);
                let slopes: Vec<f32> = b[1..].iter().map(|s| *s as f32).collect();
                let base = (b[0] - (0..k).map(|c| b[c + 1] * mean[c]).sum::<f64>()) as f32;
                list.push((peak, ShapeInfluence { joint: j, base, slopes }));
            }
            list.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.joint.cmp(&b.1.joint)));
            list.truncate(options.limit.clamp(1, MAX_INFLUENCES));
            out.push(list.into_iter().map(|x| x.1).collect());
        }
        Ok(ShapeWeights { coordinates, floor: options.floor, limit: options.limit.clamp(1, MAX_INFLUENCES), vertices: out })
    }

    /// Fits from example meshes (the same topology, skinned), reading each mesh's weights.
    pub fn fit_meshes(coordinates: Vec<String>, examples: &[(Vec<f32>, &Mesh)], options: &FitOptions) -> Result<ShapeWeights, String> {
        let read_all = |m: &Mesh| (0..m.positions.len()).map(|v| read(m, v)).collect::<Vec<Infl>>();
        let owned: Vec<(Vec<f32>, Vec<Infl>)> = examples.iter().map(|(g, m)| (g.clone(), read_all(m))).collect();
        ShapeWeights::fit(coordinates, &owned, options)
    }

    /// How closely the set reproduces examples, as evaluated (dropped, limited and normalised) weights.
    pub fn report(&self, examples: &[(Vec<f32>, Vec<Infl>)]) -> FitReport {
        let (mut sum, mut count, mut max) = (0.0f64, 0usize, 0.0f32);
        for (g, weights) in examples {
            for (v, want) in weights.iter().enumerate().take(self.vertices.len()) {
                let got = self.vertex(v, g);
                let mut joints: Vec<u16> = want.iter().map(|e| e.0).collect();
                joints.extend(got.iter().map(|e| e.0).filter(|j| !want.iter().any(|w| w.0 == *j)));
                for j in joints {
                    let a = want.iter().filter(|e| e.0 == j).map(|e| e.1).sum::<f32>();
                    let b = got.iter().filter(|e| e.0 == j).map(|e| e.1).sum::<f32>();
                    let d = (a - b).abs();
                    sum += d as f64;
                    count += 1;
                    max = max.max(d);
                }
            }
        }
        FitReport { mean: if count > 0 { (sum / count as f64) as f32 } else { 0.0 }, max }
    }

    /// The set as bytes: magic, format, then little-endian records (coordinate names, floor, limit, and per vertex
    /// its influence count and each influence's joint, base and slopes).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT.to_le_bytes());
        out.extend_from_slice(&(self.coordinates.len() as u32).to_le_bytes());
        for c in &self.coordinates {
            out.extend_from_slice(&(c.len() as u32).to_le_bytes());
            out.extend_from_slice(c.as_bytes());
        }
        out.extend_from_slice(&self.floor.to_le_bytes());
        out.extend_from_slice(&(self.limit as u32).to_le_bytes());
        out.extend_from_slice(&(self.vertices.len() as u32).to_le_bytes());
        for list in &self.vertices {
            out.push(list.len() as u8);
            for i in list {
                out.extend_from_slice(&i.joint.to_le_bytes());
                out.extend_from_slice(&i.base.to_le_bytes());
                for s in &i.slopes {
                    out.extend_from_slice(&s.to_le_bytes());
                }
            }
        }
        out
    }

    /// Reads a set written by `to_bytes`; every count and length is checked, a newer format is refused.
    pub fn from_bytes(bytes: &[u8]) -> Result<ShapeWeights, String> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(8)? != MAGIC {
            return Err("not a shape weight set".into());
        }
        let format = u16::from_le_bytes([r.byte()?, r.byte()?]);
        if format > FORMAT {
            return Err(format!("shape weight format {format} is newer than this build reads ({FORMAT})"));
        }
        let k = r.u32()? as usize;
        if k > 4096 {
            return Err("the shape weight set names too many coordinates".into());
        }
        let mut coordinates = Vec::with_capacity(k);
        for _ in 0..k {
            let len = r.u32()? as usize;
            coordinates.push(String::from_utf8(r.take(len)?.to_vec()).map_err(|_| "a coordinate name is not text")?);
        }
        let floor = r.f32()?;
        let limit = (r.u32()? as usize).clamp(1, MAX_INFLUENCES);
        let count = r.u32()? as usize;
        let mut vertices = Vec::with_capacity(count.min(1 << 22));
        for _ in 0..count {
            let m = r.byte()? as usize;
            if m > MAX_INFLUENCES {
                return Err("a vertex has more than twelve influences".into());
            }
            let mut list = Vec::with_capacity(m);
            for _ in 0..m {
                let joint = u16::from_le_bytes([r.byte()?, r.byte()?]);
                let base = r.f32()?;
                let slopes = (0..k).map(|_| r.f32()).collect::<Result<Vec<f32>, String>>()?;
                list.push(ShapeInfluence { joint, base, slopes });
            }
            vertices.push(list);
        }
        if r.at != bytes.len() {
            return Err("the shape weight set has bytes after its end".into());
        }
        Ok(ShapeWeights { coordinates, floor, limit, vertices })
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len()).ok_or("the shape weight set ends early")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
}
