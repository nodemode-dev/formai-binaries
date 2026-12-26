use formremote_proto::{Error, Result};

use crate::Capture;

pub fn is_session() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland"))
}

pub fn open() -> Result<Box<dyn Capture>> {
    Err(Error::NotDone(
        "Sharing this screen is not made for Wayland yet. Log in with an X11 session to share, or help another computer from here.".into(),
    ))
}
