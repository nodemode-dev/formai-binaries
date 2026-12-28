use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use formremote_proto::{
    limits, Error, FileAnswer, FileCancel, FileChunk, FileDone, FileOffer, Message, Result,
};
use sha2::{Digest, Sha256};

use crate::name::split;
use crate::{can_run, clean_name, hex, reason_text, size_text, Event, Step};

/// What the person is asked before anything is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: u32,
    /// The cleaned name. It is what the file will be called, unless that name
    /// is taken in the chosen folder.
    pub name: String,
    pub size: u64,
    pub size_text: String,
    /// The file is of a kind that can be started. Worth a warning.
    pub can_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub id: u32,
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

struct Incoming {
    question: Question,
    folder: PathBuf,
    part: PathBuf,
    file: File,
    at: u64,
    hash: Sha256,
    first: bool,
}

/// The receiving end of a session. One question and one transfer at a time;
/// further offers wait for their turn.
#[derive(Default)]
pub struct Receiver {
    waiting: VecDeque<Question>,
    current: Option<Incoming>,
    /// The highest number that was offered. A number never comes back, so an
    /// answer cannot reach another file than the one the person was shown.
    last: u32,
}

impl Receiver {
    pub fn new() -> Self {
        Self::default()
    }

    /// The question that is open, if one is.
    pub fn question(&self) -> Option<&Question> {
        if self.current.is_some() {
            None
        } else {
            self.waiting.front()
        }
    }

    /// The name and the folder of a file of which a part has arrived.
    pub fn unfinished(&self) -> Option<(&str, &Path)> {
        self.current.as_ref().filter(|c| c.at > 0).map(|c| (c.question.name.as_str(), c.folder.as_path()))
    }

    pub fn offered(&mut self, offer: &FileOffer) -> Step {
        let refuse = |reason: &str| Step { send: vec![refusal(offer.id, reason)], events: Vec::new() };
        if offer.id <= self.last {
            return refuse("This file was offered already.");
        }
        self.last = offer.id;
        if offer.size > limits::FILE_SIZE {
            return refuse("The file is larger than the limit.");
        }
        if self.waiting.len() >= limits::FILES_AT_ONCE {
            return refuse("Too many files are waiting for an answer.");
        }
        let mut name = clean_name(&offer.name);
        if is_part(&name) {
            name.insert(0, '_');
        }
        let question = Question {
            id: offer.id,
            can_run: can_run(&name),
            name,
            size: offer.size,
            size_text: size_text(offer.size),
        };
        self.waiting.push_back(question);
        if self.waiting.len() == 1 {
            self.ask()
        } else {
            Step::default()
        }
    }

    fn ask(&self) -> Step {
        self.question().map(|q| Step::event(Event::Ask(q.clone()))).unwrap_or_default()
    }

    /// The person takes the file whose question is open, into `folder`.
    /// On an error nothing was answered and the question stays open.
    pub fn accept(&mut self, id: u32, folder: &Path) -> Result<Step> {
        let question = self.open_question(id)?.clone();
        if !folder.is_dir() {
            return Err(Error::system("The folder is not there."));
        }
        let folder = folder.canonicalize()?;
        let incoming = Incoming::open(question, folder)?;
        let from = incoming.at;
        let held = (from > 0).then(|| hex(incoming.hash.clone()));
        let events = vec![Event::Begun { id, part: incoming.part.clone() }, incoming.progress()];
        self.waiting.pop_front();
        self.current = Some(incoming);
        let answer = FileAnswer { id, accepted: true, reason: None, from, held };
        Ok(Step { send: vec![Message::FileAnswer(answer)], events })
    }

    pub fn refuse(&mut self, id: u32) -> Result<Step> {
        self.open_question(id)?;
        self.waiting.pop_front();
        let said = Step { send: vec![refusal(id, "The other person did not take the file.")], events: Vec::new() };
        Ok(said.and(self.ask()))
    }

    fn open_question(&self, id: u32) -> Result<&Question> {
        self.question().filter(|q| q.id == id).ok_or_else(|| Error::system("That file is not being asked about now."))
    }

    pub fn chunk(&mut self, chunk: &FileChunk) -> Step {
        let Some(incoming) = self.current.as_mut().filter(|c| c.question.id == chunk.id) else {
            return Step::default();
        };
        match incoming.write(chunk) {
            Ok(()) => Step::event(incoming.progress()),
            Err(reason) => self.stop(reason),
        }
    }

    /// The sender has sent everything. Checks length and hash, then gives the
    /// file its name. A name that is taken gets a number; nothing is replaced.
    pub fn done(&mut self, done: &FileDone) -> Step {
        let Some(incoming) = self.current.as_mut().filter(|c| c.question.id == done.id) else {
            return Step::default();
        };
        let found = hex(incoming.hash.clone());
        if incoming.at != incoming.question.size {
            return self.stop("The file did not arrive whole.".into());
        }
        if found != done.sha256 {
            return self.stop("The file that arrived is not the file that was sent. It was deleted.".into());
        }
        match incoming.finish() {
            Ok(path) => {
                let size = incoming.question.size;
                self.current = None;
                let saved = Saved { id: done.id, path, size, sha256: found.clone() };
                let said = Step {
                    send: vec![Message::FileDone(FileDone { id: done.id, sha256: found })],
                    events: vec![Event::Saved(saved)],
                };
                said.and(self.ask())
            }
            Err(error) => self.stop(saving(&error)),
        }
    }

    /// The sender stopped it, before or after the answer.
    pub fn cancelled(&mut self, cancel: &FileCancel) -> Step {
        if !cancel.sender {
            return Step::default();
        }
        let reason = reason_text(&cancel.reason);
        self.drop_one(cancel.id, reason)
    }

