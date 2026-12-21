use crate::pack::Part;

/// A quad refinement of a part's cage: `levels` linear steps, numbered as the F3BASE format numbers them, so the
/// vertices of every level are the first vertices of the next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Refined {
    pub vertices: usize,
    /// Four corners per quad; the quads of one cage face are consecutive, in cage face order.
    pub quads: Vec<[u32; 4]>,
    /// The cage face of each quad.
    pub faces: Vec<u32>,
    pub(crate) steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Step {
    before: usize,
    edges: Vec<[u32; 2]>,
    sizes: Vec<u32>,
    corners: Vec<u32>,
}

fn edges(sizes: &[u32], corners: &[u32]) -> (Vec<[u32; 2]>, Vec<u32>) {
    let mut keys = Vec::with_capacity(corners.len());
    let mut at = 0;
    for n in sizes {
        let face = &corners[at..at + *n as usize];
        for (k, a) in face.iter().enumerate() {
            let b = face[(k + 1) % face.len()];
            keys.push((((*a).min(b) as u64) << 32 | (*a).max(b) as u64, (at + k) as u32));
        }
        at += face.len();
    }
    keys.sort_unstable();
    let mut edges: Vec<[u32; 2]> = Vec::with_capacity(keys.len() / 2 + 1);
    let mut of = vec![0u32; corners.len()];
    let mut last = None;
    for (key, corner) in keys {
        if last != Some(key) {
            edges.push([(key >> 32) as u32, key as u32]);
            last = Some(key);
        }
        of[corner as usize] = edges.len() as u32 - 1;
    }
    (edges, of)
}

impl Refined {
    /// Refines a part `levels` times; `levels` may be anything, not only the levels the part has detail for.
    pub fn new(part: &Part, levels: u32) -> Refined {
        let mut out = Refined { vertices: part.positions.len(), ..Default::default() };
        let mut sizes: Vec<u32> = part.sizes.clone();
        let mut corners = part.corners.clone();
        out.faces = (0..sizes.len() as u32).collect();
        for _ in 0..levels {
            let (edges, of) = edges(&sizes, &corners);
            let first_face = out.vertices + edges.len();
            let mut next = Vec::with_capacity(corners.len() * 4);
            let mut faces = Vec::with_capacity(corners.len());
            let mut at = 0;
            for (f, n) in sizes.iter().enumerate() {
                let n = *n as usize;
                for k in 0..n {
                    let mid = |c: usize| (out.vertices + of[at + c] as usize) as u32;
                    next.extend([corners[at + k], mid(k), (first_face + f) as u32, mid((k + n - 1) % n)]);
                    faces.push(out.faces[f]);
                }
                at += n;
            }
            let step = Step { before: out.vertices, edges, sizes, corners };
            out.vertices = first_face + step.sizes.len();
            sizes = vec![4; faces.len()];
            corners = next;
            out.faces = faces;
            out.steps.push(step);
        }
        out.quads = corners.as_chunks::<4>().0.to_vec();
        if levels == 0 {
            out.quads.clear();
        }
        out
    }

    /// Carries a value per cage vertex to every refined vertex: the mean of each edge's ends and of each face's
    /// corners, step by step.
    pub fn spread<const N: usize>(&self, cage: &[[f32; N]]) -> Vec<[f64; N]> {
        let mut out: Vec<[f64; N]> = Vec::with_capacity(self.vertices);
        out.extend(cage.iter().map(|v| v.map(f64::from)));
        for step in &self.steps {
            out.truncate(step.before);
            for [a, b] in &step.edges {
                let (a, b) = (out[*a as usize], out[*b as usize]);
                out.push(std::array::from_fn(|k| (a[k] + b[k]) * 0.5));
            }
            let mut at = 0;
            for n in &step.sizes {
                let face = &step.corners[at..at + *n as usize];
                let mut sum = [0.0f64; N];
                for c in face {
                    for (s, v) in sum.iter_mut().zip(out[*c as usize]) {
                        *s += v;
                    }
                }
                out.push(sum.map(|s| s / f64::from(*n)));
                at += face.len();
            }
        }
        out
    }
}
