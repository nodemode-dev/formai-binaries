use std::collections::HashMap;

use formremote_proto::{Error, KeyCode, Result};
use x11rb::protocol::xkb::{ConnectionExt as _, KeySymMap, KeyType, MapPart, NameDetail, VMod, ID};
use x11rb::protocol::xproto::ModMask;
use x11rb::rust_connection::RustConnection;
use xkeysym::{key, Keysym};

use super::failed;

/// The name XKB gives a key for its place. A layout changes what a key means,
/// not this name.
#[rustfmt::skip]
const PLACES: &[(&str, &str)] = &[
    ("KeyA", "AC01"), ("KeyB", "AB05"), ("KeyC", "AB03"), ("KeyD", "AC03"), ("KeyE", "AD03"), ("KeyF", "AC04"),
    ("KeyG", "AC05"), ("KeyH", "AC06"), ("KeyI", "AD08"), ("KeyJ", "AC07"), ("KeyK", "AC08"), ("KeyL", "AC09"),
    ("KeyM", "AB07"), ("KeyN", "AB06"), ("KeyO", "AD09"), ("KeyP", "AD10"), ("KeyQ", "AD01"), ("KeyR", "AD04"),
    ("KeyS", "AC02"), ("KeyT", "AD05"), ("KeyU", "AD07"), ("KeyV", "AB04"), ("KeyW", "AD02"), ("KeyX", "AB02"),
    ("KeyY", "AD06"), ("KeyZ", "AB01"),
    ("Digit1", "AE01"), ("Digit2", "AE02"), ("Digit3", "AE03"), ("Digit4", "AE04"), ("Digit5", "AE05"),
    ("Digit6", "AE06"), ("Digit7", "AE07"), ("Digit8", "AE08"), ("Digit9", "AE09"), ("Digit0", "AE10"),
    ("Enter", "RTRN"), ("Escape", "ESC"), ("Backspace", "BKSP"), ("Tab", "TAB"), ("Space", "SPCE"),
    ("Minus", "AE11"), ("Equal", "AE12"), ("BracketLeft", "AD11"), ("BracketRight", "AD12"),
    ("Backslash", "BKSL"), ("Backslash", "AC12"), ("Semicolon", "AC10"), ("Quote", "AC11"), ("Backquote", "TLDE"),
    ("Comma", "AB08"), ("Period", "AB09"), ("Slash", "AB10"), ("CapsLock", "CAPS"),
    ("F1", "FK01"), ("F2", "FK02"), ("F3", "FK03"), ("F4", "FK04"), ("F5", "FK05"), ("F6", "FK06"),
    ("F7", "FK07"), ("F8", "FK08"), ("F9", "FK09"), ("F10", "FK10"), ("F11", "FK11"), ("F12", "FK12"),
    ("F13", "FK13"), ("F14", "FK14"), ("F15", "FK15"), ("F16", "FK16"), ("F17", "FK17"), ("F18", "FK18"),
    ("F19", "FK19"), ("F20", "FK20"), ("F21", "FK21"), ("F22", "FK22"), ("F23", "FK23"), ("F24", "FK24"),
    ("PrintScreen", "PRSC"), ("ScrollLock", "SCLK"), ("Pause", "PAUS"), ("Insert", "INS"), ("Home", "HOME"),
    ("PageUp", "PGUP"), ("Delete", "DELE"), ("End", "END"), ("PageDown", "PGDN"),
    ("ArrowRight", "RGHT"), ("ArrowLeft", "LEFT"), ("ArrowDown", "DOWN"), ("ArrowUp", "UP"),
    ("NumLock", "NMLK"), ("NumpadDivide", "KPDV"), ("NumpadMultiply", "KPMU"), ("NumpadSubtract", "KPSU"),
    ("NumpadAdd", "KPAD"), ("NumpadEnter", "KPEN"), ("NumpadDecimal", "KPDL"), ("NumpadEqual", "KPEQ"),
    ("Numpad0", "KP0"), ("Numpad1", "KP1"), ("Numpad2", "KP2"), ("Numpad3", "KP3"), ("Numpad4", "KP4"),
    ("Numpad5", "KP5"), ("Numpad6", "KP6"), ("Numpad7", "KP7"), ("Numpad8", "KP8"), ("Numpad9", "KP9"),
    ("NumpadComma", "I129"), ("NumpadComma", "KPPT"),
    ("IntlBackslash", "LSGT"), ("ContextMenu", "COMP"), ("ContextMenu", "MENU"),
    ("AudioVolumeMute", "MUTE"), ("AudioVolumeDown", "VOL-"), ("AudioVolumeUp", "VOL+"),
    ("IntlRo", "AB11"), ("KanaMode", "HKTG"), ("IntlYen", "AE13"), ("Convert", "HENK"), ("NonConvert", "MUHE"),
    ("Lang1", "HNGL"), ("Lang2", "HJCV"),
    ("ControlLeft", "LCTL"), ("ShiftLeft", "LFSH"), ("AltLeft", "LALT"), ("MetaLeft", "LWIN"),
    ("ControlRight", "RCTL"), ("ShiftRight", "RTSH"), ("AltRight", "RALT"), ("MetaRight", "RWIN"),
];

const MODIFIERS: [&str; 8] =
    ["ControlLeft", "ShiftLeft", "AltLeft", "MetaLeft", "ControlRight", "ShiftRight", "AltRight", "MetaRight"];

