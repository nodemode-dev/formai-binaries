use std::collections::BTreeSet;
use std::ffi::c_void;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use core_foundation::base::TCFType;
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::runloop::CFRunLoop;
use core_foundation::string::CFString;
use core_graphics::display::CGDisplay;
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
    CGMouseButton, CallbackResult, EventField, KeyCode as MacKey, ScrollEventUnit,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use formremote_proto::{Button, Error, Injector, KeyCode, Result};

use crate::typed::{number, plain, whole};
use crate::{Hold, Local, Permission, Platform};

/// Marks the events made here, so that the watcher tells them from a hand.
const OURS: i64 = 0x666f_726d;
const LINES_A_NOTCH: f64 = 3.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
const UNITS_AT_ONCE: usize = 16;

const NEEDED: &str = "macOS lets a program move the pointer and type only when you allow it. Open System Settings, \
Privacy & Security, Accessibility, and turn on the app that started this. From macOS 27.3 the switch can be under \
System & App Protection Override instead. You can turn it off there at any time. If nothing changes, end the app and \
start it again.";

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGSessionCopyCurrentDictionary() -> *const c_void;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

#[rustfmt::skip]
const KEYS: &[(&str, u16)] = &[
    ("KeyA", MacKey::ANSI_A), ("KeyB", MacKey::ANSI_B), ("KeyC", MacKey::ANSI_C), ("KeyD", MacKey::ANSI_D),
    ("KeyE", MacKey::ANSI_E), ("KeyF", MacKey::ANSI_F), ("KeyG", MacKey::ANSI_G), ("KeyH", MacKey::ANSI_H),
    ("KeyI", MacKey::ANSI_I), ("KeyJ", MacKey::ANSI_J), ("KeyK", MacKey::ANSI_K), ("KeyL", MacKey::ANSI_L),
    ("KeyM", MacKey::ANSI_M), ("KeyN", MacKey::ANSI_N), ("KeyO", MacKey::ANSI_O), ("KeyP", MacKey::ANSI_P),
    ("KeyQ", MacKey::ANSI_Q), ("KeyR", MacKey::ANSI_R), ("KeyS", MacKey::ANSI_S), ("KeyT", MacKey::ANSI_T),
    ("KeyU", MacKey::ANSI_U), ("KeyV", MacKey::ANSI_V), ("KeyW", MacKey::ANSI_W), ("KeyX", MacKey::ANSI_X),
    ("KeyY", MacKey::ANSI_Y), ("KeyZ", MacKey::ANSI_Z),
    ("Digit1", MacKey::ANSI_1), ("Digit2", MacKey::ANSI_2), ("Digit3", MacKey::ANSI_3), ("Digit4", MacKey::ANSI_4),
    ("Digit5", MacKey::ANSI_5), ("Digit6", MacKey::ANSI_6), ("Digit7", MacKey::ANSI_7), ("Digit8", MacKey::ANSI_8),
    ("Digit9", MacKey::ANSI_9), ("Digit0", MacKey::ANSI_0),
    ("Enter", MacKey::RETURN), ("Escape", MacKey::ESCAPE), ("Backspace", MacKey::DELETE), ("Tab", MacKey::TAB),
    ("Space", MacKey::SPACE), ("Minus", MacKey::ANSI_MINUS), ("Equal", MacKey::ANSI_EQUAL),
    ("BracketLeft", MacKey::ANSI_LEFT_BRACKET), ("BracketRight", MacKey::ANSI_RIGHT_BRACKET),
    ("Backslash", MacKey::ANSI_BACKSLASH), ("Semicolon", MacKey::ANSI_SEMICOLON), ("Quote", MacKey::ANSI_QUOTE),
    ("Backquote", MacKey::ANSI_GRAVE), ("Comma", MacKey::ANSI_COMMA), ("Period", MacKey::ANSI_PERIOD),
    ("Slash", MacKey::ANSI_SLASH), ("CapsLock", MacKey::CAPS_LOCK),
    ("F1", MacKey::F1), ("F2", MacKey::F2), ("F3", MacKey::F3), ("F4", MacKey::F4), ("F5", MacKey::F5),
    ("F6", MacKey::F6), ("F7", MacKey::F7), ("F8", MacKey::F8), ("F9", MacKey::F9), ("F10", MacKey::F10),
    ("F11", MacKey::F11), ("F12", MacKey::F12), ("F13", MacKey::F13), ("F14", MacKey::F14), ("F15", MacKey::F15),
    ("F16", MacKey::F16), ("F17", MacKey::F17), ("F18", MacKey::F18), ("F19", MacKey::F19), ("F20", MacKey::F20),
    ("Insert", MacKey::HELP), ("Home", MacKey::HOME), ("PageUp", MacKey::PAGE_UP), ("Delete", MacKey::FORWARD_DELETE),
    ("End", MacKey::END), ("PageDown", MacKey::PAGE_DOWN), ("ArrowRight", MacKey::RIGHT_ARROW),
    ("ArrowLeft", MacKey::LEFT_ARROW), ("ArrowDown", MacKey::DOWN_ARROW), ("ArrowUp", MacKey::UP_ARROW),
    ("NumLock", MacKey::ANSI_KEYPAD_CLEAR), ("NumpadDivide", MacKey::ANSI_KEYPAD_DIVIDE),
    ("NumpadMultiply", MacKey::ANSI_KEYPAD_MULTIPLY), ("NumpadSubtract", MacKey::ANSI_KEYPAD_MINUS),
    ("NumpadAdd", MacKey::ANSI_KEYPAD_PLUS), ("NumpadEnter", MacKey::ANSI_KEYPAD_ENTER),
    ("NumpadDecimal", MacKey::ANSI_KEYPAD_DECIMAL), ("NumpadEqual", MacKey::ANSI_KEYPAD_EQUAL),
    ("NumpadComma", MacKey::JIS_KEYPAD_COMMA),
    ("Numpad0", MacKey::ANSI_KEYPAD_0), ("Numpad1", MacKey::ANSI_KEYPAD_1), ("Numpad2", MacKey::ANSI_KEYPAD_2),
    ("Numpad3", MacKey::ANSI_KEYPAD_3), ("Numpad4", MacKey::ANSI_KEYPAD_4), ("Numpad5", MacKey::ANSI_KEYPAD_5),
    ("Numpad6", MacKey::ANSI_KEYPAD_6), ("Numpad7", MacKey::ANSI_KEYPAD_7), ("Numpad8", MacKey::ANSI_KEYPAD_8),
    ("Numpad9", MacKey::ANSI_KEYPAD_9),
    ("IntlBackslash", MacKey::ISO_SECTION), ("AudioVolumeMute", MacKey::MUTE),
    ("AudioVolumeDown", MacKey::VOLUME_DOWN), ("AudioVolumeUp", MacKey::VOLUME_UP), ("IntlRo", MacKey::JIS_UNDERSCORE),
    ("IntlYen", MacKey::JIS_YEN), ("Lang1", MacKey::JIS_KANA), ("Lang2", MacKey::JIS_EISU),
    ("ControlLeft", MacKey::CONTROL), ("ShiftLeft", MacKey::SHIFT), ("AltLeft", MacKey::OPTION),
    ("MetaLeft", MacKey::COMMAND), ("ControlRight", MacKey::RIGHT_CONTROL), ("ShiftRight", MacKey::RIGHT_SHIFT),
    ("AltRight", MacKey::RIGHT_OPTION), ("MetaRight", MacKey::RIGHT_COMMAND),
];

