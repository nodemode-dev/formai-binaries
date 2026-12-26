mod keymap;
mod screen;
mod watch;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use formremote_proto::{Button, Error, Injector, KeyCode, Result};
use x11rb::connection::Connection;
use x11rb::protocol::xinput::{ConnectionExt as _, InputStateData};
use x11rb::protocol::xkb::{ConnectionExt as _, ID};
use x11rb::protocol::xproto::{
    ConnectionExt as _, ModMask, Window, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::{Hold, Local, Permission, Platform};
use keymap::Keymap;

const WAYLAND: &str = "Control is not available on a Wayland desktop yet. Viewing still works. To give control, sign out, \
choose an X11 (Xorg) session on the sign-in screen, and share again.";
const SPARES: usize = 24;

fn failed(error: impl std::fmt::Display) -> Error {
    Error::system(format!("The X11 display did not do what it was asked: {error}"))
}

fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind.eq_ignore_ascii_case("wayland"))
}

pub fn permission() -> Permission {
    if on_wayland() {
        return Permission::NotDone { explain: WAYLAND.into() };
    }
    match connect() {
        Ok(_) => Permission::Granted,
        Err(error) => Permission::NotDone { explain: error.to_string() },
    }
}

pub fn ask_permission() -> Permission {
    permission()
}

fn connect() -> Result<(RustConnection, usize)> {
    let (conn, screen) = x11rb::connect(None).map_err(|_| Error::NotDone("There is no X11 display to control.".into()))?;
    let missing = |what: &str| Error::NotDone(format!("The X11 display has no {what}, so it cannot be controlled."));
    let xtest = conn.xtest_get_version(2, 2).map_err(|_| missing("XTEST"))?.reply();
    xtest.map_err(|_| missing("XTEST"))?;
    let xkb = conn.xkb_use_extension(1, 0).map_err(|_| missing("XKB"))?.reply().map_err(|_| missing("XKB"))?;
    if !xkb.supported {
        return Err(missing("XKB"));
    }
    let xinput = conn.xinput_xi_query_version(2, 2).map_err(|_| missing("XInput 2.2"))?.reply();
    let xinput = xinput.map_err(|_| missing("XInput 2.2"))?;
    if (xinput.major_version, xinput.minor_version) < (2, 2) {
        return Err(missing("XInput 2.2"));
    }
    Ok((conn, screen))
}

pub(crate) fn open(local: mpsc::Sender<Local>) -> Result<Box<dyn Platform>> {
    if on_wayland() {
        return Err(Error::NotDone(WAYLAND.into()));
    }
    let (conn, screen) = connect()?;
    let root = conn.setup().roots[screen].root;
    let keymap = Keymap::read(&conn)?;
    let (watcher, bell) = watch::start(local)?;
    let mut x11 = X11 {
        conn,
        root,
        keymap,
        keys: BTreeSet::new(),
        buttons: BTreeSet::new(),
        wheel: (0.0, 0.0),
        spares: BTreeMap::new(),
        screen: screen::Screen::new(),
        watcher: Some(watcher),
        bell,
    };
    x11.release_stuck()?;
    Ok(Box::new(x11))
}

struct X11 {
    conn: RustConnection,
    root: Window,
    keymap: Keymap,
    keys: BTreeSet<u8>,
    buttons: BTreeSet<u8>,
    wheel: (f64, f64),
    /// Keys without a meaning in this layout, lent to characters it lacks.
    spares: BTreeMap<u8, (u32, Instant)>,
    screen: screen::Screen,
    watcher: Option<JoinHandle<()>>,
    bell: Window,
}

