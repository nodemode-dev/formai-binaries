use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use formremote_proto::{
    limits, Error, FileAnswer, FileCancel, FileChunk, FileDone, FileOffer, Message, Result,
};
use sha2::{Digest, Sha256};

use crate::{clean_name, hex, read_have, reason_text, size_text, Event, Step};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Offered,
    Sending,
    Sent,
    Over,
}

/// One file this side offers.
pub struct Sender {
    offer: FileOffer,
    file: File,
    state: State,
    at: u64,
    hash: Sha256,
    sent: String,
}

impl Sender {
    /// Opens a file that the person on this side picked. `id` must be new in
    /// this session.
    pub fn open(id: u32, path: &Path) -> Result<Self> {
        if !path.metadata()?.is_file() {
            return Err(Error::system("Only a single file can be sent, not a folder or a device."));
        }
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        if size > limits::FILE_SIZE {
            return Err(Error::system(format!(
                "The file is {}. The limit is {}.",
                size_text(size),
                size_text(limits::FILE_SIZE)
            )));
        }
        let name = clean_name(&path.file_name().unwrap_or_default().to_string_lossy());
        Ok(Sender {
            offer: FileOffer { id, name, size },
            file,
            state: State::Offered,
            at: 0,
            hash: Sha256::new(),
            sent: String::new(),
        })
    }

    pub fn offer(&self) -> &FileOffer {
        &self.offer
    }

    pub fn is_over(&self) -> bool {
        self.state == State::Over
    }

    /// Takes the other person's answer. After a yes, call [`Sender::send_next`]
    /// until it has nothing left.
    pub fn answered(&mut self, answer: &FileAnswer) -> Step {
        if answer.id != self.offer.id || self.state != State::Offered {
            return Step::default();
        }
        if !answer.accepted {
            self.state = State::Over;
            let reason = reason_text(answer.reason.as_deref().unwrap_or(""));
            let reason = if reason.is_empty() { "The other person did not take the file.".into() } else { reason };
            return Step::event(Event::Stopped { id: self.offer.id, reason });
        }
        self.state = State::Sending;
        if let Some((bytes, held)) = answer.reason.as_deref().and_then(read_have) {
            if let Err(error) = self.resume(bytes, held) {
                return self.stop(format!("The file could not be read: {error}"));
            }
        }
        Step::event(self.progress())
    }

    fn resume(&mut self, bytes: u64, held: &str) -> std::io::Result<()> {
        if bytes > self.offer.size {
            return Ok(());
        }
        let mut hash = Sha256::new();
        let read = std::io::copy(&mut (&mut self.file).take(bytes), &mut hash)?;
        if read == bytes && hex(hash.clone()) == held {
            self.at = bytes;
            self.hash = hash;
        }
        self.file.seek(SeekFrom::Start(self.at))?;
        Ok(())
    }

    fn progress(&self) -> Event {
        Event::Progress { id: self.offer.id, done: self.at, size: self.offer.size }
    }

    /// The next message of an accepted file, or nothing when it has all gone
    /// out or was never accepted. Call it when the connection has room.
    pub fn send_next(&mut self) -> Step {
        if self.state != State::Sending {
            return Step::default();
        }
        let id = self.offer.id;
        if self.at == self.offer.size {
            self.state = State::Sent;
            self.sent = hex(self.hash.clone());
            let done = FileDone { id, sha256: self.sent.clone() };
            return Step { send: vec![Message::FileDone(done)], events: Vec::new() };
        }
        let want = (self.offer.size - self.at).min(limits::FILE_CHUNK as u64) as usize;
        let mut data = vec![0; want];
        if let Err(error) = self.file.read_exact(&mut data) {
            return self.stop(match error.kind() {
                std::io::ErrorKind::UnexpectedEof => "The file became shorter while it was sent.".into(),
                _ => format!("The file could not be read: {error}"),
            });
        }
        self.hash.update(&data);
        let offset = self.at;
        self.at += want as u64;
        Step { send: vec![Message::FileChunk(FileChunk { id, offset, data })], events: vec![self.progress()] }
    }

    /// The receiver's word that the file is saved, with the hash it worked out.
    pub fn done(&mut self, done: &FileDone) -> Step {
        if done.id != self.offer.id || self.state != State::Sent {
            return Step::default();
        }
        if done.sha256 != self.sent {
            return self.stop("The other side saved something else than what was sent.".into());
        }
        self.state = State::Over;
        Step::event(Event::Sent { id: done.id })
    }

    /// The other side stopped it.
    pub fn cancelled(&mut self, cancel: &FileCancel) -> Step {
        if cancel.id != self.offer.id || cancel.sender || self.state == State::Over {
            return Step::default();
        }
        self.state = State::Over;
        Step::event(Event::Stopped { id: cancel.id, reason: reason_text(&cancel.reason) })
    }

    /// The person on this side stops it.
    pub fn cancel(&mut self) -> Step {
        if self.state == State::Over {
            return Step::default();
        }
        self.stop("The person who sends it stopped.".into())
    }

    fn stop(&mut self, reason: String) -> Step {
        self.state = State::Over;
        let id = self.offer.id;
        Step {
            send: vec![Message::FileCancel(FileCancel { id, sender: true, reason: reason.clone() })],
            events: vec![Event::Stopped { id, reason }],
        }
    }
}
