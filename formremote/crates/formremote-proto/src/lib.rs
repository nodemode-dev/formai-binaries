//! What the two sides of formremote say to each other: the messages, their
//! length-prefixed framing, the limits, and the trait an input backend fills.

#![forbid(unsafe_code)]

mod error;
mod frame;
mod input;
mod key;
mod message;
mod text;

pub use error::{Error, Result};
pub use frame::{body_limit, decode, encode, parse_header, HEADER_LEN};
pub use input::{Button, Injector};
pub use key::KeyCode;
pub use message::{
    Cursor, CursorShape, Display, FileAnswer, FileCancel, FileChunk, FileDone, FileOffer,
    FrameEnd, FrameStart, Hello, ImageFormat, Message, Right, Role, Tile,
};
pub use text::{clean_file_name, clean_label};

pub const VERSION: u16 = 1;

pub mod limits {
    pub const CONTROL_BODY: usize = 16 * 1024;
    pub const HANDSHAKE_BODY: usize = 1024;
    pub const TILE_BODY: usize = 1024 * 1024;
    pub const CURSOR_BODY: usize = 256 * 1024;
    pub const FILE_CHUNK: usize = 64 * 1024;
    pub const FILE_SIZE: u64 = 2 * 1024 * 1024 * 1024;
    pub const FILES_AT_ONCE: usize = 8;
    pub const TEXT_CHARS: usize = 2048;
    pub const NAME_CHARS: usize = 64;
    pub const FILE_NAME_BYTES: usize = 255;
    /// A display, or a desktop of several: as far as X11 counts.
    pub const SIDE: u32 = 32767;
    /// The longest side and the most pixels of a picture that is sent. A
    /// larger screen is sent smaller. 8K is 7680 x 4320 or 8192 x 4320.
    pub const PICTURE_SIDE: u32 = 8192;
    pub const PICTURE_PIXELS: u32 = 8192 * 4320;

    pub fn fits_picture(width: u32, height: u32) -> bool {
        (1..=PICTURE_SIDE).contains(&width) && (1..=PICTURE_SIDE).contains(&height) && width * height <= PICTURE_PIXELS
    }

    pub const DISPLAYS: usize = 16;
    pub const CURSOR_SIDE: u32 = 256;
    pub const WHEEL: f64 = 100.0;
}