pub struct Keymap {
    places: HashMap<KeyCode, u8>,
    first: u8,
    keys: Vec<KeySymMap>,
    types: Vec<KeyType>,
    pub shift: u8,
}

impl Keymap {
    pub fn read(conn: &RustConnection) -> Result<Self> {
        let part = MapPart::KEY_TYPES | MapPart::KEY_SYMS;
        let none = VMod::from(0u16);
        let device = ID::USE_CORE_KBD.into();
        let map = conn.xkb_get_map(device, part, MapPart::from(0u16), 0, 0, 0, 0, 0, 0, 0, 0, none, 0, 0, 0, 0, 0, 0);
        let map = map.map_err(failed)?.reply().map_err(failed)?;
        let names = NameDetail::KEY_NAMES | NameDetail::KEY_ALIASES;
        let names = conn.xkb_get_names(device, names).map_err(failed)?.reply().map_err(failed)?;

        let text = |raw: [u8; 4]| String::from_utf8_lossy(&raw).trim_end_matches('\0').to_string();
        let mut by_name = HashMap::new();
        for (at, name) in names.value_list.key_names.unwrap_or_default().iter().enumerate() {
            by_name.entry(text(name.name)).or_insert(names.first_key.saturating_add(at as u8));
        }
        for alias in names.value_list.key_aliases.unwrap_or_default() {
            if let Some(code) = by_name.get(&text(alias.real)).copied() {
                by_name.entry(text(alias.alias)).or_insert(code);
            }
        }
        let mut places = HashMap::new();
        for (key, name) in PLACES {
            if let (Some(key), Some(code)) = (KeyCode::from_name(key), by_name.get(*name)) {
                places.entry(key).or_insert(*code);
            }
        }
        let shift = KeyCode::from_name("ShiftLeft").and_then(|key| places.get(&key)).copied();
        let shift = shift.ok_or_else(|| Error::NotDone("This display has no keyboard that can be controlled.".into()))?;
        Ok(Keymap {
            places,
            first: map.first_key_sym,
            keys: map.map.syms_rtrn.unwrap_or_default(),
            types: map.map.types_rtrn.unwrap_or_default(),
            shift,
        })
    }

    pub fn code(&self, key: KeyCode) -> Option<u8> {
        self.places.get(&key).copied()
    }

    pub fn modifiers(&self) -> impl Iterator<Item = u8> + '_ {
        MODIFIERS.iter().filter_map(|name| self.code(KeyCode::from_name(name)?))
    }

    fn keys(&self) -> impl Iterator<Item = (u8, &KeySymMap)> {
        self.keys.iter().enumerate().map(|(at, key)| (self.first.saturating_add(at as u8), key))
    }

    /// Keys that mean nothing in this layout and are not on any keyboard this
    /// program knows, highest first.
    pub fn free(&self) -> Vec<u8> {
        let mut free: Vec<u8> = self
            .keys()
            .filter(|(code, key)| key.syms.iter().all(|sym| *sym == 0) && !self.places.values().any(|used| used == code))
            .map(|(code, _)| code)
            .collect();
        free.reverse();
        free
    }

    pub fn gives(&self, code: u8, sym: u32) -> bool {
        self.keys().any(|(at, key)| at == code && key.syms.first() == Some(&sym))
    }

    /// Every key that gives Esc without a modifier, wherever the layout put it.
    pub fn escapes(&self) -> Vec<u8> {
        self.keys().filter(|(_, key)| key.syms.first() == Some(&key::Escape)).map(|(code, _)| code).collect()
    }

    /// The key that types a character in the layout that is active, and whether
    /// it needs Shift.
    pub fn find(&self, c: char, group: u8) -> Option<(u8, bool)> {
        let wanted = sym(c);
        [false, true].into_iter().find_map(|shift| {
            self.keys()
                .find(|(_, key)| self.level(key, group, shift).is_some_and(|have| have == wanted || same(have, c)))
                .map(|(code, _)| (code, shift))
        })
    }

    fn level(&self, key: &KeySymMap, group: u8, shift: bool) -> Option<u32> {
        let groups = key.group_info & 0x0f;
        if groups == 0 {
            return None;
        }
        let group = if group < groups {
            group
        } else {
            match key.group_info >> 6 {
                1 => groups - 1,
                2 | 3 => Some((key.group_info >> 4) & 3).filter(|to| *to < groups).unwrap_or(0),
                _ => group % groups,
            }
        };
        let mods = if shift { ModMask::SHIFT } else { ModMask::from(0u8) };
        let kind = self.types.get(usize::from(*key.kt_index.get(usize::from(group))?))?;
        let entry = kind.map.iter().find(|entry| entry.active && entry.mods_mask == mods);
        let level = match (entry, shift) {
            (Some(entry), _) => entry.level,
            (None, false) => 0,
            (None, true) => return None,
        };
        key.syms.get(usize::from(group) * usize::from(key.width) + usize::from(level)).copied()
    }
}

/// Keypad keys give the same characters but change with Num Lock.
fn same(have: u32, c: char) -> bool {
    !(key::KP_Space..=key::KP_9).contains(&have) && have != key::KP_Equal && Keysym::new(have).key_char() == Some(c)
}

pub fn sym(c: char) -> u32 {
    match c {
        '\n' | '\r' => key::Return,
        '\t' => key::Tab,
        c => Keysym::from_char(c).raw(),
    }
}
