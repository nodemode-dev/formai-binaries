use std::cell::RefCell;

/// Hooks for timing and tuning from outside: no clock and no environment is read here.
#[derive(Default)]
pub struct Bench {
    pub clock: Option<fn() -> u64>,
    pub last: u64,
    pub spent: [u64; 16],
    pub knobs: Vec<f32>,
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

pub(crate) fn tune(i: usize, d: f32) -> f32 {
    BENCH.with(|b| b.borrow().knobs.get(i).copied().filter(|v| v.is_finite()).unwrap_or(d))
}
