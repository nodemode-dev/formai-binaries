use std::fmt;

use formremote_proto::Error;

use crate::Refusal;

/// Why a connection did not become a session.
#[derive(Debug)]
pub enum PairError {
    /// The other side does not hold the same code for these two certificates
    /// and this connection.
    WrongCode,
    /// The sharer's side of the proof is false: it does not know the code.
    NotProven,
    Refused(Refusal),
    Version(u16),
    Slow,
    /// The other side closed or left.
    Gone,
    /// Nothing answers at that address.
    Unreachable(std::io::Error),
    Tls(std::io::Error),
    Wire(Error),
}

impl PairError {
    pub fn kind(&self) -> &'static str {
        match self {
            PairError::WrongCode => "wrong-code",
            PairError::NotProven => "not-proven",
            PairError::Refused(refusal) => refusal.name(),
            PairError::Version(_) => "version",
            PairError::Slow => "slow",
            PairError::Gone => "gone",
            PairError::Unreachable(_) => "unreachable",
            PairError::Tls(_) => "tls",
            PairError::Wire(_) => "protocol",
        }
    }
}

impl fmt::Display for PairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PairError::WrongCode => {
                f.write_str("The code is not right, or another computer stands between the two. Check the code and the address.")
            }
            PairError::NotProven => {
                f.write_str("The computer that answered does not know the code. Check the address with the person you help.")
            }
            PairError::Refused(refusal) => write!(f, "{refusal}"),
            PairError::Version(version) => {
                write!(f, "The other computer runs another version of the protocol ({version}). Update both.")
            }
            PairError::Slow => f.write_str("The other computer did not answer in time."),
            PairError::Gone => f.write_str("The other computer closed the connection."),
            PairError::Unreachable(error) => {
                write!(f, "No computer that shares was found at this address: {error}")
            }
            PairError::Tls(error) => write!(f, "The secure connection failed: {error}"),
            PairError::Wire(error) => write!(f, "The other computer sent something that is not valid: {error}"),
        }
    }
}

impl std::error::Error for PairError {}

impl From<Error> for PairError {
    fn from(error: Error) -> Self {
        match error {
            Error::Io(error) if error.kind() == std::io::ErrorKind::InvalidData => PairError::Tls(error),
            Error::Io(_) => PairError::Gone,
            other => PairError::Wire(other),
        }
    }
}