impl X11 {
    fn send(&self, kind: u8, detail: u8, x: i16, y: i16) -> Result<()> {
        self.conn.xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, x, y, 0).map_err(failed)?;
        Ok(())
    }

    fn sync(&self) -> Result<()> {
        self.conn.get_input_focus().map_err(failed)?.reply().map_err(failed)?;
        Ok(())
    }

    fn press(&self, code: u8, down: bool) -> Result<()> {
        self.send(if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, code, 0, 0)
    }

    fn click(&self, button: u8, down: bool) -> Result<()> {
        self.send(if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, button, 0, 0)
    }

    /// XTEST keeps a key down when the program that pressed it dies. This lets
    /// go of what an earlier run left.
    fn release_stuck(&mut self) -> Result<()> {
        for device in watch::xtest_devices(&self.conn)? {
            let Ok(Ok(state)) = self.conn.xinput_query_device_state(device as u8).map(|cookie| cookie.reply()) else {
                continue;
            };
            for class in state.classes {
                let (bits, is_key) = match &class.data {
                    InputStateData::Key(keys) => (keys.keys, true),
                    InputStateData::Button(buttons) => (buttons.buttons, false),
                    _ => continue,
                };
                for detail in (0..=255u8).filter(|at| bits[*at as usize / 8] & (1 << (at % 8)) != 0) {
                    if is_key {
                        self.press(detail, false)?;
                    } else {
                        self.click(detail, false)?;
                    }
                }
            }
        }
        self.sync()
    }

    fn turn(&mut self, by: f64, less: u8, more: u8) -> Result<()> {
        let button = if by < 0.0 { less } else { more };
        for _ in 0..by.abs() as u32 {
            self.click(button, true)?;
            self.click(button, false)?;
        }
        Ok(())
    }

    /// Lends spare keys to the characters the layout has not, all of them
    /// before the first one is typed: a program reads the new table once.
    fn lend(&mut self, chars: &[char], group: u8) -> Result<()> {
        let free = self.keymap.free();
        let mut lent = false;
        for sym in chars.iter().filter(|c| self.keymap.find(**c, group).is_none()).map(|c| keymap::sym(*c)) {
            if let Some((_, used)) = self.spares.values_mut().find(|(have, _)| *have == sym) {
                *used = Instant::now();
                continue;
            }
            let unused = free.iter().take(SPARES).find(|code| !self.spares.contains_key(code)).copied();
            let code = match unused {
                Some(code) => code,
                None => {
                    let oldest = self.spares.iter().min_by_key(|(_, (_, used))| *used).map(|(code, _)| *code);
                    oldest.ok_or_else(|| Error::system("This keyboard layout has no room for that character."))?
                }
            };
            self.conn.change_keyboard_mapping(1, code, 2, &[sym, sym]).map_err(failed)?.check().map_err(failed)?;
            self.spares.insert(code, (sym, Instant::now()));
            lent = true;
        }
        if lent {
            self.sync()?;
            thread::sleep(Duration::from_millis(30));
        }
        Ok(())
    }

    fn type_chars(&mut self, chars: &[char]) -> Result<()> {
        let state = self.conn.xkb_get_state(ID::USE_CORE_KBD.into()).map_err(failed)?.reply().map_err(failed)?;
        let group = u8::from(state.group);
        self.keymap = Keymap::read(&self.conn)?;
        let keymap = &self.keymap;
        self.spares.retain(|code, (sym, _)| keymap.gives(*code, *sym));
        for some in chars.chunks(SPARES.min(self.keymap.free().len() + self.spares.len()).max(1)) {
            self.lend(some, group)?;
            for c in some {
                let sym = keymap::sym(*c);
                let (code, shift) = match self.keymap.find(*c, group) {
                    Some(found) => found,
                    None => match self.spares.iter().find(|(_, (have, _))| *have == sym) {
                        Some((code, _)) => (*code, false),
                        None => continue,
                    },
                };
                if shift {
                    self.press(self.keymap.shift, true)?;
                }
                self.press(code, true)?;
                self.press(code, false)?;
                if shift {
                    self.press(self.keymap.shift, false)?;
                }
            }
            self.sync()?;
        }
        Ok(())
    }

    fn set_caps(&self, on: bool) -> Result<()> {
        let locks = if on { ModMask::LOCK } else { ModMask::from(0u8) };
        let none = ModMask::from(0u8);
        self.conn
            .xkb_latch_lock_state(ID::USE_CORE_KBD.into(), ModMask::LOCK, locks, false, 0u8.into(), none, false, 0)
            .map_err(failed)?;
        self.sync()
    }
}

