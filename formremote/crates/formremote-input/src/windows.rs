use std::collections::BTreeSet;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::{mpsc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use formremote_proto::{Button, Error, Injector, KeyCode, Result};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_READOBJECTS, UOI_NAME,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThreadId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::typed::{number, plain, whole};
use crate::{Hold, Local, Permission, Platform};

/// Scan codes of the first set; 0xe000 marks the extended keys.
#[rustfmt::skip]
const SCAN: &[(&str, u16)] = &[
    ("KeyA", 0x1e), ("KeyB", 0x30), ("KeyC", 0x2e), ("KeyD", 0x20), ("KeyE", 0x12), ("KeyF", 0x21), ("KeyG", 0x22),
    ("KeyH", 0x23), ("KeyI", 0x17), ("KeyJ", 0x24), ("KeyK", 0x25), ("KeyL", 0x26), ("KeyM", 0x32), ("KeyN", 0x31),
    ("KeyO", 0x18), ("KeyP", 0x19), ("KeyQ", 0x10), ("KeyR", 0x13), ("KeyS", 0x1f), ("KeyT", 0x14), ("KeyU", 0x16),
    ("KeyV", 0x2f), ("KeyW", 0x11), ("KeyX", 0x2d), ("KeyY", 0x15), ("KeyZ", 0x2c),
    ("Digit1", 0x02), ("Digit2", 0x03), ("Digit3", 0x04), ("Digit4", 0x05), ("Digit5", 0x06), ("Digit6", 0x07),
    ("Digit7", 0x08), ("Digit8", 0x09), ("Digit9", 0x0a), ("Digit0", 0x0b),
    ("Enter", 0x1c), ("Escape", 0x01), ("Backspace", 0x0e), ("Tab", 0x0f), ("Space", 0x39), ("Minus", 0x0c),
    ("Equal", 0x0d), ("BracketLeft", 0x1a), ("BracketRight", 0x1b), ("Backslash", 0x2b), ("Semicolon", 0x27),
    ("Quote", 0x28), ("Backquote", 0x29), ("Comma", 0x33), ("Period", 0x34), ("Slash", 0x35), ("CapsLock", 0x3a),
    ("F1", 0x3b), ("F2", 0x3c), ("F3", 0x3d), ("F4", 0x3e), ("F5", 0x3f), ("F6", 0x40), ("F7", 0x41), ("F8", 0x42),
    ("F9", 0x43), ("F10", 0x44), ("F11", 0x57), ("F12", 0x58), ("F13", 0x64), ("F14", 0x65), ("F15", 0x66),
    ("F16", 0x67), ("F17", 0x68), ("F18", 0x69), ("F19", 0x6a), ("F20", 0x6b), ("F21", 0x6c), ("F22", 0x6d),
    ("F23", 0x6e), ("F24", 0x76),
    ("PrintScreen", 0xe037), ("ScrollLock", 0x46), ("Insert", 0xe052), ("Home", 0xe047), ("PageUp", 0xe049),
    ("Delete", 0xe053), ("End", 0xe04f), ("PageDown", 0xe051), ("ArrowRight", 0xe04d), ("ArrowLeft", 0xe04b),
    ("ArrowDown", 0xe050), ("ArrowUp", 0xe048),
    ("NumpadDivide", 0xe035), ("NumpadMultiply", 0x37), ("NumpadSubtract", 0x4a), ("NumpadAdd", 0x4e),
    ("NumpadEnter", 0xe01c), ("NumpadDecimal", 0x53), ("NumpadEqual", 0x59), ("NumpadComma", 0x7e),
    ("Numpad0", 0x52), ("Numpad1", 0x4f), ("Numpad2", 0x50), ("Numpad3", 0x51), ("Numpad4", 0x4b), ("Numpad5", 0x4c),
    ("Numpad6", 0x4d), ("Numpad7", 0x47), ("Numpad8", 0x48), ("Numpad9", 0x49),
    ("IntlBackslash", 0x56), ("ContextMenu", 0xe05d), ("AudioVolumeMute", 0xe020), ("AudioVolumeDown", 0xe02e),
    ("AudioVolumeUp", 0xe030), ("IntlRo", 0x73), ("KanaMode", 0x70), ("IntlYen", 0x7d), ("Convert", 0x79),
    ("NonConvert", 0x7b),
    ("ControlLeft", 0x1d), ("ShiftLeft", 0x2a), ("AltLeft", 0x38), ("MetaLeft", 0xe05b),
    ("ControlRight", 0xe01d), ("ShiftRight", 0x36), ("AltRight", 0xe038), ("MetaRight", 0xe05c),
];

/// Keys whose scan codes mean two things; these go by virtual key.
const VIRTUAL: &[(&str, u16)] = &[("Pause", VK_PAUSE), ("NumLock", VK_NUMLOCK)];

const MODIFIERS: [&str; 8] =
    ["ControlLeft", "ShiftLeft", "AltLeft", "MetaLeft", "ControlRight", "ShiftRight", "AltRight", "MetaRight"];

pub fn permission() -> Permission {
    Permission::Granted
}

pub fn ask_permission() -> Permission {
    Permission::Granted
}

pub(crate) fn open(local: mpsc::Sender<Local>) -> Result<Box<dyn Platform>> {
    Ok(Box::new(Windows {
        keys: BTreeSet::new(),
        buttons: BTreeSet::new(),
        wheel: (0.0, 0.0),
        level: integrity(unsafe { GetCurrentProcess() }).unwrap_or(0),
        watcher: Some(Watcher::start(local)?),
    }))
}

struct Windows {
    keys: BTreeSet<KeyCode>,
    buttons: BTreeSet<u8>,
    wheel: (f64, f64),
    level: u32,
    watcher: Option<Watcher>,
}

fn put(inputs: &[INPUT]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(Error::system(format!("Windows did not take the input: {}", std::io::Error::last_os_error())))
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn keyboard(virtual_key: u16, scan: u16, flags: u32) -> INPUT {
    let ki = KEYBDINPUT { wVk: virtual_key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn key_input(key: KeyCode, down: bool) -> Option<INPUT> {
    let up = if down { 0 } else { KEYEVENTF_KEYUP };
    if let Some(virtual_key) = number(VIRTUAL, key) {
        return Some(keyboard(virtual_key, 0, up));
    }
    let scan = number(SCAN, key)?;
    let extended = if scan & 0xff00 == 0xe000 { KEYEVENTF_EXTENDEDKEY } else { 0 };
    Some(keyboard(0, scan & 0xff, KEYEVENTF_SCANCODE | extended | up))
}

fn button_id(button: Button) -> u8 {
    match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::Back => 3,
        Button::Forward => 4,
    }
}

fn button_input(button: u8, down: bool) -> INPUT {
    let (press, release, data) = match button {
        0 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        1 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        2 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        3 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        _ => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    mouse(0, 0, data, if down { press } else { release })
}

impl Injector for Windows {
    fn pointer(&mut self, x: f64, y: f64) -> Result<()> {
        let (width, height) = unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
        let across = |at: f64, side: i32| {
            let side = f64::from(side.max(1));
            ((at.floor().clamp(0.0, side - 1.0) + 0.5) * 65536.0 / side) as i32
        };
        let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        put(&[mouse(across(x, width), across(y, height), 0, flags)])
    }

    fn button(&mut self, b: Button, down: bool) -> Result<()> {
        let button = button_id(b);
        let changed = if down { self.buttons.insert(button) } else { self.buttons.remove(&button) };
        if changed {
            put(&[button_input(button, down)])?;
        }
        Ok(())
    }

    fn wheel(&mut self, dx: f64, dy: f64) -> Result<()> {
        let across = whole(&mut self.wheel.0, dx, f64::from(WHEEL_DELTA));
        let down = whole(&mut self.wheel.1, dy, f64::from(WHEEL_DELTA));
        if down != 0 {
            put(&[mouse(0, 0, -down, MOUSEEVENTF_WHEEL)])?;
        }
        if across != 0 {
            put(&[mouse(0, 0, across, MOUSEEVENTF_HWHEEL)])?;
        }
        Ok(())
    }

    fn key(&mut self, k: KeyCode, down: bool) -> Result<()> {
        let Some(input) = key_input(k, down) else {
            return Ok(());
        };
        if down {
            self.keys.insert(k);
        } else if !self.keys.remove(&k) {
            return Ok(());
        }
        put(&[input])
    }

    fn text(&mut self, s: &str) -> Result<()> {
        let held: Vec<KeyCode> = self.keys.iter().filter(|key| MODIFIERS.contains(&key.name())).copied().collect();
        let mut inputs: Vec<INPUT> = held.iter().filter_map(|key| key_input(*key, false)).collect();
        for c in plain(s).chars() {
            let virtual_key = match c {
                '\n' | '\r' => VK_RETURN,
                '\t' => VK_TAB,
                _ => 0,
            };
            if virtual_key != 0 {
                inputs.push(keyboard(virtual_key, 0, 0));
                inputs.push(keyboard(virtual_key, 0, KEYEVENTF_KEYUP));
                continue;
            }
            for unit in c.encode_utf16(&mut [0; 2]) {
                inputs.push(keyboard(0, *unit, KEYEVENTF_UNICODE));
                inputs.push(keyboard(0, *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
        inputs.extend(held.iter().filter_map(|key| key_input(*key, true)));
        put(&inputs)
    }

    fn release_all(&mut self) {
        let mut inputs: Vec<INPUT> = self.keys.iter().filter_map(|key| key_input(*key, false)).collect();
        inputs.extend(self.buttons.iter().map(|button| button_input(*button, false)));
        self.wheel = (0.0, 0.0);
        if put(&inputs).is_ok() {
            self.keys.clear();
            self.buttons.clear();
        }
    }
}

impl Platform for Windows {
    fn hold(&mut self) -> Option<Hold> {
        if !on_own_desktop() {
            return Some(Hold::Locked);
        }
        higher_in_front(self.level).then_some(Hold::HigherRights)
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        self.release_all();
        self.watcher.take();
    }
}

/// The lock screen, the sign-in and the question for administrator rights sit
/// on a desktop of their own. This program never goes there.
fn on_own_desktop() -> bool {
    let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
    if desktop.is_null() {
        return false;
    }
    let mut name = [0u16; 64];
    let mut needed = 0;
    let size = size_of::<[u16; 64]>() as u32;
    let read = unsafe { GetUserObjectInformationW(desktop, UOI_NAME, name.as_mut_ptr().cast(), size, &mut needed) };
    unsafe { CloseDesktop(desktop) };
    let end = name.iter().position(|unit| *unit == 0).unwrap_or(name.len());
    read != 0 && String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case("Default")
}

/// Windows drops input for a window of higher integrity and does not say so,
/// so this has to look.
fn higher_in_front(own: u32) -> bool {
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return false;
    }
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    if handle.is_null() {
        return true;
    }
    let level = integrity(handle);
    unsafe { CloseHandle(handle) };
    level.is_none_or(|level| level > own)
}

fn integrity(process: HANDLE) -> Option<u32> {
    let mut token: HANDLE = null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let mut room = [0u64; 16];
    let mut needed = 0;
    let size = size_of::<[u64; 16]>() as u32;
    let into = room.as_mut_ptr().cast::<c_void>();
    let read = unsafe { GetTokenInformation(token, TokenIntegrityLevel, into, size, &mut needed) };
    unsafe { CloseHandle(token) };
    if read == 0 {
        return None;
    }
    let sid = unsafe { (*room.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid };
    let count = unsafe { *GetSidSubAuthorityCount(sid) };
    Some(unsafe { *GetSidSubAuthority(sid, u32::from(count.checked_sub(1)?)) })
}

static HEARD: Mutex<Option<mpsc::Sender<Local>>> = Mutex::new(None);
static ESCAPE_DOWN: Mutex<bool> = Mutex::new(false);

fn tell(local: Local) {
    if let Some(heard) = &*HEARD.lock().unwrap_or_else(PoisonError::into_inner) {
        let _ = heard.send(local);
    }
}

/// Two low-level hooks on a thread of their own. Input that a program made
/// carries the injected mark and does not count as the person's.
struct Watcher {
    thread: Option<JoinHandle<()>>,
    id: u32,
}

impl Watcher {
    fn start(local: mpsc::Sender<Local>) -> Result<Self> {
        *HEARD.lock().unwrap_or_else(PoisonError::into_inner) = Some(local);
        let (ready, up) = mpsc::channel();
        let thread = thread::Builder::new().name("formremote-watch".into()).spawn(move || unsafe {
            let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), null_mut(), 0);
            let mice = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), null_mut(), 0);
            let both = !keys.is_null() && !mice.is_null();
            let mut message: MSG = std::mem::zeroed();
            PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
            let _ = ready.send(both.then(|| GetCurrentThreadId()));
            if both {
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {}
                tell(Local::Deaf);
            }
            UnhookWindowsHookEx(keys);
            UnhookWindowsHookEx(mice);
        })?;
        match up.recv() {
            Ok(Some(id)) => Ok(Watcher { thread: Some(thread), id }),
            _ => Err(Error::system("Windows did not let formremote notice the person at this computer, so it does not take control.")),
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        *HEARD.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if key.flags & LLKHF_INJECTED == 0 {
            let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let escape = key.vkCode == u32::from(VK_ESCAPE);
            let mut was_down = ESCAPE_DOWN.lock().unwrap_or_else(PoisonError::into_inner);
            let pressed = escape && down && !*was_down;
            if escape {
                *was_down = down;
            }
            tell(if pressed { Local::Escape } else { Local::Other });
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let mouse = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if mouse.flags & LLMHF_INJECTED == 0 {
            tell(Local::Other);
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}
