use formremote_proto::{Error, Result};
use zeroize::Zeroizing;

const DIGITS: usize = 9;

/// Nine digits for one session. It is never written to disk or sent.
#[derive(Clone)]
pub struct Code(Zeroizing<String>);

impl Code {
    pub fn new() -> Result<Self> {
        const SPACE: u32 = 1_000_000_000;
        const FAIR: u32 = u32::MAX - u32::MAX % SPACE;
        loop {
            let mut bytes = [0; 4];
            getrandom::fill(&mut bytes).map_err(Error::system)?;
            let value = u32::from_le_bytes(bytes);
            if value < FAIR {
                return Ok(Code(Zeroizing::new(format!("{:09}", value % SPACE))));
            }
        }
    }

    /// Reads what a person typed. Spaces and hyphens between digits are fine.
    pub fn parse(typed: &str) -> Option<Self> {
        let digits: Zeroizing<String> =
            Zeroizing::new(typed.chars().filter(|c| !c.is_whitespace() && *c != '-').collect());
        (digits.len() == DIGITS && digits.bytes().all(|b| b.is_ascii_digit())).then(|| Code(digits))
    }

    /// The code in groups of three, for the screen.
    pub fn shown(&self) -> String {
        format!("{} {} {}", &self.0[..3], &self.0[3..6], &self.0[6..])
    }

    pub(crate) fn secret(&self) -> &[u8] {
        self.0.as_bytes()
    }
}
