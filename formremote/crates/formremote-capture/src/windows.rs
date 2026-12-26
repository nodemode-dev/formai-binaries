use formremote_proto::{Error, Result};

use crate::Capture;

pub fn open() -> Result<Box<dyn Capture>> {
    Err(Error::NotDone(
        "Sharing this screen is not made for Windows yet. This computer can still help another one.".into(),
    ))
}
