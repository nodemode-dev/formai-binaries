use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use formremote_input::{Notice, Permission};
use formremote_proto::{Button, Display, Error, Injector, KeyCode, Message, Result};
use serde_json::{json, Value};
use tokio::sync::mpsc;

const WAITING: usize = 1024;
const ARRIVES: Duration = Duration::from_millis(300);
const TEXT_AT_ONCE: usize = 16;

/// Whether control can be offered here, without asking the person anything.
pub fn ready() -> Result<()> {
    match formremote_input::permission() {
        Permission::Granted | Permission::Needed { .. } => Ok(()),
        Permission::NotDone { explain } => Err(Error::NotDone(explain)),
    }
}

/// What the app shows about control: the person here moved, or the system
/// holds input back.
fn state(notice: Notice) -> Value {
    let (state, message) = match notice {
        Notice::Paused => ("paused", "Control rests while the person at this computer uses it.".to_string()),
        Notice::Held(hold) => ("held", hold.to_string()),
        Notice::Resumed => ("resumed", String::new()),
        Notice::Ended => ("ended", "Control was ended at this computer.".to_string()),
    };
    json!({ "event": "control", "state": state, "message": message })
}

/// When the viewer last pressed Esc here, so that the notice can tell it from
/// an Esc of the person at this computer.
#[derive(Clone, Default)]
pub struct FarEscape(Arc<Mutex<Option<Instant>>>);

impl FarEscape {
    fn mark(&self) {
        *self.0.lock().expect("no holder panics") = Some(Instant::now());
    }

    pub fn is_recent(&self) -> bool {
        self.0.lock().expect("no holder panics").is_some_and(|at| at.elapsed() < ARRIVES)
    }
}

enum Act {
    Pointer(f64, f64),
    Button(Button, bool),
    Wheel(f64, f64),
    Key(KeyCode, bool),
    Text(String),
    Release,
}

/// Puts the viewer's input into this computer from a thread of its own.
/// Dropping it releases every key and button.
pub struct Hands {
    acts: Option<SyncSender<Act>>,
    held: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Hands {
    /// Starts control. `told` hears its state; `failed` hears it once when
    /// control is over.
    pub fn start(escape: FarEscape, told: mpsc::Sender<Value>, failed: mpsc::Sender<String>) -> Result<Self> {
        if let Permission::Needed { explain } = formremote_input::ask_permission() {
            return Err(Error::System(explain));
        }
        let (mut injector, notices) = formremote_input::open()?;
        let over = failed.clone();
        std::thread::spawn(move || {
            for notice in notices {
                let _ = told.blocking_send(state(notice));
                if notice == Notice::Ended {
                    let _ = over.try_send("Control was ended at this computer.".into());
                }
            }
        });
        let (acts, todo) = sync_channel::<Act>(WAITING);
        let held = Arc::new(AtomicBool::new(false));
        let stop = held.clone();
        let thread = std::thread::spawn(move || {
            for act in todo {
                if stop.load(Ordering::SeqCst) {
                    injector.release_all();
                    continue;
                }
                let done = match act {
                    Act::Pointer(x, y) => injector.pointer(x, y),
                    Act::Button(button, down) => injector.button(button, down),
                    Act::Wheel(dx, dy) => injector.wheel(dx, dy),
                    Act::Key(key, down) => {
                        if key == KeyCode::ESCAPE {
                            escape.mark();
                        }
                        injector.key(key, down)
                    }
                    Act::Text(text) => {
                        let all: Vec<char> = text.replace("\r\n", "\n").chars().collect();
                        let mut parts = all.chunks(TEXT_AT_ONCE).take_while(|_| !stop.load(Ordering::SeqCst));
                        parts.try_for_each(|part| injector.text(&String::from_iter(part)))
                    }
                    Act::Release => {
                        injector.release_all();
                        Ok(())
                    }
                };
                if let Err(error) = done {
                    let _ = failed.try_send(error.to_string());
                    break;
                }
            }
            injector.release_all();
        });
        Ok(Hands { acts: Some(acts), held, thread: Some(thread) })
    }

    /// Holds all input back while a question is on this screen, so that nobody
    /// can answer it from afar.
    pub fn hold(&self, held: bool) {
        if self.held.swap(held, Ordering::SeqCst) != held {
            self.put(Act::Release);
        }
    }

    /// Does one message of the kind that needs control. `shown` is the display
    /// the viewer sees. False when more comes than the computer takes.
    pub fn act(&self, message: Message, shown: &Display) -> bool {
        let across = |at: f64, start: i32, size: u32| {
            f64::from(start) + (at * f64::from(size)).min(f64::from(size) - 1.0)
        };
        let act = match message {
            Message::Pointer { x, y } => {
                Act::Pointer(across(x, shown.x, shown.width), across(y, shown.y, shown.height))
            }
            Message::Button { button, down } => Act::Button(button, down),
            Message::Wheel { dx, dy } => Act::Wheel(dx, dy),
            Message::Key { key, down } => Act::Key(key, down),
            Message::Text(text) => Act::Text(text),
            _ => Act::Release,
        };
        self.held.load(Ordering::SeqCst) || self.put(act)
    }

    fn put(&self, act: Act) -> bool {
        match self.acts.as_ref().map(|acts| acts.try_send(act)) {
            Some(Err(TrySendError::Full(_))) => false,
            _ => true,
        }
    }
}

impl Drop for Hands {
    fn drop(&mut self) {
        self.held.store(true, Ordering::SeqCst);
        self.acts.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