fn allowed() -> bool {
    unsafe { AXIsProcessTrusted() != 0 && CGPreflightPostEventAccess() }
}

pub fn permission() -> Permission {
    if allowed() {
        Permission::Granted
    } else {
        Permission::Needed { explain: NEEDED.into() }
    }
}

pub fn ask_permission() -> Permission {
    if !allowed() {
        let ask = CFString::from_static_string("AXTrustedCheckOptionPrompt");
        let options = CFDictionary::from_CFType_pairs(&[(ask, CFBoolean::true_value())]);
        unsafe {
            AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef().cast());
            CGRequestPostEventAccess();
        }
    }
    permission()
}

pub(crate) fn open(local: mpsc::Sender<Local>) -> Result<Box<dyn Platform>> {
    if !allowed() {
        return Err(Error::NotDone(NEEDED.into()));
    }
    Ok(Box::new(Mac {
        keys: BTreeSet::new(),
        buttons: BTreeSet::new(),
        wheel: (0.0, 0.0),
        at: None,
        clicked: None,
        watcher: Some(Watcher::start(local)?),
    }))
}

struct Mac {
    keys: BTreeSet<KeyCode>,
    buttons: BTreeSet<u8>,
    wheel: (f64, f64),
    at: Option<CGPoint>,
    clicked: Option<(u8, Instant, CGPoint, i64)>,
    watcher: Option<Watcher>,
}

fn failed<T>(_: T) -> Error {
    Error::system("macOS did not make the event.")
}

fn source() -> Result<CGEventSource> {
    CGEventSource::new(CGEventSourceStateID::Private).map_err(failed)
}

fn post(event: &CGEvent) {
    event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OURS);
    event.post(CGEventTapLocation::HID);
}

fn button_id(button: Button) -> u8 {
    match button {
        Button::Left => 0,
        Button::Right => 1,
        Button::Middle => 2,
        Button::Back => 3,
        Button::Forward => 4,
    }
}

