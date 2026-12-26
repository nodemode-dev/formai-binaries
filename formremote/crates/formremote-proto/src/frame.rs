use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::message::*;
use crate::{limits, Button, Error, KeyCode, Result};

/// Four bytes of body length, big endian, then one byte of kind.
pub const HEADER_LEN: usize = 5;

const HELLO: u8 = 1;
const EXCHANGE: u8 = 2;
const CONFIRM: u8 = 3;
const ASK: u8 = 10;
const ANSWER: u8 = 11;
const TAKEN: u8 = 12;
const DISPLAYS: u8 = 20;
const PICK_DISPLAY: u8 = 21;
const FRAME_START: u8 = 22;
const TILE: u8 = 23;
const FRAME_END: u8 = 24;
const FRAME_SEEN: u8 = 25;
const REFRESH: u8 = 26;
const CURSOR: u8 = 27;
const CURSOR_SHAPE: u8 = 28;
const POINTER: u8 = 40;
const BUTTON: u8 = 41;
const WHEEL: u8 = 42;
const KEY: u8 = 43;
const TEXT: u8 = 44;
const RELEASE_ALL: u8 = 45;
const FILE_OFFER: u8 = 60;
const FILE_ANSWER: u8 = 61;
const FILE_CHUNK: u8 = 62;
const FILE_DONE: u8 = 63;
const FILE_CANCEL: u8 = 64;
const PING: u8 = 80;
const PONG: u8 = 81;
const BYE: u8 = 82;

const TILE_HEAD: usize = 13;
const SHAPE_HEAD: usize = 8;
const CHUNK_HEAD: usize = 12;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerBody {
    right: Right,
    given: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PointerBody {
    x: f64,
    y: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ButtonBody {
    button: Button,
    down: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WheelBody {
    dx: f64,
    dy: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyBody {
    key: KeyCode,
    down: bool,
}

/// The longest body a kind may have, or an error for a kind there is not.
pub fn body_limit(kind: u8) -> Result<usize> {
    Ok(match kind {
        HELLO | EXCHANGE | CONFIRM => limits::HANDSHAKE_BODY,
        TILE => TILE_HEAD + limits::TILE_BODY,
        CURSOR_SHAPE => SHAPE_HEAD + limits::CURSOR_BODY,
        FILE_CHUNK => CHUNK_HEAD + limits::FILE_CHUNK,
        REFRESH | RELEASE_ALL => 0,
        FRAME_SEEN => 4,
        PICK_DISPLAY => 2,
        PING | PONG => 8,
        ASK | ANSWER | TAKEN | DISPLAYS | FRAME_START | FRAME_END | CURSOR | POINTER | BUTTON | WHEEL | KEY | TEXT
        | FILE_OFFER | FILE_ANSWER | FILE_DONE | FILE_CANCEL | BYE => limits::CONTROL_BODY,
        other => return Err(Error::UnknownKind(other)),
    })
}

/// Reads a header and refuses a body longer than its kind allows, before
/// anything is allocated for it.
pub fn parse_header(header: [u8; HEADER_LEN]) -> Result<(u8, usize)> {
    let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let kind = header[4];
    let limit = body_limit(kind)?;
    if length > limit {
        return Err(Error::TooLong { kind, length, limit });
    }
    Ok((kind, length))
}

fn json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|error| Error::malformed(error.to_string()))
}

fn read<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|error| Error::malformed(error.to_string()))
}

fn need(ok: bool, what: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::malformed(what))
    }
}

fn u16_at(body: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([body[at], body[at + 1]])
}

fn u32_at(body: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]])
}