impl Injector for X11 {
    fn pointer(&mut self, x: f64, y: f64) -> Result<()> {
        let size = self.conn.get_geometry(self.root).map_err(failed)?.reply().map_err(failed)?;
        let inside = |at: f64, side: u16| at.floor().clamp(0.0, f64::from(side.max(1) - 1)) as i16;
        self.send(MOTION_NOTIFY_EVENT, 0, inside(x, size.width), inside(y, size.height))?;
        self.sync()
    }

    fn button(&mut self, b: Button, down: bool) -> Result<()> {
        let detail = match b {
            Button::Left => 1,
            Button::Middle => 2,
            Button::Right => 3,
            Button::Back => 8,
            Button::Forward => 9,
        };
        let changed = if down { self.buttons.insert(detail) } else { self.buttons.remove(&detail) };
        if changed {
            self.click(detail, down)?;
        }
        self.sync()
    }

    fn wheel(&mut self, dx: f64, dy: f64) -> Result<()> {
        self.wheel.0 += dx;
        self.wheel.1 += dy;
        let whole = (self.wheel.0.trunc(), self.wheel.1.trunc());
        self.wheel.0 -= whole.0;
        self.wheel.1 -= whole.1;
        self.turn(whole.1, 4, 5)?;
        self.turn(whole.0, 6, 7)?;
        self.sync()
    }

    fn key(&mut self, k: KeyCode, down: bool) -> Result<()> {
        let Some(code) = self.keymap.code(k) else {
            return Ok(());
        };
        let changed = if down { self.keys.insert(code) } else { self.keys.remove(&code) };
        if changed {
            self.press(code, down)?;
        }
        self.sync()
    }

    fn text(&mut self, s: &str) -> Result<()> {
        let held: Vec<u8> = self.keymap.modifiers().filter(|code| self.keys.contains(code)).collect();
        for code in &held {
            self.press(*code, false)?;
        }
        let state = self.conn.xkb_get_state(ID::USE_CORE_KBD.into()).map_err(failed)?.reply().map_err(failed)?;
        let caps = state.locked_mods.contains(ModMask::LOCK);
        if caps {
            self.set_caps(false)?;
        }
        let one_line_end = s.replace("\r\n", "\n");
        let chars: Vec<char> = one_line_end.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t')).collect();
        let typed = self.type_chars(&chars);
        if caps {
            self.set_caps(true)?;
        }
        for code in &held {
            self.press(*code, true)?;
        }
        self.sync()?;
        typed
    }

    fn release_all(&mut self) {
        for code in std::mem::take(&mut self.keys) {
            let _ = self.press(code, false);
        }
        for button in std::mem::take(&mut self.buttons) {
            let _ = self.click(button, false);
        }
        self.wheel = (0.0, 0.0);
        let _ = self.sync();
    }
}

impl Platform for X11 {
    fn hold(&mut self) -> Option<Hold> {
        self.screen.hold(&self.conn, self.root)
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        self.release_all();
        if !self.spares.is_empty() {
            thread::sleep(Duration::from_millis(100));
            for (code, (sym, _)) in std::mem::take(&mut self.spares) {
                if Keymap::read(&self.conn).is_ok_and(|now| now.gives(code, sym)) {
                    let _ = self.conn.change_keyboard_mapping(1, code, 1, &[x11rb::NO_SYMBOL]);
                }
            }
            let _ = self.sync();
        }
        watch::ring(&self.conn, self.bell);
        if let Some(watcher) = self.watcher.take() {
            let _ = watcher.join();
        }
    }
}
