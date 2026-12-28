//! Puts the helper's pointer, keys and text into this computer.
//!
//! [`open`] gives a [`Control`], which is an [`Injector`] with the rules of the
//! person at this computer in front of it: their own mouse or keyboard pauses
//! the helper, Esc three times ends control, and nothing is typed or clicked
//! while the screen is locked or a password prompt of the system is open.

mod control;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, target_os = "macos"))]
mod typed;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

use std::fmt;
use std::sync::mpsc;

use formremote_proto::{Injector, Result};

pub use control::{Control, Notice, ESCAPES, ESCAPES_WITHIN, PAUSE};

/// Why input is held back although control is given. None of these is worked
/// around: the person at the computer has to act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hold {
    /// The screen is locked, or the system shows its own secure screen.
    Locked,
    /// A password prompt of the system has the keyboard.
    PasswordPrompt,
    /// The window in front runs with higher rights than this program.
    HigherRights,
    /// The system's permission to control this computer was taken back.
    NoPermission,
}

impl fmt::Display for Hold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Hold::Locked => "The screen is locked. Only the person at this computer can unlock it.",
            Hold::PasswordPrompt => "A password is asked for. Only the person at this computer can answer.",
            Hold::HigherRights => "The window in front runs with administrator rights. Only the person at this computer can use it.",
            Hold::NoPermission => "This computer no longer lets formremote control it.",
        })
    }
}

/// Whether this computer lets this program control it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Permission {
    Granted,
    /// The person has to allow it first; `explain` says where.
    Needed { explain: String },
    /// Not on this system; `explain` says why.
    NotDone { explain: String },
}

/// Looks without asking the person anything.
pub fn permission() -> Permission {
    platform::permission()
}

/// Lets the system show its own question where it has one, then looks again.
/// Call it only after the person chose to give control.
pub fn ask_permission() -> Permission {
    platform::ask_permission()
}

/// Starts control of this computer. Drop the [`Control`] to end it; every key
/// and button it holds is released then.
pub fn open() -> Result<(Control, mpsc::Receiver<Notice>)> {
    let (local, heard) = mpsc::channel();
    let platform = platform::open(local)?;
    control::start(platform, heard)
}

/// What a platform's watcher heard from the keyboard and mouse of the person at
/// this computer. Which key it was is never passed on, except for Esc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum Local {
    Escape,
    Other,
    /// The watcher cannot listen any more, so control has to end.
    Deaf,
}

trait Platform: Injector {
    /// Why nothing may be put in right now, if there is a reason.
    fn hold(&mut self) -> Option<Hold>;
}

#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;
#[cfg(target_os = "linux")]
use x11 as platform;

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod platform {
    use formremote_proto::{Error, Result};

    const WHY: &str = "Control of this kind of computer is not available. Viewing still works.";

    pub fn permission() -> crate::Permission {
        crate::Permission::NotDone { explain: WHY.into() }
    }

    pub fn ask_permission() -> crate::Permission {
        permission()
    }

    pub(crate) fn open(_: std::sync::mpsc::Sender<crate::Local>) -> Result<Box<dyn crate::Platform>> {
        Err(Error::NotDone(WHY.into()))
    }
}