/// The whole message with its header. It refuses to write what [`decode`]
/// would refuse to read.
pub fn encode(message: &Message) -> Result<Vec<u8>> {
    check(message)?;
    let (kind, body) = match message {
        Message::Hello(hello) => (HELLO, json(hello)?),
        Message::Exchange(data) => (EXCHANGE, data.clone()),
        Message::Confirm(data) => (CONFIRM, data.clone()),
        Message::Ask(right) => (ASK, json(right)?),
        Message::Answer { right, given } => (ANSWER, json(&AnswerBody { right: *right, given: *given })?),
        Message::Taken(right) => (TAKEN, json(right)?),
        Message::Displays(displays) => (DISPLAYS, json(displays)?),
        Message::PickDisplay(index) => (PICK_DISPLAY, index.to_be_bytes().to_vec()),
        Message::FrameStart(start) => (FRAME_START, json(start)?),
        Message::Tile(tile) => {
            let mut body = Vec::with_capacity(TILE_HEAD + tile.data.len());
            body.extend(tile.seq.to_be_bytes());
            for value in [tile.x, tile.y, tile.width, tile.height] {
                body.extend(value.to_be_bytes());
            }
            body.push(match tile.format {
                ImageFormat::Png => 0,
                ImageFormat::Jpeg => 1,
            });
            body.extend(&tile.data);
            (TILE, body)
        }
        Message::FrameEnd(end) => (FRAME_END, json(end)?),
        Message::FrameSeen(seq) => (FRAME_SEEN, seq.to_be_bytes().to_vec()),
        Message::Refresh => (REFRESH, Vec::new()),
        Message::Cursor(cursor) => (CURSOR, json(cursor)?),
        Message::CursorShape(shape) => {
            let mut body = Vec::with_capacity(SHAPE_HEAD + shape.png.len());
            for value in [shape.width, shape.height, shape.hot_x, shape.hot_y] {
                body.extend(value.to_be_bytes());
            }
            body.extend(&shape.png);
            (CURSOR_SHAPE, body)
        }
        Message::Pointer { x, y } => (POINTER, json(&PointerBody { x: *x, y: *y })?),
        Message::Button { button, down } => (BUTTON, json(&ButtonBody { button: *button, down: *down })?),
        Message::Wheel { dx, dy } => (WHEEL, json(&WheelBody { dx: *dx, dy: *dy })?),
        Message::Key { key, down } => (KEY, json(&KeyBody { key: *key, down: *down })?),
        Message::Text(text) => (TEXT, json(text)?),
        Message::ReleaseAll => (RELEASE_ALL, Vec::new()),
        Message::FileOffer(offer) => (FILE_OFFER, json(offer)?),
        Message::FileAnswer(answer) => (FILE_ANSWER, json(answer)?),
        Message::FileChunk(chunk) => {
            let mut body = Vec::with_capacity(CHUNK_HEAD + chunk.data.len());
            body.extend(chunk.id.to_be_bytes());
            body.extend(chunk.offset.to_be_bytes());
            body.extend(&chunk.data);
            (FILE_CHUNK, body)
        }
        Message::FileDone(done) => (FILE_DONE, json(done)?),
        Message::FileCancel(cancel) => (FILE_CANCEL, json(cancel)?),
        Message::Ping(stamp) => (PING, stamp.to_be_bytes().to_vec()),
        Message::Pong(stamp) => (PONG, stamp.to_be_bytes().to_vec()),
        Message::Bye(reason) => (BYE, json(reason)?),
    };
    let limit = body_limit(kind)?;
    if body.len() > limit {
        return Err(Error::TooLong { kind, length: body.len(), limit });
    }
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend((body.len() as u32).to_be_bytes());
    out.push(kind);
    out.extend(body);
    Ok(out)
}

/// Reads one body. The caller has read its header with [`parse_header`].
pub fn decode(kind: u8, body: &[u8]) -> Result<Message> {
    let limit = body_limit(kind)?;
    if body.len() > limit {
        return Err(Error::TooLong { kind, length: body.len(), limit });
    }
    let message = match kind {
        HELLO => Message::Hello(read(body)?),
        EXCHANGE => Message::Exchange(body.to_vec()),
        CONFIRM => Message::Confirm(body.to_vec()),
        ASK => Message::Ask(read(body)?),
        ANSWER => {
            let AnswerBody { right, given } = read(body)?;
            Message::Answer { right, given }
        }
        TAKEN => Message::Taken(read(body)?),
        DISPLAYS => Message::Displays(read(body)?),
        PICK_DISPLAY => {
            need(body.len() == 2, "a display number is two bytes")?;
            Message::PickDisplay(u16_at(body, 0))
        }
        FRAME_START => Message::FrameStart(read(body)?),
        TILE => {
            need(body.len() > TILE_HEAD, "a tile holds no picture")?;
            Message::Tile(Tile {
                seq: u32_at(body, 0),
                x: u16_at(body, 4),
                y: u16_at(body, 6),
                width: u16_at(body, 8),
                height: u16_at(body, 10),
                format: match body[12] {
                    0 => ImageFormat::Png,
                    1 => ImageFormat::Jpeg,
                    _ => return Err(Error::malformed("a tile names a picture format there is not")),
                },
                data: body[TILE_HEAD..].to_vec(),
            })
        }
        FRAME_END => Message::FrameEnd(read(body)?),
        FRAME_SEEN => {
            need(body.len() == 4, "a frame number is four bytes")?;
            Message::FrameSeen(u32_at(body, 0))
        }
        REFRESH => Message::Refresh,
        CURSOR => Message::Cursor(read(body)?),
        CURSOR_SHAPE => {
            need(body.len() > SHAPE_HEAD, "a pointer shape holds no picture")?;
            Message::CursorShape(CursorShape {
                width: u16_at(body, 0),
                height: u16_at(body, 2),
                hot_x: u16_at(body, 4),
                hot_y: u16_at(body, 6),
                png: body[SHAPE_HEAD..].to_vec(),
            })
        }
        POINTER => {
            let PointerBody { x, y } = read(body)?;
            Message::Pointer { x, y }
        }
        BUTTON => {
            let ButtonBody { button, down } = read(body)?;
            Message::Button { button, down }
        }
        WHEEL => {
            let WheelBody { dx, dy } = read(body)?;
            Message::Wheel { dx, dy }
        }
        KEY => {
            let KeyBody { key, down } = read(body)?;
            Message::Key { key, down }
        }
        TEXT => Message::Text(read(body)?),
        RELEASE_ALL => Message::ReleaseAll,
        FILE_OFFER => Message::FileOffer(read(body)?),
        FILE_ANSWER => Message::FileAnswer(read(body)?),
        FILE_CHUNK => {
            need(body.len() > CHUNK_HEAD, "a file chunk holds nothing")?;
            let mut offset = [0; 8];
            offset.copy_from_slice(&body[4..12]);
            Message::FileChunk(FileChunk {
                id: u32_at(body, 0),
                offset: u64::from_be_bytes(offset),
                data: body[CHUNK_HEAD..].to_vec(),
            })
        }
        FILE_DONE => Message::FileDone(read(body)?),
        FILE_CANCEL => Message::FileCancel(read(body)?),
        PING | PONG => {
            let stamp = u64::from_be_bytes(body.try_into().map_err(|_| Error::malformed("a time stamp is eight bytes"))?);
            if kind == PING {
                Message::Ping(stamp)
            } else {
                Message::Pong(stamp)
            }
        }
        BYE => Message::Bye(read(body)?),
        other => return Err(Error::UnknownKind(other)),
    };
    check(&message)?;
    Ok(message)
}

fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn check(message: &Message) -> Result<()> {
    let side = |value: u32| value >= 1 && value <= limits::SIDE;
    match message {
        Message::Displays(displays) => {
            need(!displays.is_empty() && displays.len() <= limits::DISPLAYS, "a list of displays is empty or too long")?;
            need(displays.iter().all(|d| side(d.width) && side(d.height)), "a display has no possible size")
        }
        Message::FrameStart(start) => {
            need(start.width > 0 && start.height > 0, "a frame has no possible size")?;
            if limits::fits_picture(start.width, start.height) {
                Ok(())
            } else {
                Err(Error::PictureTooLarge { width: start.width, height: start.height })
            }
        }
        Message::Tile(tile) => need(
            tile.width > 0
                && tile.height > 0
                && u32::from(tile.x) + u32::from(tile.width) <= limits::PICTURE_SIDE
                && u32::from(tile.y) + u32::from(tile.height) <= limits::PICTURE_SIDE,
            "a tile lies outside every possible frame",
        ),
        Message::CursorShape(shape) => need(
            (1..=limits::CURSOR_SIDE).contains(&u32::from(shape.width))
                && (1..=limits::CURSOR_SIDE).contains(&u32::from(shape.height))
                && shape.hot_x < shape.width
                && shape.hot_y < shape.height,
            "a pointer shape has no possible size",
        ),
        Message::Pointer { x, y } => {
            need((0.0..=1.0).contains(x) && (0.0..=1.0).contains(y), "a pointer place lies outside the display")
        }
        Message::Wheel { dx, dy } => {
            need(dx.abs() <= limits::WHEEL && dy.abs() <= limits::WHEEL, "a wheel turn is too large")
        }
        Message::Text(text) => need(
            !text.is_empty() && text.chars().count() <= limits::TEXT_CHARS && !text.contains('\0'),
            "typed text is empty, too long or holds a null",
        ),
        Message::FileOffer(offer) => {
            crate::clean_file_name(&offer.name)?;
            need(offer.size <= limits::FILE_SIZE, "a file is larger than the limit")
        }
        Message::FileChunk(chunk) => need(
            !chunk.data.is_empty()
                && chunk.data.len() <= limits::FILE_CHUNK
                && chunk.offset.checked_add(chunk.data.len() as u64).is_some_and(|end| end <= limits::FILE_SIZE),
            "a file chunk has no possible place",
        ),
        Message::FileAnswer(answer) => need(
            answer.from <= limits::FILE_SIZE
                && (answer.from > 0) == answer.held.is_some()
                && (answer.accepted || answer.from == 0)
                && answer.held.as_deref().is_none_or(is_hash),
            "an answer about a file does not agree with itself",
        ),
        Message::FileDone(done) => {
            need(is_hash(&done.sha256), "a file hash is not a SHA-256 in lower-case hex")
        }
        _ => Ok(()),
    }
}
