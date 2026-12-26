use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use formremote_proto::{Button, Error, Injector, KeyCode, Result};

use crate::{Hold, Local, Platform};

/// How long the helper waits after the last touch of the person at this
/// computer.
pub const PAUSE: Duration = Duration::from_millis(1500);
/// Esc this many times in a row, by the person at this computer, ends control.
pub const ESCAPES: usize = 3;
pub const ESCAPES_WITHIN: Duration = Duration::from_secs(2);

const LOOK: Duration = Duration::from_millis(400);
const TICK: Duration = Duration::from_millis(50);
const TEXT_AT_ONCE: usize = 16;

/// Something the window and the helper should show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The person at this computer uses it; the helper's input is dropped.
    Paused,
    Held(Hold),
    /// The helper's input goes through again.
    Resumed,
    /// Control is over and stays over. Take the right back.
    Ended,
}

struct State {
    paused_until: Option<Instant>,
    hold: Option<Hold>,
    escapes: Vec<Instant>,
    ended: bool,
    told: Notice,
    notices: mpsc::Sender<Notice>,
}

impl State {
    fn tell(&mut self) {
        let now = if self.ended {
            Notice::Ended
        } else if let Some(hold) = self.hold {
            Notice::Held(hold)
        } else if self.paused_until.is_some() {
            Notice::Paused
        } else {
            Notice::Resumed
        };
        if now != self.told {
            self.told = now;
            let _ = self.notices.send(now);
        }
    }

    fn heard(&mut self, local: Local, now: Instant) {
        self.paused_until = Some(now + PAUSE);
        match local {
            Local::Escape => {
                self.escapes.retain(|at| now.duration_since(*at) < ESCAPES_WITHIN);
                self.escapes.push(now);
                self.ended |= self.escapes.len() >= ESCAPES;
            }
            Local::Other => {}
            Local::Deaf => self.ended = true,
        }
    }

    fn is_open(&self) -> bool {
        !self.ended && self.hold.is_none() && self.paused_until.is_none()
    }
}

struct Shared {
    platform: Mutex<Box<dyn Platform>>,
    state: Mutex<State>,
    over: AtomicBool,
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The helper's hands on this computer. While control is paused or held back,
/// input is dropped without an error; after it ended every call is an error.
pub struct Control {
    shared: Arc<Shared>,
    keeper: Option<JoinHandle<()>>,
}

pub(crate) fn start(
    mut platform: Box<dyn Platform>,
    heard: mpsc::Receiver<Local>,
) -> Result<(Control, mpsc::Receiver<Notice>)> {
    let (notices, shown) = mpsc::channel();
    let mut state = State {
        paused_until: None,
        hold: platform.hold(),
        escapes: Vec::new(),
        ended: false,
        told: Notice::Resumed,
        notices,
    };
    state.tell();
    let shared =
        Arc::new(Shared { platform: Mutex::new(platform), state: Mutex::new(state), over: AtomicBool::new(false) });
    let kept = shared.clone();
    let keeper = thread::Builder::new().name("formremote-keeper".into()).spawn(move || keep(&kept, &heard))?;
    Ok((Control { shared, keeper: Some(keeper) }, shown))
}

/// Holds the rules also while the helper sends nothing, so that a key the
/// helper holds is let go the moment the person at this computer moves.
fn keep(shared: &Shared, heard: &mpsc::Receiver<Local>) {
    let mut looked = Instant::now();
    while !shared.over.load(Ordering::Acquire) {
        let local = match heard.recv_timeout(TICK) {
            Ok(local) => Some(local),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Local::Deaf),
        };
        let now = Instant::now();
        let closed = {
            let mut state = lock(&shared.state);
            let was_open = state.is_open();
            if let Some(local) = local {
                state.heard(local, now);
            } else if state.paused_until.is_some_and(|until| now >= until) {
                state.paused_until = None;
            }
            state.tell();
            was_open && !state.is_open()
        };
        if closed {
            lock(&shared.platform).release_all();
        }
        if lock(&shared.state).ended {
            return;
        }
        if now.duration_since(looked) >= LOOK {
            looked = now;
            look(shared, &mut **lock(&shared.platform));
        }
    }
}

fn look(shared: &Shared, platform: &mut dyn Platform) {
    let hold = platform.hold();
    let closed = {
        let mut state = lock(&shared.state);
        let was_open = state.is_open();
        state.hold = hold;
        state.tell();
        was_open && !state.is_open()
    };
    if closed {
        platform.release_all();
    }
}

impl Control {
    /// Runs `act` when input may go through. `press` looks first at what is on
    /// the screen this instant, because a prompt can open between two looks.
    fn with(&self, press: bool, act: impl FnOnce(&mut dyn Platform) -> Result<()>) -> Result<()> {
        let mut platform = lock(&self.shared.platform);
        if press && lock(&self.shared.state).is_open() {
            look(&self.shared, &mut **platform);
        }
        let state = lock(&self.shared.state);
        if state.ended {
            return Err(Error::system("Control has ended."));
        }
        if !state.is_open() {
            return Ok(());
        }
        drop(state);
        act(&mut **platform)
    }

    pub fn is_ended(&self) -> bool {
        lock(&self.shared.state).ended
    }
}

impl Injector for Control {
    fn pointer(&mut self, x: f64, y: f64) -> Result<()> {
        self.with(false, |platform| platform.pointer(x, y))
    }

    fn button(&mut self, b: Button, down: bool) -> Result<()> {
        self.with(down, |platform| platform.button(b, down))
    }

    fn wheel(&mut self, dx: f64, dy: f64) -> Result<()> {
        self.with(false, |platform| platform.wheel(dx, dy))
    }

    fn key(&mut self, k: KeyCode, down: bool) -> Result<()> {
        self.with(down, |platform| platform.key(k, down))
    }

    fn text(&mut self, s: &str) -> Result<()> {
        let all: Vec<char> = s.chars().collect();
        for some in all.chunks(TEXT_AT_ONCE) {
            let some: String = some.iter().collect();
            self.with(true, |platform| platform.text(&some))?;
        }
        Ok(())
    }

    fn release_all(&mut self) {
        lock(&self.shared.platform).release_all();
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.shared.over.store(true, Ordering::Release);
        if let Some(keeper) = self.keeper.take() {
            let _ = keeper.join();
        }
        lock(&self.shared.platform).release_all();
    }
}
