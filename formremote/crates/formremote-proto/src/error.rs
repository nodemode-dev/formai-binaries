use std::fmt;

use crate::limits;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug)]
pub enum Error {
    /// A message longer than its kind allows. Nothing was allocated for it.
    TooLong { kind: u8, length: usize, limit: usize },
    /// A message that does not say what its kind must say.
    Malformed(String),
    UnknownKind(u8),
    /// A picture larger than any that is taken. Nothing was made for it.
    PictureTooLarge { width: u32, height: u32 },
    /// This platform or this build cannot do it, in words for the person.
    NotDone(String),
    /// The system said no, or a device went away.
    System(String),
    Io(std::io::Error),
}

impl Error {
    pub fn malformed(what: impl Into<String>) -> Self {
        Error::Malformed(what.into())
    }

    pub fn system(what: impl fmt::Display) -> Self {
        Error::System(what.to_string())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooLong { kind, length, limit } => {
                write!(f, "a message of kind {kind} is {length} bytes long; the limit is {limit}")
            }
            Error::Malformed(what) => write!(f, "a message is not valid: {what}"),
            Error::UnknownKind(kind) => write!(f, "there is no message of kind {kind}"),
            Error::PictureTooLarge { width, height } => write!(
                f,
                "the screen of {width} x {height} pixels that the other computer announced is larger than formremote takes, \
                 which is {} on a side and {} million pixels in all",
                limits::PICTURE_SIDE,
                limits::PICTURE_PIXELS / 1_000_000
            ),
            Error::NotDone(what) |Error::System(what) => f.write_str(what),
            Error::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}