    /// The person on this side stops a file that is arriving.
    pub fn cancel(&mut self, id: u32) -> Step {
        if self.current.as_ref().is_some_and(|c| c.question.id == id) {
            self.stop("The person who receives it stopped.".into())
        } else {
            Step::default()
        }
    }

    /// The connection broke, or a person ended the session. Only after a
    /// broken connection, `keep`, what has arrived stays in the chosen folder
    /// under its `.part` name, so the same file offered again goes on from
    /// there. Open questions are gone.
    pub fn lost(&mut self, keep: bool) -> Step {
        let mut step = Step::default();
        if let Some(incoming) = self.current.take() {
            let id = incoming.question.id;
            let reason = if keep && incoming.at > 0 {
                let _ = incoming.file.sync_all();
                step.events.push(Event::Kept { id, part: incoming.part });
                "The connection broke. The part that arrived is kept, and the same file sent again goes on from there."
            } else {
                drop(incoming.file);
                let _ = fs::remove_file(&incoming.part);
                "It did not arrive whole, so the part that came was removed."
            };
            step.events.push(Event::Stopped { id, reason: reason.into() });
        }
        for question in self.waiting.drain(..) {
            step.events.push(Event::Stopped { id: question.id, reason: "The connection ended.".into() });
        }
        step
    }

    fn stop(&mut self, reason: String) -> Step {
        let Some(id) = self.current.as_ref().map(|c| c.question.id) else {
            return Step::default();
        };
        let cancel = Message::FileCancel(FileCancel { id, sender: false, reason: reason.clone() });
        Step { send: vec![cancel], events: Vec::new() }.and(self.drop_one(id, reason))
    }

    fn drop_one(&mut self, id: u32, reason: String) -> Step {
        let asked = self.question().map(|q| q.id);
        if let Some(incoming) = self.current.take_if(|c| c.question.id == id) {
            drop(incoming.file);
            let _ = fs::remove_file(&incoming.part);
        } else if let Some(at) = self.waiting.iter().position(|q| q.id == id) {
            self.waiting.remove(at);
        } else {
            return Step::default();
        }
        let stopped = Step::event(Event::Stopped { id, reason });
        if self.question().map(|q| q.id) == asked {
            stopped
        } else {
            stopped.and(self.ask())
        }
    }
}

impl Incoming {
    fn open(question: Question, folder: PathBuf) -> io::Result<Self> {
        let mark = hex(Sha256::new_with_prefix(format!("{}\n{}", question.size, question.name)));
        let part = folder.join(format!("formremote-{}.part", &mark[..16]));
        let mut file = open_part(&part)?;
        let mut hash = Sha256::new();
        let mut at = file.metadata()?.len();
        if at > question.size {
            file.set_len(0)?;
            at = 0;
        }
        at = io::copy(&mut (&mut file).take(at), &mut hash)?;
        file.seek(SeekFrom::Start(at))?;
        Ok(Incoming { question, folder, part, file, at, hash, first: true })
    }

    fn progress(&self) -> Event {
        Event::Progress { id: self.question.id, done: self.at, size: self.question.size }
    }

    fn write(&mut self, chunk: &FileChunk) -> Result<(), String> {
        if self.first && chunk.offset == 0 && self.at > 0 {
            self.file.set_len(0).and_then(|()| self.file.rewind()).map_err(|error| saving(&error))?;
            self.at = 0;
            self.hash = Sha256::new();
        }
        self.first = false;
        if chunk.offset != self.at {
            return Err("A part of the file is missing or came twice.".into());
        }
        if chunk.data.len() as u64 > self.question.size - self.at {
            return Err("More arrived than was offered.".into());
        }
        self.file.write_all(&chunk.data).map_err(|error| saving(&error))?;
        self.hash.update(&chunk.data);
        self.at += chunk.data.len() as u64;
        Ok(())
    }

    fn finish(&self)-> io::Result<PathBuf> {
        self.file.sync_all()?;
        let (stem, ending) = split(&self.question.name);
        for number in 1..10_000 {
            let name = if number == 1 { self.question.name.clone() } else { format!("{stem} ({number}){ending}") };
            let path = self.folder.join(name);
            match self.place(&path) {
                Ok(()) => return Ok(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(ErrorKind::AlreadyExists, "every name for it is taken"))
    }

    /// Both ways fail when the name is taken, also by a link that leads
    /// nowhere, so there is no moment in which a file could be replaced.
    fn place(&self,path: &Path) -> io::Result<()> {
        match fs::hard_link(&self.part, path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => return Err(error),
            Err(_) => {
                let mut to = OpenOptions::new().write(true).create_new(true).open(path)?;
                let mut from = &self.file;
                from.rewind()?;
                if let Err(error) = io::copy(&mut from, &mut to).and_then(|_| to.sync_all()) {
                    drop(to);
                    let _ = fs::remove_file(path);
                    return Err(error);
                }
            }
        }
        let _ = fs::remove_file(&self.part);
        Ok(())
    }
}

/// The names this crate keeps for unfinished files; a finished one never has one.
fn is_part(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("formremote-") && name.ends_with(".part")
}

fn open_part(part: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    match options.clone().create_new(true).open(part) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        opened => return opened,
    }
    if fs::symlink_metadata(part)?.is_file() {
        return options.open(part);
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, "something else has the name of the unfinished file"))
}

fn refusal(id: u32, reason: &str) -> Message {
    Message::FileAnswer(FileAnswer { id, accepted: false, reason: Some(reason.into()), from: 0, held: None })
}

fn saving(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::StorageFull => "There is no room left on the disk.".into(),
        ErrorKind::PermissionDenied => "The folder cannot be written to.".into(),
        _ => format!("The file could not be saved: {error}"),
    }
}
