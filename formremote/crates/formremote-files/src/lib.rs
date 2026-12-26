//! Files between the two sides of formremote.
//!
//! [`Sender`] offers one file and hands out its chunks. [`Receiver`] asks the
//! person who receives, one file at a time, and saves into the folder that
//! person chose. Both are fed with the protocol's messages and answer with
//! messages to send; neither touches the network and neither ever starts a file.

#![forbid(unsafe_code)]

mod name;
mod receive;
mod send;

use formremote_proto::{clean_label, Message};
use sha2::{Digest, Sha256};

pub use name::{can_run, clean_name, size_text};
pub use receive::{Question, Receiver, Saved};
pub use send::Sender;

/// What happened to a transfer, for the window that shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The person has to answer this one now.
    Ask(Question),
    Progress { id: u32, done: u64, size: u64 },
    /// Received and checked.
    Saved(Saved),
    /// Sent, and the other side has it with the same hash.
    Sent { id: u32 },
    /// Over without a file. `reason` is in words for the person.
    Stopped { id: u32, reason: String },
}

/// Messages to send and events to show, in order.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub send: Vec<Message>,
    pub events: Vec<Event>,
}

impl Step {
    fn event(event: Event) -> Self {
        Step { send: Vec::new(), events: vec![event] }
    }

    fn and(mut self, other: Step) -> Self {
        self.send.extend(other.send);
        self.events.extend(other.events);
        self
    }
}

fn hex(hash: Sha256) -> String {
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The other side's words, fit to be shown: one line, no hidden characters.
fn reason_text(text: &str) -> String {
    let words: Vec<String> = text.split_whitespace().take(60).map(clean_label).filter(|w| !w.is_empty()).collect();
    words.join(" ").chars().take(200).collect()
}

fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `FileAnswer` has no field for a resume, so an accepted answer carries what
/// the receiver holds in `reason`: `have <bytes> <sha256 of those bytes>`.
fn have_text(bytes: u64, sha256: &str) -> String {
    format!("have {bytes} {sha256}")
}

fn read_have(reason: &str) -> Option<(u64, &str)> {
    let mut parts = reason.split(' ');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("have"), Some(bytes), Some(hash), None) if is_hash(hash) => Some((bytes.parse().ok()?, hash)),
        _ => None,
    }
}
