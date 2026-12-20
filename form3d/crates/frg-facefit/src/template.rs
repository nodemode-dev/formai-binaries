use std::ops::Range;
use std::sync::OnceLock;

static BIN: &[u8] = include_bytes!("../assets/ict_face.bin");

pub type SparseShape = Vec<(u32, [f32; 3])>;

pub struct Template {
    pub verts: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
    pub parts: Vec<(String, Range<u32>)>,
    pub landmarks: Vec<(String, u32)>,
    pub shapes: Vec<(String, SparseShape)>,
    pub mirror: Vec<u32>,
    pub points: Vec<(String, [f32; 3])>,
}

struct Reader<'a> {
    b: &'a [u8],
    o: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        let s = &self.b[self.o..self.o + n];
        self.o += n;
        s
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take(2).try_into().unwrap())
    }
    fn i16(&mut self) -> i16 {
        i16::from_le_bytes(self.take(2).try_into().unwrap())
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn name(&mut self) -> String {
        let n = self.u8() as usize;
        String::from_utf8_lossy(self.take(n)).into_owned()
    }
    fn vec3(&mut self) -> [f32; 3] {
        [self.f32(), self.f32(), self.f32()]
    }
}

fn parse(b: &[u8]) -> Template {
    let mut r = Reader { b, o: 0 };
    assert_eq!(r.take(4), b"ICTF");
    assert_eq!(r.u32(), 1);
    let nv = r.u32() as usize;
    let nt = r.u32() as usize;
    let np = r.u32() as usize;
    let nl = r.u32() as usize;
    let npt = r.u32() as usize;
    let ns = r.u32() as usize;
    let verts = (0..nv).map(|_| r.vec3()).collect();
    let tris = (0..nt)
        .map(|_| [r.u16() as u32, r.u16() as u32, r.u16() as u32])
        .collect();
    let mirror = (0..nv).map(|_| r.u32()).collect();
    let parts = (0..np)
        .map(|_| {
            let n = r.name();
            let a = r.u32();
            let e = r.u32();
            (n, a..e)
        })
        .collect();
    let landmarks = (0..nl)
        .map(|_| {
            let n = r.name();
            (n, r.u32())
        })
        .collect();
    let points = (0..npt)
        .map(|_| {
            let n = r.name();
            (n, r.vec3())
        })
        .collect();
    let shapes = (0..ns)
        .map(|_| {
            let n = r.name();
            let count = r.u32() as usize;
            let scale = r.f32();
            let idx: Vec<u32> = (0..count).map(|_| r.u16() as u32).collect();
            let d = idx
                .into_iter()
                .map(|i| {
                    let q = [r.i16(), r.i16(), r.i16()];
                    (i, [q[0] as f32 * scale, q[1] as f32 * scale, q[2] as f32 * scale])
                })
                .collect();
            (n, d)
        })
        .collect();
    Template { verts, tris, parts, landmarks, shapes, mirror, points }
}

pub fn template() -> &'static Template {
    static T: OnceLock<Template> = OnceLock::new();
    T.get_or_init(|| parse(BIN))
}

impl Template {
    pub fn part(&self, name: &str) -> Option<Range<u32>> {
        self.parts.iter().find(|p| p.0 == name).map(|p| p.1.clone())
    }

    pub fn landmark_index(&self, name: &str) -> Option<u32> {
        self.landmarks.iter().find(|l| l.0 == name).map(|l| l.1)
    }

    pub fn landmark(&self, name: &str) -> Option<[f32; 3]> {
        if let Some(i) = self.landmark_index(name) {
            return Some(self.verts[i as usize]);
        }
        self.points.iter().find(|p| p.0 == name).map(|p| p.1)
    }

    pub fn shape(&self, name: &str) -> Option<&[(u32, [f32; 3])]> {
        self.shapes.iter().find(|s| s.0 == name).map(|s| s.1.as_slice())
    }

    pub fn shape_dense(&self, name: &str) -> Option<Vec<[f32; 3]>> {
        let s = self.shape(name)?;
        let mut d = vec![[0.0; 3]; self.verts.len()];
        for (i, v) in s {
            d[*i as usize] = *v;
        }
        Some(d)
    }

    pub fn part_of(&self, v: u32) -> Option<&str> {
        self.parts.iter().find(|p| p.1.contains(&v)).map(|p| p.0.as_str())
    }
}
