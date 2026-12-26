#[cfg(target_os = "linux")]
mod x11;

use formremote_proto::{Result, Right};
use tokio::sync::mpsc;

use crate::hands::FarEscape;

/// How the person at this computer ended the session without the app.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Halt {
    Button,
    Escape,
    /// The notice can no longer be shown, so nobody may stay connected.
    Gone,
}

/// The notice on this computer's screen. It is there for as long as somebody
/// is connected; without it there is no session.
pub struct Notice {
    #[cfg(target_os = "linux")]
    inner: x11::Notice,
}

impl Notice {
    /// Checks that this computer can show a notice and hear Esc. Nothing is on
    /// the screen yet.
    pub fn open() -> Result<Self> {
        #[cfg(target_os = "linux")]
        return Ok(Notice { inner: x11::Notice::open()? });
        #[cfg(not(target_os = "linux"))]
        Err(formremote_proto::Error::NotDone(
            "The notice that must stay on the screen while somebody is connected is not made for this system yet.".into(),
        ))
    }

    /// Puts the notice on the screen and comes back when it is there.
    /// `far` tells an Esc of the viewer from one of the person here.
    pub fn show(self, who: &str, far: FarEscape, halt: mpsc::Sender<Halt>) -> Result<Shown> {
        #[cfg(target_os = "linux")]
        return Ok(Shown { inner: self.inner.show(who, far, halt)? });
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (who, far.is_recent(), halt);
            Err(formremote_proto::Error::NotDone("No notice can be shown.".into()))
        }
    }
}

/// A notice that is on the screen. Dropping it takes it away.
pub struct Shown {
    #[cfg(target_os = "linux")]
    inner: x11::Shown,
}

impl Shown {
    pub fn rights(&self, given: &[Right]) {
        let mut doing: Vec<&str> = given
            .iter()
            .map(|right| match right {
                Right::View => "sees this screen",
                Right::Control => "controls this computer",
                Right::Files => "can exchange files",
            })
            .collect();
        if doing.is_empty() {
            doing.push("sees nothing and controls nothing yet");
        }
        let mut line = doing.join(", ");
        line[..1].make_ascii_uppercase();
        #[cfg(target_os = "linux")]
        self.inner.say(line);
        #[cfg(not(target_os = "linux"))]
        drop(line);
    }
}
