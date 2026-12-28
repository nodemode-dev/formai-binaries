//! Who may connect and what they may do.
//!
//! Both sides show a certificate made for this one run, over TLS 1.3 only. A
//! one-time code, read from one screen and typed at the other, then proves both
//! certificates and this very connection. After that the viewer has no right at
//! all: each one is asked for, given, and taken back on its own.

#![forbid(unsafe_code)]

mod address;
mod code;
mod error;
mod guard;
mod identity;
mod pair;
mod rights;
mod wire;

pub use address::{is_private, private_addresses};
pub use code::Code;
pub use error::PairError;
pub use guard::{Guard, Refusal, MAX_WAITING, PER_ADDRESS, TOTAL};
pub use identity::{Fingerprint, Identity};
pub use pair::{join, receive, Paired, HANDSHAKE_TIME};
pub use rights::{Rights, Verdict, DENIALS};
pub use wire::{read_message, write_message, Input, Output, Stream};
