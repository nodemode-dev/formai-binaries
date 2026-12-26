use std::time::Duration;

use formremote_capture::picture_size;
use formremote_proto::{clean_label, encode, FrameStart, Message, Right, Role, Tile};
use formremote_session::{join, Code, Identity, PairError, Paired, Refusal, Rights, Verdict};
use serde_json::{json, Value};
use tokio::time::{interval, sleep_until, Instant};

use crate::files::{self, Files};
use crate::link::{Link, Lost, PING_EVERY};
use crate::options::View;
use crate::sharer::{broken, lost};
use crate::talk::Talk;
use crate::window::{Heard, Window};
use crate::End;

const CODES: u32 = 3;
const FRAMES_AHEAD: u32 = 8;

pub async fn run(options: View, talk: &mut Talk) -> End {
    match connect(&options, talk).await {
        Ok(paired) => help(paired, &options, talk).await,
        Err(end) => end,
    }
}

async fn connect(options: &View, talk: &mut Talk) -> Result<Paired, End> {
    let mut left = CODES;
    loop {
        talk.say(json!({ "event": "code", "address": options.address.to_string(), "left": left }));
        let code = loop {
            match talk.hear().await {
                None => return Err(End::stopped()),
                Some(said) if said["answer"] == "stop" => return Err(End::stopped()),
                Some(said) if said["answer"] == "code" => match said["code"].as_str().and_then(Code::parse) {
                    Some(code) => break code,
                    None => {
                        talk.error("code", "A code has nine digits.");
                        talk.say(json!({ "event": "code", "address": options.address.to_string(), "left": left }));
                    }
                },
                Some(_) => talk.error("answer", "The code comes first."),
            }
        };
        let identity = Identity::new().map_err(|error| End::fault("certificate", error))?;
        let joined = tokio::select! {
            joined = join(options.address, &identity, &code, &options.name) => joined,
            said = talk.hear() => match said {
                Some(said) if said["answer"] != "stop" => Err(PairError::Gone),
                _ => return Err(End::stopped()),
            },
        };
        match joined {
            Ok(paired) => return Ok(paired),
            Err(error) => {
                left -= 1;
                let again = matches!(error, PairError::WrongCode | PairError::Refused(Refusal::Wait));
                if !again || left == 0 {
                    return Err(End::fault(error.kind(), error));
                }
                talk.error(error.kind(), error);
            }
        }
    }
}

struct Viewer<'a> {
    talk: &'a mut Talk,
    link: Link,
    rights: Rights,
    window: Window,
    files: Files,
    frame: Option<FrameStart>,
    /// The rest of a frame that began before this window came.
    skip: bool,
    done: u32,
    displays: Option<Message>,
    shape: Option<Message>,
}