fn side(button: u8) -> CGMouseButton {
    match button {
        0 => CGMouseButton::Left,
        1 => CGMouseButton::Right,
        _ => CGMouseButton::Center,
    }
}

impl Mac {
    fn flags(&self) -> CGEventFlags {
        let mut flags = CGEventFlags::CGEventFlagNull;
        for key in &self.keys {
            flags |= match key.name() {
                "ControlLeft" | "ControlRight" => CGEventFlags::CGEventFlagControl,
                "ShiftLeft" | "ShiftRight" => CGEventFlags::CGEventFlagShift,
                "AltLeft" | "AltRight" => CGEventFlags::CGEventFlagAlternate,
                "MetaLeft" | "MetaRight" => CGEventFlags::CGEventFlagCommand,
                _ => continue,
            };
        }
        flags
    }

    fn place(&self) -> Result<CGPoint> {
        match self.at {
            Some(at) => Ok(at),
            None => Ok(CGEvent::new(source()?).map_err(failed)?.location()),
        }
    }

    fn click(&mut self, button: u8, down: bool) -> Result<()> {
        let kind = match (button, down) {
            (0, true) => CGEventType::LeftMouseDown,
            (0, false) => CGEventType::LeftMouseUp,
            (1, true) => CGEventType::RightMouseDown,
            (1, false) => CGEventType::RightMouseUp,
            (_, true) => CGEventType::OtherMouseDown,
            (_, false) => CGEventType::OtherMouseUp,
        };
        let at = self.place()?;
        if down {
            let now = Instant::now();
            let again = self.clicked.filter(|(last, when, place, _)| {
                *last == button
                    && now.duration_since(*when) < DOUBLE_CLICK
                    && (place.x - at.x).abs() < 4.0
                    && (place.y - at.y).abs() < 4.0
            });
            self.clicked = Some((button, now, at, again.map_or(1, |(_, _, _, count)| count + 1)));
        }
        let event = CGEvent::new_mouse_event(source()?, kind, at, side(button)).map_err(failed)?;
        event.set_integer_value_field(EventField::MOUSE_EVENT_BUTTON_NUMBER, i64::from(button));
        event.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, self.clicked.map_or(1, |last| last.3));
        event.set_flags(self.flags());
        post(&event);
        Ok(())
    }

    fn press(&self, code: u16, down: bool, again: bool, flags: CGEventFlags) -> Result<()> {
        let event = CGEvent::new_keyboard_event(source()?, code, down).map_err(failed)?;
        event.set_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT, i64::from(again));
        event.set_flags(flags);
        post(&event);
        Ok(())
    }
}

/// The desktop's top left in the coordinates of events, which count from the
/// main display and use points.
fn corner() -> Result<CGPoint> {
    let displays = CGDisplay::active_displays().map_err(failed)?;
    let bounds = displays.into_iter().map(|id| CGDisplay::new(id).bounds().origin);
    bounds
        .reduce(|a, b| CGPoint::new(a.x.min(b.x), a.y.min(b.y)))
        .ok_or_else(|| Error::system("There is no display."))
}

impl Injector for Mac {
    fn pointer(&mut self, x: f64, y: f64) -> Result<()> {
        let corner = corner()?;
        let at = CGPoint::new(corner.x + x, corner.y + y);
        let (kind, button) = match self.buttons.first() {
            None => (CGEventType::MouseMoved, 0),
            Some(0) => (CGEventType::LeftMouseDragged, 0),
            Some(1) => (CGEventType::RightMouseDragged, 1),
            Some(other) => (CGEventType::OtherMouseDragged, *other),
        };
        let event = CGEvent::new_mouse_event(source()?, kind, at, side(button)).map_err(failed)?;
        event.set_integer_value_field(EventField::MOUSE_EVENT_BUTTON_NUMBER, i64::from(button));
        event.set_flags(self.flags());
        post(&event);
        self.at = Some(at);
        Ok(())
    }

    fn button(&mut self, b: Button, down: bool) -> Result<()> {
        let button = button_id(b);
        let changed = if down { self.buttons.insert(button) } else { self.buttons.remove(&button) };
        if changed {
            self.click(button, down)?;
        }
        Ok(())
    }

    fn wheel(&mut self, dx: f64, dy: f64) -> Result<()> {
        let across = whole(&mut self.wheel.0, dx, LINES_A_NOTCH);
        let down = whole(&mut self.wheel.1, dy, LINES_A_NOTCH);
        if across == 0 && down == 0 {
            return Ok(());
        }
        let event = CGEvent::new_scroll_event(source()?, ScrollEventUnit::LINE, 2, -down, -across, 0).map_err(failed)?;
        event.set_flags(self.flags());
        post(&event);
        Ok(())
    }

