use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use formremote_capture::{compress, sent_size, shrink, Capture, Changes, Picture, Rect};
use formremote_proto::{encode, Display, Error, FrameEnd, FrameStart, Message, Result};
use tokio::sync::mpsc;

const PACE: Duration = Duration::from_millis(33);
const AHEAD: u32 = 2;
const BEST: u8 = 85;
const WORST: u8 = 40;
const SLOW: Duration = Duration::from_millis(250);
const QUICK: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Wishes {
    stop: bool,
    refresh: bool,
    pick: Option<u16>,
    seen: u32,
    seen_at: Option<Instant>,
    shown: Option<Display>,
}

struct Shared {
    wishes: Mutex<Wishes>,
    woken: Condvar,
}

/// Reads this screen in a thread of its own and sends what changed. It keeps
/// at most two frames ahead of the viewer, so a slow network makes the picture
/// rarer and never late.
pub struct Screen {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Screen {
    pub fn start(
        capture: Box<dyn Capture>,
        pictures: mpsc::Sender<Vec<u8>>,
        notes: mpsc::Sender<Message>,
        failed: mpsc::Sender<String>,
    ) -> Self {
        let wishes = Wishes { refresh: true, ..Wishes::default() };
        let shared = Arc::new(Shared { wishes: Mutex::new(wishes), woken: Condvar::new() });
        let theirs = shared.clone();
        let thread = std::thread::spawn(move || {
            if let Err(error) = run(capture, &theirs, &pictures, &notes) {
                let _ = failed.try_send(error.to_string());
            }
        });
        Screen { shared, thread: Some(thread) }
    }

    fn wish(&self, change: impl FnOnce(&mut Wishes)) {
        change(&mut self.shared.wishes.lock().expect("no holder panics"));
        self.shared.woken.notify_all();
    }

    pub fn seen(&self, seq: u32) {
        self.wish(|wishes| {
            wishes.seen = wishes.seen.max(seq);
            wishes.seen_at = Some(Instant::now());
        });
    }

    pub fn refresh(&self) {
        self.wish(|wishes| wishes.refresh = true);
    }

    pub fn pick(&self, index: u16) {
        self.wish(|wishes| wishes.pick = Some(index));
    }

    /// The display the viewer sees now.
    pub fn shown(&self) -> Option<Display> {
        self.shared.wishes.lock().expect("no holder panics").shown.clone()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.wish(|wishes| wishes.stop = true);
        self.thread.take();
    }
}

fn run(
    mut capture: Box<dyn Capture>,
    shared: &Shared,
    pictures: &mpsc::Sender<Vec<u8>>,
    notes: &mpsc::Sender<Message>,
) -> Result<()> {
    let mut changes = Changes::new();
    let mut picture = Picture::default();
    let mut displays = capture.displays()?;
    let mut shown = displays[0].clone();
    let mut pointer = None;
    let mut quality = BEST;
    let mut seq = 0u32;
    let mut sent: VecDeque<(u32, Instant)> = VecDeque::new();
    let mut next = Instant::now();
    let _ = notes.blocking_send(Message::Displays(displays.clone()));
    shared.wishes.lock().expect("no holder panics").shown = Some(shown.clone());

    loop {
        let (refresh, pick) = {
            let mut wishes = shared.wishes.lock().expect("no holder panics");
            loop {
                if wishes.stop {
                    return Ok(());
                }
                while sent.front().is_some_and(|(number, _)| *number <= wishes.seen) {
                    if let (Some((number, at)), Some(seen_at)) = (sent.pop_front(), wishes.seen_at) {
                        let late = seen_at.saturating_duration_since(at);
                        if number == wishes.seen && late > SLOW {
                            quality = quality.saturating_sub(10).max(WORST);
                        } else if number == wishes.seen && late < QUICK {
                            quality = (quality + 3).min(BEST);
                        }
                    }
                }
                let now = Instant::now();
                if now >= next && seq.saturating_sub(wishes.seen) < AHEAD {
                    break;
                }
                let rest = next.saturating_duration_since(now).max(Duration::from_millis(1));
                let rest = if now >= next { Duration::from_millis(500) } else { rest };
                wishes = shared.woken.wait_timeout(wishes, rest).expect("no holder panics").0;
            }
            (std::mem::take(&mut wishes.refresh), wishes.pick.take())
        };
        next = (next + PACE).max(Instant::now());

        if let Some(index) = pick {
            if capture.pick(index).is_ok() {
                changes.forget();
            }
        }
        if refresh {
            changes.forget();
            pointer = None;
            let _ = notes.blocking_send(Message::Displays(displays.clone()));
        }
        let read_at = Instant::now();
        let fresh = capture.grab(&mut picture, refresh || pick.is_some())?;
        let (mut at, shape) = capture.cursor()?;
        let (wide, high) = sent_size(shown.width, shown.height);
        let part = |at: i32, sent: u32, whole: u32| (i64::from(at) * i64::from(sent) / i64::from(whole.max(1))) as i32;
        (at.x, at.y) = (part(at.x, wide, shown.width), part(at.y, high, shown.height));
        if let Some(shape) = shape {
            let _ = notes.try_send(Message::CursorShape(shape));
        }
        if pointer != Some(at) && notes.try_send(Message::Cursor(at)).is_ok() {
            pointer = Some(at);
        }
        if !fresh {
            continue;
        }
        if pick.is_some() || (picture.width, picture.height) != (shown.width, shown.height) {
            displays = capture.displays()?;
            let same = |display: &&Display| (display.width, display.height) == (picture.width, picture.height);
            let wanted = displays.iter().find(|display| pick == Some(display.index));
            shown = wanted.or(displays.iter().find(same)).unwrap_or(&displays[0]).clone();
            shared.wishes.lock().expect("no holder panics").shown = Some(shown.clone());
            let _ = notes.blocking_send(Message::Displays(displays.clone()));
        }
        shrink(&mut picture);
        let (width, height) = (picture.width, picture.height);
        let rects = changes.take(&mut picture);
        if rects.is_empty() {
            continue;
        }
        seq += 1;
        let start = FrameStart { seq, display: shown.index, width, height };
        if pictures.blocking_send(encode(&Message::FrameStart(start))?).is_err() {
            return Ok(());
        }
        send_tiles(changes.last(), &rects, seq, quality, pictures)?;
        let end = FrameEnd { seq, age_ms: read_at.elapsed().as_millis() as u32 };
        if pictures.blocking_send(encode(&Message::FrameEnd(end))?).is_err() {
            return Ok(());
        }
        sent.push_back((seq, Instant::now()));
    }
}

fn send_tiles(
    picture: &Picture,
    rects: &[Rect],
    seq: u32,
    quality: u8,
    pictures: &mpsc::Sender<Vec<u8>>,
) -> Result<()> {
    let workers = std::thread::available_parallelism().map_or(1, |count| count.get()).clamp(1, 4).min(rects.len());
    let next = Mutex::new(rects.iter());
    let work = || -> Result<()> {
        loop {
            let Some(rect) = next.lock().expect("no holder panics").next() else { return Ok(()) };
            let tile = compress(picture, *rect, seq, quality)?;
            if pictures.blocking_send(encode(&Message::Tile(tile))?).is_err() {
                return Ok(());
            }
        }
    };
    if workers == 1 {
        return work();
    }
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..workers).map(|_| scope.spawn(work)).collect();
        let mut result = work();
        for other in others {
            result = result.and(other.join().unwrap_or(Err(Error::System("The screen could not be compressed.".into()))));
        }
        result
    })
}
