use serde::{Deserialize, Serialize};

use crate::{Button, KeyCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    View,
    Control,
    Files,
}

impl Right {
    pub const ALL: [Right; 3] = [Right::View, Right::Control, Right::Files];

    pub fn name(self) -> &'static str {
        match self {
            Right::View => "view",
            Right::Control => "control",
            Right::Files => "files",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The computer being helped.
    Share,
    /// The computer that helps.
    View,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    pub version: u16,
    pub role: Role,
    pub name: String,
}

/// One display, in pixels of the whole desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Display {
    pub index: u16,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameStart {
    pub seq: u32,
    pub display: u16,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameEnd {
    pub seq: u32,
    /// Milliseconds from the capture to this message, on the sharer's clock.
    pub age_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

/// One changed rectangle of a frame, compressed. Travels as raw bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub seq: u32,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub format: ImageFormat,
    pub data: Vec<u8>,
}

/// Where the sharer's pointer is, in pixels of the display that is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub x: i32,
    pub y: i32,
    pub visible: bool,
}

/// What the sharer's pointer looks like: a PNG with alpha and its hot spot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorShape {
    pub width: u16,
    pub height: u16,
    pub hot_x: u16,
    pub hot_y: u16,
    pub png: Vec<u8>,
}

/// Offers one file. Either side may offer once the right `files` is given.
/// `id` is chosen by the side that sends the file and is unique in the session
/// for that side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileOffer {
    pub id: u32,
    pub name: String,
    pub size: u64,
}

/// The answer of the person who would receive the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileAnswer {
    pub id: u32,
    pub accepted: bool,
    /// Why not, in words, when it was not accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Bytes the receiver holds of the same offer after a broken connection.
    #[serde(default)]
    pub from: u64,
    /// The SHA-256 of those bytes in lower-case hex, there when `from` is not
    /// zero. The sender goes on from there only when its own bytes agree, and
    /// starts at zero otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
}

/// The next bytes of an accepted file, in order. Travels as raw bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChunk {
    pub id: u32,
    pub offset: u64,
    pub data: Vec<u8>,
}

/// Sent by the sender after the last chunk with the SHA-256 of the whole file
/// in lower-case hex, and sent back by the receiver with the hash it worked out
/// once the file is saved. A receiver that finds another hash deletes the file
/// and sends [`FileCancel`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileDone {
    pub id: u32,
    pub sha256: String,
}

/// Stops one transfer, from either side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileCancel {
    pub id: u32,
    /// True when the side that stops it is the one that sends the file.
    pub sender: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Hello(Hello),
    /// The key exchange over the code.
    Exchange(Vec<u8>),
    /// The proof that a side holds the same key.
    Confirm(Vec<u8>),

    /// The viewer asks for one right.
    Ask(Right),
    /// The sharer's person gave or refused a right.
    Answer { right: Right, given: bool },
    /// The sharer took a right back.
    Taken(Right),

    Displays(Vec<Display>),
    PickDisplay(u16),
    FrameStart(FrameStart),
    Tile(Tile),
    FrameEnd(FrameEnd),
    /// The viewer has this frame; the sharer sends at most a few ahead of it.
    FrameSeen(u32),
    /// The viewer wants every tile of the display again.
    Refresh,
    Cursor(Cursor),
    CursorShape(CursorShape),

    /// Where the pointer goes, from 0 to 1 across the display that is shown.
    Pointer { x: f64, y: f64 },
    Button { button: Button, down: bool },
    Wheel { dx: f64, dy: f64 },
    Key { key: KeyCode, down: bool },
    Text(String),
    ReleaseAll,

    FileOffer(FileOffer),
    FileAnswer(FileAnswer),
    FileChunk(FileChunk),
    FileDone(FileDone),
    FileCancel(FileCancel),

    Ping(u64),
    Pong(u64),
    Bye(String),
}

impl Message {
    /// The right the sharer must have given before this message may pass.
    pub fn needs(&self) -> Option<Right> {
        use Message::*;
        match self {
            Displays(_) | PickDisplay(_) | FrameStart(_) | Tile(_) | FrameEnd(_) | FrameSeen(_)
            | Refresh | Cursor(_) | CursorShape(_) => Some(Right::View),
            Pointer { .. } | Button { .. } | Wheel { .. } | Key { .. } | Text(_) | ReleaseAll => Some(Right::Control),
            FileOffer(_) | FileAnswer(_) | FileChunk(_) | FileDone(_) | FileCancel(_) => Some(Right::Files),
            Hello(_) | Exchange(_) | Confirm(_) | Ask(_) | Answer { .. } | Taken(_) | Ping(_) | Pong(_) | Bye(_) => None,
        }
    }

    /// The only side that may send this message, or `None` when both may.
    pub fn sender(&self) -> Option<Role> {
        use Message::*;
        match self {
            Answer { .. } | Taken(_) | Displays(_) | FrameStart(_) | Tile(_) | FrameEnd(_) | Cursor(_)
            | CursorShape(_) => Some(Role::Share),
            Ask(_) | PickDisplay(_) | FrameSeen(_) | Refresh | Pointer { .. } | Button { .. } | Wheel { .. }
            | Key { .. } | Text(_) | ReleaseAll => Some(Role::View),
            _ => None,
        }
    }
}
