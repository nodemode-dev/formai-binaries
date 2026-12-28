use std::collections::VecDeque;
use std::path::Path;
use std::time::{Duration, Instant};

use formremote_files::{Event, Receiver, Sender, Step as Moved};
use formremote_proto::{encode, limits, Error, FileAnswer, Message, Result, Role};
use serde_json::{json, Value};
use tokio::sync::mpsc::OwnedPermit;

/// How long a question waits. Nobody's answer is a no.
pub const ANSWER_TIME: Duration = Duration::from_secs(60);
const TELL_EVERY: Duration = Duration::from_millis(250);

/// Small messages to send at once, and events for the app.
#[derive(Default)]
pub struct Step {
    pub send: Vec<Message>,
    pub events: Vec<Value>,
}

/// The files of a session, both ways. The sharer numbers its files 1, 3, 5
/// and the viewer 2, 4, 6, so a number says who sends.
pub struct Files {
    first: u32,
    count: u32,
    sending: Vec<Sender>,
    moving: VecDeque<u32>,
    receiver: Receiver,
    told: Option<Instant>,
    until: Instant,
}

impl Files {
    pub fn new(role: Role) -> Self {
        Files {
            first: if role == Role::Share { 1 } else { 2 },
            count: 0,
            sending: Vec::new(),
            moving: VecDeque::new(),
            receiver: Receiver::new(),
            told: None,
            until: Instant::now(),
        }
    }

    fn is_ours(&self, id: u32) -> bool {
        id % 2 == self.first % 2
    }

    fn ours(&mut self, id: u32) -> Option<&mut Sender> {
        self.sending.iter_mut().find(|sender| sender.offer().id == id)
    }

    /// Whether an accepted file has more to send.
    pub fn wants_room(&self) -> bool {
        !self.moving.is_empty()
    }

    /// Whether a question about a file is open for the person here.
    pub fn asks(&self) -> bool {
        self.receiver.question().is_some()
    }

    /// Sends one more piece, the files in turn.
    pub fn next(&mut self, room: OwnedPermit<Vec<u8>>) -> Step {
        let Some(id) = self.moving.pop_front() else { return Step::default() };
        let Some(sender) = self.ours(id) else { return Step::default() };
        let mut moved = sender.send_next();
        let message = moved.send.pop();
        if matches!(message, Some(Message::FileChunk(_))) {
            self.moving.push_back(id);
        }
        if let Some(bytes) = message.and_then(|message| encode(&message).ok()) {
            room.send(bytes);
        }
        self.step(moved)
    }

    pub fn told(&mut self, said: &Value) -> Step {
        let id = said["id"].as_u64().and_then(|id| u32::try_from(id).ok()).unwrap_or(0);
        let done = match said["answer"].as_str() {
            Some("send") => return self.offer(said["path"].as_str().unwrap_or("")),
            Some("accept") => self.receiver.accept(id, Path::new(said["folder"].as_str().unwrap_or(""))),
            Some("refuse") => self.receiver.refuse(id),
            _ if self.is_ours(id) => Ok(self.ours(id).map(Sender::cancel).unwrap_or_default()),
            _ => Ok(self.receiver.cancel(id)),
        };
        match done {
            Ok(moved) => self.step(moved),
            Err(error) => fault(&error),
        }
    }

    fn offer(&mut self, path: &str) -> Step {
        if self.sending.len() >= limits::FILES_AT_ONCE {
            return fault(&Error::system("Too many files are on their way. Wait until one is done."));
        }
        let id = self.first + 2 * self.count;
        match Sender::open(id, Path::new(path)) {
            Ok(sender) => {
                self.count += 1;
                let offer = sender.offer().clone();
                self.sending.push(sender);
                let event = json!({ "event": "file-offered", "id": id, "name": offer.name, "size": offer.size });
                Step { send: vec![Message::FileOffer(offer)], events: vec![event] }
            }
            Err(error) => fault(&error),
        }
    }