    fn key(&mut self, k: KeyCode, down: bool) -> Result<()> {
        let Some(code) = number(KEYS, k) else {
            return Ok(());
        };
        if down {
            let again = !self.keys.insert(k);
            self.press(code, true, again, self.flags())
        } else if self.keys.remove(&k) {
            self.press(code, false, false, self.flags())
        } else {
            Ok(())
        }
    }

    fn text(&mut self, s: &str) -> Result<()> {
        let none = CGEventFlags::CGEventFlagNull;
        for line in plain(s).split_inclusive(['\n', '\r', '\t']) {
            let typed = line.trim_end_matches(['\n', '\r', '\t']);
            let mut units = Vec::with_capacity(UNITS_AT_ONCE);
            let mut left = typed.chars().peekable();
            while let Some(c) = left.next() {
                units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
                if units.len() >= UNITS_AT_ONCE || left.peek().is_none() {
                    for down in [true, false] {
                        let event = CGEvent::new_keyboard_event(source()?, 0, down).map_err(failed)?;
                        event.set_string_from_utf16_unchecked(&units);
                        event.set_flags(none);
                        post(&event);
                    }
                    units.clear();
                }
            }
            if line.len() > typed.len() {
                let code = if line.ends_with('\t') { MacKey::TAB } else { MacKey::RETURN };
                self.press(code, true, false, none)?;
                self.press(code, false, false, none)?;
            }
        }
        Ok(())
    }

    fn release_all(&mut self) {
        for key in std::mem::take(&mut self.keys) {
            if let Some(code) = number(KEYS, key) {
                let _ = self.press(code, false, false, CGEventFlags::CGEventFlagNull);
            }
        }
        for button in std::mem::take(&mut self.buttons) {
            let _ = self.click(button, false);
        }
        self.wheel = (0.0, 0.0);
        self.at = None;
    }
}

impl Platform for Mac {
    fn hold(&mut self) -> Option<Hold> {
        if !allowed() {
            return Some(Hold::NoPermission);
        }
        if locked() {
            return Some(Hold::Locked);
        }
        (unsafe { IsSecureEventInputEnabled() } != 0).then_some(Hold::PasswordPrompt)
    }
}

impl Drop for Mac {
    fn drop(&mut self) {
        self.release_all();
        self.watcher.take();
    }
}

/// No session at all, one that is not in front, or one that says it is locked.
fn locked() -> bool {
    let session = unsafe { CGSessionCopyCurrentDictionary() };
    if session.is_null() {
        return true;
    }
    let session = unsafe { CFDictionary::<CFString, *const c_void>::wrap_under_create_rule(session as _) };
    let says = |key: &'static str| -> Option<bool> {
        let value = *session.find(CFString::from_static_string(key))?;
        let value = unsafe { core_foundation::base::CFType::wrap_under_get_rule(value) };
        value.downcast::<CFBoolean>().map(bool::from)
    };
    says("CGSSessionScreenIsLocked") == Some(true) || says("kCGSSessionOnConsoleKey") == Some(false)
}

struct Watcher {
    thread: Option<JoinHandle<()>>,
    run_loop: CFRunLoop,
}

impl Watcher {
    fn start(local: mpsc::Sender<Local>) -> Result<Self> {
        let (ready, up) = mpsc::channel();
        let thread = thread::Builder::new().name("formremote-watch".into()).spawn(move || {
            let kinds = vec![
                CGEventType::KeyDown,
                CGEventType::FlagsChanged,
                CGEventType::LeftMouseDown,
                CGEventType::RightMouseDown,
                CGEventType::OtherMouseDown,
                CGEventType::MouseMoved,
                CGEventType::LeftMouseDragged,
                CGEventType::RightMouseDragged,
                CGEventType::OtherMouseDragged,
                CGEventType::ScrollWheel,
            ];
            let started = ready.clone();
            let listened = CGEventTap::with_enabled(
                CGEventTapLocation::Session,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                kinds,
                move |_, kind, event| {
                    hear(kind, event, &local);
                    CallbackResult::Keep
                },
                || {
                    let _ = started.send(Some(CFRunLoop::get_current()));
                    CFRunLoop::run_current();
                },
            );
            if listened.is_err() {
                let _ = ready.send(None);
            }
        })?;
        match up.recv() {
            Ok(Some(run_loop)) => Ok(Watcher { thread: Some(thread), run_loop }),
            _ => Err(Error::system("macOS did not let formremote notice the person at this computer, so it does not take control.")),
        }
    }
}

fn hear(kind: CGEventType, event: &CGEvent, local: &mpsc::Sender<Local>) {
    if matches!(kind, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
        let _ = local.send(Local::Deaf);
        return;
    }
    if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == OURS {
        return;
    }
    let escape = matches!(kind, CGEventType::KeyDown)
        && event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) == i64::from(MacKey::ESCAPE)
        && event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) == 0;
    let _ = local.send(if escape { Local::Escape } else { Local::Other });
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.run_loop.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
