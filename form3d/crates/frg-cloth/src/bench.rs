use std::cell::RefCell;

/// Hooks for timing and tuning from outside: no clock and no environment is read here.
#[derive(Default)]
pub struct Bench {
    pub clock: Option<fn() -> u64>,
    pub last: u64,
    pub spent: [u64; 16],
    pub knobs: Vec<f32>,
    pub count: [u64; 8],
}

thread_local!(pub static BENCH: RefCell<Bench> = RefCell::new(Bench::default()));

pub(crate) fn lap(n: usize) {
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        if let Some(c) = b.clock {
            let now = c();
            b.spent[n] += now.saturating_sub(b.last);
            b.last = now;
        }
    });
}

pub(crate) fn tally(i: usize) {
    BENCH.with(|b| b.borrow_mut().count[i] += 1);
}

pub(crate) fn tune(i: usize, d: f32) -> f32 {
    BENCH.with(|b| b.borrow().knobs.get(i).copied().filter(|v| v.is_finite()).unwrap_or(d))
}

impl crate::Cloth {
    pub fn about(&self, garment: usize, point: usize) -> String {
        let (p, s) = (&self.pieces[garment], &self.solvers[garment]);
        let i = p.drawn.to_weld[point] as usize;
        let b = p.drawn.bind[i];
        let rider = p.drawn.riders.iter().find(|r| r.0 as usize == i).map(|r| r.1.map(|j| (j, (p.slack[j as usize] * 1000.0) as i32, p.lift[j as usize].length() * 1000.0)));
        let q = p.full[i];
        let near = self.body.nearest(q, 0.3, u32::MAX).map(|n| (self.body.signed(q, &n).0 * 1000.0, n.feature, self.body.source[self.body.corner_near(&n) as usize]));
        format!("rest {:?} now {:?} rider {rider:?} slack {:.2} hint {:?} lift {:.2} mm; true {near:?}; sheet {:?}", p.drawn.rest[i].to_array(), q.to_array(), p.slack[i] * 1000.0, self.body.source.get(p.hint[i] as usize), p.lift[i].length() * 1000.0, b.map(|b| { let t = &s.touch[b as usize]; (b, t.sd * 1000.0, t.seen, s.mixed[b as usize], (p.x[b as usize] - p.target[b as usize]).length() * 1000.0) }))
    }
}
