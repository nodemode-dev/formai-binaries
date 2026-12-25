use serde::{Deserialize, Serialize};

use crate::{KeyCode, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

/// Puts input into this computer. One implementation per platform.
///
/// The program calls it only while the right `control` is given and no question
/// is open on the screen. It checks every value first, so a backend sees finite
/// numbers only.
pub trait Injector: Send {
    /// Moves the pointer. `x` and `y` are pixels of the whole desktop, as the
    /// capture counts them: the desktop's top left is 0, 0 and displays keep
    /// their offsets.
    fn pointer(&mut self, x: f64, y: f64) -> Result<()>;

    fn button(&mut self, b: Button, down: bool) -> Result<()>;

    /// Turns the wheel. One notch is 1.0; positive `dy` scrolls the content
    /// down and positive `dx` to the right. A backend keeps fractions of a
    /// notch until they add up when the platform has whole notches only.
    fn wheel(&mut self, dx: f64, dy: f64) -> Result<()>;

    /// Presses or releases a key by its place on the keyboard.
    fn key(&mut self, k: KeyCode, down: bool) -> Result<()>;

    /// Types text whatever the keyboard layout is.
    fn text(&mut self, s: &str) -> Result<()>;

    /// Releases every key and button this injector holds down. Called when
    /// control pauses or ends, and must be safe to call at any time.
    fn release_all(&mut self);
}
