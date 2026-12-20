#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod imp {
    pub struct Clock(std::time::Instant);

    impl Clock {
        pub fn start() -> Clock {
            Clock(std::time::Instant::now())
        }

        pub fn seconds(&self) -> f64 {
            self.0.elapsed().as_secs_f64()
        }
    }

    pub fn workers(jobs: usize) -> usize {
        std::thread::available_parallelism().map_or(2, |n| n.get()).min(jobs.max(1))
    }

    pub fn run<F: Fn() + Sync>(workers: usize, work: F) {
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(&work);
            }
        });
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod imp {
    pub struct Clock;

    impl Clock {
        pub fn start() -> Clock {
            Clock
        }

        pub fn seconds(&self) -> f64 {
            0.0
        }
    }

    pub fn workers(_jobs: usize) -> usize {
        1
    }

    pub fn run<F: Fn() + Sync>(_workers: usize, work: F) {
        work();
    }
}

pub use imp::{run, workers, Clock};