async fn help(paired: Paired, options: &View, talk: &mut Talk) -> End {
    let address = paired.address.ip().to_string();
    let name = if paired.name.is_empty() { address.clone() } else { clean_label(&paired.name) };
    talk.say(json!({
        "event": "connected",
        "name": name,
        "address": address,
        "fingerprint": paired.fingerprint.to_string(),
    }));
    let link = Link::new(paired.stream);
    let window = match Window::open(&options.origins).await {
        Ok(window) => window,
        Err(error) => {
            link.close("ended").await;
            return End::fault("window", error);
        }
    };
    talk.say(json!({ "event": "window", "url": window.url() }));
    let mut this = Viewer {
        talk,
        link,
        rights: Rights::new(),
        window,
        files: Files::new(Role::View),
        frame: None,
        skip: false,
        done: 0,
        displays: None,
        shape: None,
    };
    let mut ping = interval(PING_EVERY);
    let started = Instant::now();
    let mut end = match this.ask(Right::View).await {
        Err(end) => end,
        Ok(()) => loop {
            let file_room = this.files.wants_room();
            let step = tokio::select! {
                biased;
                said = this.talk.hear() => match said {
                    Some(said) => this.told(said).await,
                    None => Err(End::stopped()),
                },
                heard = this.window.heard() => this.from_window(heard).await,
                _ = ping.tick() => {
                    if this.link.silent() {
                        Err(lost(Lost))
                    } else {
                        let stamp = started.elapsed().as_millis() as u64;
                        this.link.send(&Message::Ping(stamp)).await.map_err(lost)
                    }
                }
                heard = this.link.heard.recv() => match heard {
                    Some(Ok(message)) => this.heard(message).await,
                    Some(Err(error)) => Err(broken(error)),
                    None => Err(lost(Lost)),
                },
                _ = sleep_until(this.files.until().into()), if this.files.asks() => {
                    let step = this.files.expire();
                    this.file_step(step).await
                }
                Ok(room) = this.link.files.clone().reserve_owned(), if file_room => {
                    let step = this.files.next(room);
                    this.file_step(step).await
                }
            };
            if let Err(end) = step {
                break end;
            }
        },
    };
    let keep = end.reason == "lost";
    end.message += &this.files.unfinished(keep);
    for event in this.files.lost(keep) {
        this.talk.say(event);
    }
    this.window.say(json!({ "type": "ended", "reason": end.reason, "message": end.message }));
    let Viewer { link, window, .. } = this;
    link.close(if end.reason == "protocol" { "protocol" } else { "ended" }).await;
    window.close(Duration::from_millis(300)).await;
    end
}

fn false_picture() -> End {
    End::fault("protocol", "The session has ended, because the other computer sent a picture that is not what it says.")
}