    pub fn heard(&mut self, message: Message) -> Step {
        let moved = match &message {
            Message::FileOffer(offer) if !self.is_ours(offer.id) => self.receiver.offered(offer),
            Message::FileAnswer(answer) => self.answered(answer),
            Message::FileChunk(chunk) => self.receiver.chunk(chunk),
            Message::FileDone(done) if self.is_ours(done.id) => {
                self.ours(done.id).map(|sender| sender.done(done)).unwrap_or_default()
            }
            Message::FileDone(done) => self.receiver.done(done),
            Message::FileCancel(cancel) if cancel.sender => self.receiver.cancelled(cancel),
            Message::FileCancel(cancel) => {
                self.ours(cancel.id).map(|sender| sender.cancelled(cancel)).unwrap_or_default()
            }
            _ => Moved::default(),
        };
        self.step(moved)
    }

    fn answered(&mut self, answer: &FileAnswer) -> Moved {
        let Some(sender) = self.ours(answer.id) else { return Moved::default() };
        let moved = sender.answered(answer);
        if !moved.events.is_empty() && !sender.is_over() && !self.moving.contains(&answer.id) {
            self.moving.push_back(answer.id);
        }
        moved
    }

    /// When the open question about a file counts as answered with no.
    pub fn until(&self) -> Instant {
        self.until
    }

    /// Nobody answered the open question in time.
    pub fn expire(&mut self) -> Step {
        let Some(id) = self.receiver.question().map(|question| question.id) else { return Step::default() };
        let mut moved = self.receiver.refuse(id).unwrap_or_default();
        moved.events.insert(0, Event::Stopped { id, reason: "Nobody answered in time, so the file was not taken.".into() });
        self.step(moved)
    }

    /// What the end of the session does to a file that has arrived in part, in
    /// words for the person. Ask before [`Files::lost`].
    pub fn unfinished(&self, keep: bool) -> String {
        match self.receiver.unfinished() {
            Some((name, folder)) if keep => format!(
                " {name} had arrived in part. The part is kept in {}, and the same file sent again goes on from there.",
                folder.display()
            ),
            Some((name, _)) => format!(" {name} had not arrived whole, so the part that came was removed."),
            None => String::new(),
        }
    }

    /// The session or the right ended. Events for whatever did not finish.
    /// `keep` says that the connection broke, so that a file can go on later.
    pub fn lost(&mut self, keep: bool) -> Vec<Value> {
        self.moving.clear();
        let mut events = self.receiver.lost(keep).events;
        for sender in self.sending.drain(..).filter(|sender| !sender.is_over()) {
            events.push(Event::Stopped { id: sender.offer().id, reason: "The connection ended.".into() });
        }
        events.iter().map(shown).collect()
    }

    fn step(&mut self, moved: Moved) -> Step {
        self.sending.retain(|sender| !sender.is_over());
        let mut events = Vec::new();
        for event in &moved.events {
            if matches!(event, Event::Ask(_)) {
                self.until = Instant::now() + ANSWER_TIME;
            }
            if matches!(event, Event::Progress { done, size, .. } if done < size) {
                if self.told.is_some_and(|at| at.elapsed() < TELL_EVERY) {
                    continue;
                }
                self.told = Some(Instant::now());
            }
            events.push(shown(event));
        }
        Step { send: moved.send, events }
    }
}

fn fault(error: &Error) -> Step {
    let event = json!({ "event": "error", "kind": "files", "message": error.to_string() });
    Step { send: Vec::new(), events: vec![event] }
}

fn shown(event: &Event) -> Value {
    match event {
        Event::Ask(question) => json!({
            "event": "file-ask",
            "id": question.id,
            "name": question.name,
            "size": question.size,
            "size_text": question.size_text,
            "can_run": question.can_run,
            "seconds": ANSWER_TIME.as_secs(),
        }),
        Event::Begun { id, part } => json!({ "event": "file-begun", "id": id, "path": part.to_string_lossy() }),
        Event::Kept { id, part } => json!({ "event": "file-kept", "id": id, "path": part.to_string_lossy() }),
        Event::Progress { id, done, size } => json!({ "event": "file-progress", "id": id, "done": done, "size": size }),
        Event::Saved(saved) => json!({
            "event": "file-saved",
            "id": saved.id,
            "path": saved.path.to_string_lossy(),
            "size": saved.size,
            "sha256": saved.sha256,
        }),
        Event::Sent { id } => json!({ "event": "file-sent", "id": id }),
        Event::Stopped { id, reason } => json!({ "event": "file-stopped", "id": id, "message": reason }),
    }
}

pub fn ready() -> Result<()> {
    Ok(())
}
