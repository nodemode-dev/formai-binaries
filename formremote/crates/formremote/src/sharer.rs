use std::time::Duration;

use formremote_capture::Capture;
use formremote_proto::{Message, Right, Role};
use formremote_session::{Paired, Rights, Verdict};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::time::{interval, sleep_until, Instant};

use crate::files::{self, Files, ANSWER_TIME};
use crate::hands::{self, FarEscape, Hands};
use crate::link::{Link, Lost, PING_EVERY};
use crate::notice::{Halt, Notice, Shown};
use crate::screen::Screen;
use crate::talk::Talk;
use crate::End;

const NOBODY_ANSWERS: Duration = Duration::from_secs(120);

struct Sharer<'a> {
    talk: &'a mut Talk,
    link: Link,
    rights: Rights,
    notice: Shown,
    capture: Option<Box<dyn Capture>>,
    screen: Option<Screen>,
    hands: Option<Hands>,
    escape: FarEscape,
    files: Files,
    name: String,
    address: String,
    question: u64,
    until: Instant,
    notes: mpsc::Sender<Message>,
    events: mpsc::Sender<Value>,
    failed: mpsc::Sender<(Right, String)>,
}

/// The session on the computer that is being helped. It ends for good when it
/// ends: the code is spent and nothing listens any more.
pub async fn run(paired: Box<Paired>, capture: Box<dyn Capture>, notice: Notice, talk: &mut Talk) -> End {
    let address = paired.address.ip().to_string();
    let name = if paired.name.is_empty() { address.clone() } else { paired.name };
    let link = Link::new(paired.stream);
    let (halt, mut halted) = mpsc::channel(1);
    let escape = FarEscape::default();
    let notice = match notice.show(&format!("{name} ({address})"), escape.clone(), halt) {
        Ok(notice) => notice,
        Err(error) => {
            link.close("ended").await;
            return End::fault("notice", error);
        }
    };
    notice.rights(&[]);
    talk.say(json!({
        "event": "connected",
        "name": name,
        "address": address,
        "fingerprint": paired.fingerprint.to_string(),
    }));
    let (notes, mut noted) = mpsc::channel(64);
    let (events, mut happened) = mpsc::channel(16);
    let (failed, mut failures) = mpsc::channel(4);
    let mut this = Sharer {
        talk,
        link,
        rights: Rights::new(),
        notice,
        capture: Some(capture),
        screen: None,
        hands: None,
        escape,
        files: Files::new(Role::Share),
        name,
        address,
        question: 0,
        until: Instant::now(),
        notes,
        events,
        failed,
    };
    let mut ping = interval(PING_EVERY);
    let started = Instant::now();
    let mut idle_until = started + NOBODY_ANSWERS;
    let mut end = loop {
        let asking = this.rights.open().is_some();
        if !this.rights.given().is_empty() || asking {
            idle_until = Instant::now() + NOBODY_ANSWERS;
        }
        let file_room = this.files.wants_room();
        let step = tokio::select! {
            biased;
            how = halted.recv() => Err(match how {
                Some(Halt::Button) => End::plain("notice", "The session was stopped with the notice."),
                Some(Halt::Escape) => End::plain("escape", "The session was stopped with the Esc key."),
                Some(Halt::Gone) | None =>End::fault("notice", "The notice was taken off the screen, so the session has ended."),
            }),
            said = this.talk.hear() => match said {
                Some(said) => this.told(said).await,
                None => Err(End::stopped()),
            },
            Some(message) = noted.recv() => {
                if this.rights.has(Right::View) { this.link.send(&message).await.map_err(lost) } else { Ok(()) }
            }
            Some(event) = happened.recv() => {
                this.talk.say(event);
                Ok(())
            }
            Some((right, message)) = failures.recv() => {
                this.talk.error(right.name(), message);
                this.take(right).await
            }
            _ = sleep_until(this.until), if asking => this.answer(false).await,
            _ = sleep_until(this.files.until().into()), if this.files.asks() => {
                let step = this.files.expire();
                this.file_step(step).await
            }
            _ = sleep_until(idle_until) => Err(End::plain("nobody", "The other computer did nothing, so the session has ended.")),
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
            Ok(room) = this.link.files.clone().reserve_owned(), if file_room => {
                let step = this.files.next(room);
                this.file_step(step).await
            }
        };
        if let Err(end) = step {
            break end;
        }
    };
    this.hands = None;
    this.screen = None;
    let keep = end.reason == "lost";
    end.message += &this.files.unfinished(keep);
    for event in this.files.lost(keep) {
        this.talk.say(event);
    }
    let Sharer { link, notice, .. } = this;
    link.close(if end.reason == "protocol" { "protocol" } else { "ended" }).await;
    drop(notice);
    end
}

pub fn lost(_: Lost) -> End {
    End::fault("lost", "The connection to the other computer was lost.")
}

pub fn broken(error: formremote_proto::Error) -> End {
    match error {
        formremote_proto::Error::Io(_) => End::fault("lost", "The connection to the other computer was lost."),
        error @ formremote_proto::Error::PictureTooLarge { .. } => {
            End::fault("protocol", format!("The session has ended, because {error}."))
        }
        error => End::fault("protocol", format!("The session has ended, because the other computer broke its rules: {error}")),
    }
}

