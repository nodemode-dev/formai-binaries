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

const HELD: usize = 8;

/// A vertex's skin influences, at most eight, the largest first, summing to one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Row {
    joints: [u16; HELD],
    weights: [f32; HELD],
}

impl Row {
    pub(crate) fn new(list: impl Iterator<Item = (u16, f32)>) -> Row {
        let mut all: Vec<(u16, f32)> = Vec::with_capacity(2 * HELD);
        for (j, w) in list.filter(|(_, w)| *w > 0.0) {
            match all.iter_mut().find(|x| x.0 == j) {
                Some(x) => x.1 += w,
                None => all.push((j, w)),
            }
        }
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        all.truncate(HELD);
        let total: f32 = all.iter().map(|x| x.1).sum();
        let mut row = Row::default();
        for (k, (j, w)) in all.into_iter().enumerate() {
            row.joints[k] = j;
            row.weights[k] = w / total;
        }
        row
    }

    fn list(&self) -> impl Iterator<Item = (u16, f32)> + '_ {
        self.joints.iter().copied().zip(self.weights)
    }

    /// The four largest, as one skin set holds them. The fifth's weight is taken off each first, so a joint that
    /// drops out of the four from one vertex to the next fades out and leaves no step.
    pub(crate) fn four(&self) -> ([u16; 4], [f32; 4]) {
        let kept: [f32; 4] = std::array::from_fn(|k| (self.weights[k] - self.weights[4]).max(0.0));
        let total: f32 = kept.iter().sum();
        if total <= 1e-6 {
            return ([self.joints[0], 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
        }
        (std::array::from_fn(|k| if kept[k] > 0.0 { self.joints[k] } else { 0 }), kept.map(|w| w / total))
    }
}

fn edges(sizes: &[u32], corners: &[u32]) -> (Vec<[u32; 2]>, Vec<u32>) {
    let mut ends = Vec::with_capacity(corners.len());
    for face in sizes.iter().scan(0, |at, n| { let from = *at; *at += *n as usize; corners.get(from..*at) }) {
        ends.extend(face.iter().enumerate().map(|(k, a)| { let b = face[(k + 1) % face.len()]; ((*a).min(b), (*a).max(b)) }));
    }
    let mut start = vec![0u32; corners.iter().max().map_or(0, |v| *v as usize + 1) + 1];
    ends.iter().for_each(|e| start[e.0 as usize + 1] += 1);
    (1..start.len()).for_each(|v| start[v] += start[v - 1]);
    let mut next = start.clone();
    let mut held = vec![(0u32, 0u32); ends.len()];
    for (corner, (low, high)) in ends.into_iter().enumerate() {
        held[next[low as usize] as usize] = (high, corner as u32);
        next[low as usize] += 1;
    }
    let mut edges: Vec<[u32; 2]> = Vec::with_capacity(held.len() / 2 + 1);
    let mut of = vec![0u32; corners.len()];
    for low in 0..start.len() - 1 {
        let about = &mut held[start[low] as usize..start[low + 1] as usize];
        about.sort_unstable();
        for (k, (high, corner)) in about.iter().enumerate() {
            if k == 0 || about[k - 1].0 != *high {
                edges.push([low as u32, *high]);
            }
            of[*corner as usize] = edges.len() as u32 - 1;
        }
    }
    (edges, of)
}

/// How many vertices a refinement has, counted without making it: none past the machine's range.
pub(crate) fn refined_vertices(part: &Part, levels: u32) -> Option<usize> {
    let (mut vertices, mut edges, mut faces, mut corners) = (part.positions.len(), edges(&part.sizes, &part.corners).0.len(), part.sizes.len(), part.corners.len());
    for _ in 0..levels {
        vertices = vertices.checked_add(edges)?.checked_add(faces)?;
        edges = edges.checked_mul(2)?.checked_add(corners)?;
        faces = corners;
        corners = corners.checked_mul(4)?;
    }
    Some(vertices)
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

    /// `spread` for skin influences.
    pub(crate) fn spread_rows(&self, cage: &[Row]) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::with_capacity(self.vertices);
        out.extend_from_slice(cage);
        for step in &self.steps {
            for [a, b] in &step.edges {
                let (a, b) = (out[*a as usize], out[*b as usize]);
                out.push(if a == b { a } else { Row::new(a.list().chain(b.list())) });
            }
            let mut at = 0;
            for n in &step.sizes {
                let face = &step.corners[at..at + *n as usize];
                let first = out[face[0] as usize];
                let same = face.iter().all(|c| out[*c as usize] == first);
                out.push(if same { first } else { Row::new(face.iter().flat_map(|c| out[*c as usize].list())) });
                at += face.len();
            }
        }
        out
    }
}
