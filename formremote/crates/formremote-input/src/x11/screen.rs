use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::Duration;

use x11rb::protocol::shape::{ConnectionExt as _, SK};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, MapState, Window, WindowClass};
use x11rb::rust_connection::RustConnection;

use crate::Hold;

/// Window classes of the programs that ask for a password for the system.
const PROMPTS: &[&str] = &[
    "askpass", "gcr-prompter", "gksu", "kdesu", "keyring-prompt", "kwalletd", "lxqt-sudo", "pinentry", "pkexec", "polkit",
];

/// Knows whether the screen is locked and whether a password prompt of the
/// system has the keyboard.
pub struct Screen {
    session_locked: Arc<AtomicBool>,
}

impl Screen {
    pub fn new() -> Self {
        let session_locked = Arc::new(AtomicBool::new(false));
        let told = Arc::downgrade(&session_locked);
        let _ = thread::Builder::new().name("formremote-lock".into()).spawn(move || follow_session(&told));
        Screen { session_locked }
    }

    /// Reads the screen. When it cannot be read, input is held back.
    pub fn hold(&self, conn: &RustConnection, root: Window) -> Option<Hold> {
        if self.session_locked.load(Ordering::Acquire) || covered(conn, root).unwrap_or(true) {
            return Some(Hold::Locked);
        }
        prompt(conn, root).unwrap_or(false).then_some(Hold::PasswordPrompt)
    }
}

/// Asks logind once a second. Without logind only the windows are looked at.
fn follow_session(told: &Weak<AtomicBool>) {
    let session = std::env::var("XDG_SESSION_ID").unwrap_or_else(|_| "auto".into());
    while told.strong_count() > 0 {
        let asked = Command::new("loginctl")
            .args(["show-session", &session, "--property=LockedHint", "--value"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let Some(answer) = asked.ok().filter(|answer| answer.status.success()) else {
            return;
        };
        if let Some(locked) = told.upgrade() {
            locked.store(answer.stdout.trim_ascii() == b"yes", Ordering::Release);
        }
        thread::sleep(Duration::from_secs(1));
    }
}

/// A window over the whole screen that the window manager does not handle and
/// that takes clicks: this is how screen lockers cover the desktop.
fn covered(conn: &RustConnection, root: Window) -> Option<bool> {
    let whole = conn.get_geometry(root).ok()?.reply().ok()?;
    let windows = conn.query_tree(root).ok()?.reply().ok()?.children;
    let looks: Vec<_> = windows
        .iter()
        .map(|window| Some((*window, conn.get_window_attributes(*window).ok()?, conn.get_geometry(*window).ok()?)))
        .collect::<Option<_>>()?;
    for (window, attributes, place) in looks {
        let (Ok(attributes), Ok(place)) = (attributes.reply(), place.reply()) else {
            continue;
        };
        let over = attributes.override_redirect
            && attributes.map_state == MapState::VIEWABLE
            && attributes.class == WindowClass::INPUT_OUTPUT
            && place.x <= 0
            && place.y <= 0
            && i32::from(place.x) + i32::from(place.width) >= i32::from(whole.width)
            && i32::from(place.y) + i32::from(place.height) >= i32::from(whole.height);
        if over && takes_clicks(conn, window).unwrap_or(true) {
            return Some(true);
        }
    }
    Some(false)
}

/// The window a desktop compositor draws on covers the screen as well, but
/// lets every click through.
fn takes_clicks(conn: &RustConnection, window: Window) -> Option<bool> {
    let shape = conn.shape_get_rectangles(window, SK::INPUT).ok()?.reply().ok()?;
    Some(!shape.rectangles.is_empty())
}

fn prompt(conn: &RustConnection, root: Window) -> Option<bool> {
    let mut window = conn.get_input_focus().ok()?.reply().ok()?.focus;
    while window > 1 && window != root {
        let class = conn.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 64).ok()?.reply().ok()?;
        if !class.value.is_empty() {
            let class = String::from_utf8_lossy(&class.value).to_ascii_lowercase();
            return Some(PROMPTS.iter().any(|prompt| class.contains(prompt)));
        }
        window = conn.query_tree(window).ok()?.reply().ok()?.parent;
    }
    Some(false)
}