impl Viewer<'_> {
    async fn ask(&mut self, right: Right) -> Result<(), End> {
        if self.rights.ask(right) {
            return self.link.send(&Message::Ask(right)).await.map_err(lost);
        }
        self.talk.error("answer", "That cannot be asked for now.");
        Ok(())
    }

    async fn told(&mut self, said: Value) -> Result<(), End> {
        match said["answer"].as_str() {
            Some("stop") => return Err(End::stopped()),
            Some("ask") => {
                if let Ok(right) = serde_json::from_value(said["right"].clone()) {
                    return self.ask(right).await;
                }
                self.talk.error("answer", "There are three rights: view, control and files.");
            }
            Some("send" | "accept" | "refuse" | "cancel") if self.rights.has(Right::Files) => {
                let step = self.files.told(&said);
                return self.file_step(step).await;
            }
            _ => self.talk.error("answer", "That cannot be done now."),
        }
        Ok(())
    }

    async fn from_window(&mut self, heard: Heard) -> Result<(), End> {
        match heard {
            Heard::Opened => {
                for right in Right::ALL {
                    self.window.say(json!({ "type": "right", "right": right, "given": self.rights.has(right) }));
                }
                if let Some(Message::Displays(displays)) = &self.displays {
                    self.window.say(json!({ "type": "displays", "displays": displays }));
                }
                if let Some(Message::CursorShape(shape)) = &self.shape {
                    self.window.shape(shape);
                }
                self.skip = self.frame.take().is_some() || self.skip;
                self.pass(Message::ReleaseAll).await?;
                if self.rights.has(Right::View) {
                    self.link.send(&Message::FrameSeen(self.done)).await.map_err(lost)?;
                    self.link.send(&Message::Refresh).await.map_err(lost)?;
                }
                Ok(())
            }
            Heard::Closed => self.pass(Message::ReleaseAll).await,
            Heard::Ask(right) => self.ask(right).await,
            Heard::Stop => Err(End::stopped()),
            Heard::Say(message) => self.pass(message).await,
        }
    }

    /// Sends what the window wants when the right for it is there.
    async fn pass(&mut self, message: Message) -> Result<(), End> {
        match self.rights.judge(Role::View, &message) {
            Verdict::Pass if encode(&message).is_ok() => self.link.send(&message).await.map_err(lost),
            _ => Ok(()),
        }
    }

    async fn heard(&mut self, message: Message) -> Result<(), End> {
        self.link.alive();
        match self.rights.judge(Role::Share, &message) {
            Verdict::Pass => {}
            Verdict::Drop => return Ok(()),
            Verdict::Break => {
                return Err(End::fault("protocol", "The session has ended, because the other computer sent something out of turn."))
            }
        }
        match message {
            Message::Answer { right, given } => {
                if self.rights.open() != Some(right) {
                    return Err(End::fault("protocol", "The session has ended, because an answer came to a question nobody asked."));
                }
                self.rights.answer(given);
                self.right(right, given);
                if given && right == Right::View {
                    self.done = 0;
                    self.frame = None;
                    self.skip = true;
                    self.window.start_again();
                }
            }
            Message::Taken(right) => {
                for right in self.rights.take(right) {
                    self.right(right, false);
                    if right == Right::Files {
                        for event in self.files.lost(false) {
                            self.talk.say(event);
                        }
                    }
                }
            }
            Message::Displays(mut displays) => {
                displays.iter_mut().for_each(|display| display.name = clean_label(&display.name));
                self.window.say(json!({ "type": "displays", "displays": displays }));
                self.displays = Some(Message::Displays(displays));
            }
            Message::FrameStart(start) => {
                if start.seq <= self.done || start.seq > self.window.seen().max(self.done).saturating_add(FRAMES_AHEAD) {
                    return Err(false_picture());
                }
                self.window.say(json!({
                    "type": "start",
                    "seq": start.seq,
                    "display": start.display,
                    "width": start.width,
                    "height": start.height,
                }));
                self.frame = Some(start);
                self.skip = false;
            }
            Message::Tile(tile) => {
                let Some(frame) = self.frame else {
                    return if self.skip { Ok(()) } else { Err(false_picture()) };
                };
                if !fits(&tile, &frame) {
                    return Err(false_picture());
                }
                if !self.window.tile(&tile) {
                    return Err(End::fault("window", "The window does not keep up with the picture."));
                }
            }
            Message::FrameEnd(end) => {
                match self.frame.take() {
                    Some(frame) if frame.seq == end.seq => {
                        self.window.say(json!({ "type": "end", "seq": end.seq, "age_ms": end.age_ms }));
                    }
                    None if self.skip => self.skip = false,
                    _ => return Err(false_picture()),
                }
                self.done = self.done.max(end.seq);
            }
            Message::Cursor(cursor) => {
                self.window.say(json!({ "type": "cursor", "x": cursor.x, "y": cursor.y, "visible": cursor.visible }));
            }
            Message::CursorShape(shape) => {
                let size = picture_size(formremote_proto::ImageFormat::Png, &shape.png);
                if size != Some((shape.width.into(), shape.height.into())) {
                    return Err(false_picture());
                }
                self.window.shape(&shape);
                self.shape = Some(Message::CursorShape(shape));
            }
            Message::Ping(stamp) => return self.link.send(&Message::Pong(stamp)).await.map_err(lost),
            Message::Pong(_) => {}
            Message::Bye(_) => return Err(End::plain("other-side", "The other person ended the session.")),
            message => {
                let step = self.files.heard(message);
                return self.file_step(step).await;
            }
        }
        Ok(())
    }

    fn right(&mut self, right: Right, given: bool) {
        self.talk.say(json!({ "event": "right", "right": right, "given": given }));
        self.window.say(json!({ "type": "right", "right": right, "given": given }));
    }

    async fn file_step(&mut self, step: files::Step) -> Result<(), End> {
        for event in step.events {
            self.talk.say(event);
        }
        for message in &step.send {
            self.link.send(message).await.map_err(lost)?;
        }
        Ok(())
    }
}

/// A tile must belong to the frame, lie inside it, and hold a picture of the
/// size it names, before any window decodes it.
fn fits(tile: &Tile, frame: &FrameStart) -> bool {
    tile.seq == frame.seq
        && u32::from(tile.x) + u32::from(tile.width) <= frame.width
        && u32::from(tile.y) + u32::from(tile.height) <= frame.height
        && picture_size(tile.format, &tile.data) == Some((tile.width.into(), tile.height.into()))
}
