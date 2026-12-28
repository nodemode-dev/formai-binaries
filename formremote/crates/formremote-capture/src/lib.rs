//! This computer's screen: read it, find what changed, compress that.

#![deny(unsafe_op_in_unsafe_fn)]

mod changes;
mod compress;
mod macos;
mod shrink;
mod wayland;
mod windows;
#[cfg(target_os = "linux")]
mod x11;

pub use changes::{Changes, Rect};
pub use compress::{compress, compress_cursor, picture_size};
pub use shrink::{sent_size, shrink};

use formremote_proto::{Cursor, CursorShape, Display, Result};

/// Pixels as blue, green, red and one byte nobody reads, rows without gaps.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    pub const BYTES: usize = 4;

    pub fn stride(&self) -> usize {
        self.width as usize * Self::BYTES
    }

    pub fn row(&self, rect: Rect, y: u32) -> &[u8] {
        let start = (rect.y + y) as usize * self.stride() + rect.x as usize * Self::BYTES;
        &self.pixels[start..start + rect.width as usize * Self::BYTES]
    }
}

/// Reads the screen. One implementation per platform; one is used by one
/// thread at a time.
pub trait Capture: Send {
    /// The displays that are on now, never empty.
    fn displays(&mut self) -> Result<Vec<Display>>;

    /// Which display [`Capture::grab`] reads. The first is read until told.
    fn pick(&mut self, index: u16) -> Result<()>;

    /// Reads the display into `into`, or returns false when the platform knows
    /// that nothing changed since the last call. `whole` reads it anyway.
    fn grab(&mut self, into: &mut Picture, whole: bool) -> Result<bool>;

    /// Where the pointer is on the display that is read, and what it looks like
    /// when that changed since the last call.
    fn cursor(&mut self) -> Result<(Cursor, Option<CursorShape>)>;
}

/// The capture of this computer, or in words why there is none.
pub fn open() -> Result<Box<dyn Capture>> {
    if cfg!(target_os = "macos") {
        return macos::open();
    }
    if cfg!(target_os = "windows") {
        return windows::open();
    }
    if wayland::is_session() {
        return wayland::open();
    }
    #[cfg(target_os = "linux")]
    return x11::open();
    #[cfg(not(target_os = "linux"))]
    Err(formremote_proto::Error::NotDone("Sharing the screen is not made for this system.".into()))
}