impl Sharer<'_> {
    async fn told(&mut self, said: Value) -> Result<(), End> {
        let right = serde_json::from_value::<Right>(said["right"].clone()).ok();
        match said["answer"].as_str() {
            Some("stop") => return Err(End::stopped()),
            Some(answer @ ("allow" | "deny")) => {
                if self.rights.open().is_some() && said["id"] == self.question {
                    return self.answer(answer == "allow").await;
                }
                self.talk.error("answer", "That question is not open any more.");
            }
            Some("take") if right.is_some() => {
                if let Some(right) = right {
                    return self.take(right).await;
                }
            }
            Some("send" | "accept" | "refuse" | "cancel") if self.rights.has(Right::Files) => {
                let step = self.files.told(&said);
                return self.file_step(step).await;
            }
            _ => self.talk.error("answer", "That cannot be done now."),
        }
        Ok(())
    }

    async fn heard(&mut self, message: Message) -> Result<(), End> {
        self.link.alive();
        match self.rights.judge(Role::View, &message) {
            Verdict::Pass => {}
            Verdict::Drop => return Ok(()),
            Verdict::Break => {
                let what = message.needs().map_or("sent something out of turn", |right| match right {
                    Right::View => "asked for the screen without being allowed to see it",
                    Right::Control => "tried to control this computer without being allowed to",
                    Right::Files => "tried to exchange files without being allowed to",
                });
                return Err(End::fault("protocol", format!("The session has ended, because the other computer {what}.")));
            }
        }
        match message {
            Message::Ask(right) => return self.asked(right).await,
            Message::Ping(stamp) => return self.link.send(&Message::Pong(stamp)).await.map_err(lost),
            Message::Pong(_) => {}
            Message::Bye(_) => return Err(End::plain("other-side", "The other person ended the session.")),
            Message::PickDisplay(index) => self.screen.iter().for_each(|screen| screen.pick(index)),
            Message::Refresh => self.screen.iter().for_each(Screen::refresh),
            Message::FrameSeen(seq) => self.screen.iter().for_each(|screen| screen.seen(seq)),
            message if message.needs() == Some(Right::Files) => {
                let step = self.files.heard(message);
                return self.file_step(step).await;
            }
            message => {
                let shown = self.screen.as_ref().and_then(Screen::shown);
                if let (Some(hands), Some(shown)) = (&self.hands, shown) {
                    if !hands.act(message, &shown) {
                        return Err(End::fault("protocol", "The session has ended, because too much input came at once."));
                    }
                }
            }
        }
        Ok(())
    }

    async fn asked(&mut self, right: Right) -> Result<(), End> {
        let can = match right {
            Right::View => Ok(()),
            Right::Control => hands::ready(),
            Right::Files => files::ready(),
        };
        if can.is_err() || !self.rights.ask(right) {
            if let Err(error) = can {
                self.talk.error(right.name(), error);
            }
            return self.link.send(&Message::Answer { right, given: false }).await.map_err(lost);
        }
        self.question += 1;
        self.until = Instant::now() + ANSWER_TIME;
        self.hold();
        self.talk.say(json!({
            "event": "ask",
            "id": self.question,
            "right": right,
            "name": self.name,
            "address": self.address,
            "seconds": ANSWER_TIME.as_secs(),
        }));
        Ok(())
    }

    /// Nobody may answer a question on this screen from the other computer, so
    /// input rests while one is open.
    fn hold(&self) {
        if let Some(hands) = &self.hands {
            hands.hold(self.rights.open().is_some() || self.files.asks());
        }
    }

    async fn answer(&mut self, given: bool) -> Result<(), End> {
        let Some(right) = self.rights.open() else { return Ok(()) };
        self.rights.answer(given);
        self.hold();
        self.notice.rights(&self.rights.given());
        self.talk.say(json!({ "event": "right", "right": right, "given": given }));
        self.link.send(&Message::Answer { right, given }).await.map_err(lost)?;
        if given {
            if let Err(error) = self.start(right) {
                self.talk.error(right.name(), error);
                return self.take(right).await;
            }
        }
        Ok(())
    }

    fn start(&mut self, right: Right) -> formremote_proto::Result<()> {
        let (tell, mut told) = mpsc::channel::<String>(1);
        let failed = self.failed.clone();
        tokio::spawn(async move {
            if let Some(message) = told.recv().await {
                let _ = failed.send((right, message)).await;
            }
        });
        match right {
            Right::View => {
                let capture = match self.capture.take() {
                    Some(capture) => capture,
                    None => formremote_capture::open()?,
                };
                self.screen = Some(Screen::start(capture, self.link.pictures.clone(), self.notes.clone(), tell));
            }
            Right::Control => {
                self.hands = Some(Hands::start(self.escape.clone(), self.events.clone(), tell)?);
                self.hold();
            }
            Right::Files => {}
        }
        Ok(())
    }

    async fn take(&mut self, right: Right) -> Result<(), End> {
        for right in self.rights.take(right) {
            match right {
                Right::View => self.screen = None,
                Right::Control => self.hands = None,
                Right::Files => {
                    for event in self.files.lost(false) {
                        self.talk.say(event);
                    }
                }
            }
            self.talk.say(json!({ "event": "right", "right": right, "given": false }));
            self.link.send(&Message::Taken(right)).await.map_err(lost)?;
        }
        self.hold();
        self.notice.rights(&self.rights.given());
        Ok(())
    }

    async fn file_step(&mut self, step: files::Step) -> Result<(), End> {
        for event in step.events {
            self.talk.say(event);
        }
        for message in &step.send {
            self.link.send(message).await.map_err(lost)?;
        }
        self.hold();
        Ok(())
    }
}
