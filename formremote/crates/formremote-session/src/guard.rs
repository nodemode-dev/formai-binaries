use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Tries one address has before it is refused for as long as this sharing lasts.
pub const PER_ADDRESS: u32 = 3;
/// Tries all addresses have together before the sharing ends.
pub const TOTAL: u32 = 10;
/// Connections that may be on their way to a session at the same time.
pub const MAX_WAITING: usize = 4;
const FIRST_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Too soon after a wrong code.
    Wait,
    /// This address used up its tries.
    Blocked,
    /// All tries are used up; the sharing has ended.
    Locked,
    /// Somebody else is connected.
    Busy,
}

impl Refusal {
    pub fn name(self) -> &'static str {
        match self {
            Refusal::Wait => "wait",
            Refusal::Blocked => "blocked",
            Refusal::Locked => "locked",
            Refusal::Busy => "busy",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Refusal::Wait, Refusal::Blocked, Refusal::Locked, Refusal::Busy].into_iter().find(|r| r.name() == name)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Refusal::Wait => "A wrong code was given a moment ago. Wait a few seconds and try again.",
            Refusal::Blocked => "Too many wrong codes came from this computer. The other person has to share again.",
            Refusal::Locked => "Too many wrong codes were given, so the sharing has ended.",
            Refusal::Busy => "Somebody else is connected to that computer.",
        })
    }
}

/// Counts tries. A try is charged before the sharer answers it and given back
/// only when the code was right, so leaving early or trying many at once does
/// not win a free guess.
#[derive(Default)]
pub struct Guard {
    tries: HashMap<IpAddr, (u32, Instant)>,
    total: u32,
    taken: bool,
}

impl Guard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn charge(&mut self, ip: IpAddr, now: Instant) -> Result<(), Refusal> {
        if self.taken {
            return Err(Refusal::Busy);
        }
        if self.locked() {
            return Err(Refusal::Locked);
        }
        let (count, until) = self.tries.get(&ip).copied().unwrap_or((0, now));
        if count >= PER_ADDRESS {
            return Err(Refusal::Blocked);
        }
        if now < until {
            return Err(Refusal::Wait);
        }
        self.tries.insert(ip, (count + 1, now + FIRST_WAIT * 2u32.pow(count)));
        self.total += 1;
        Ok(())
    }

    /// The code was right. Nobody else can be the one; false when somebody was
    /// faster.
    pub fn take(&mut self) -> bool {
        !std::mem::replace(&mut self.taken, true)
    }

    /// Whether somebody gave the right code.
    pub fn taken(&self) -> bool {
        self.taken
    }

    pub fn locked(&self) -> bool {
        !self.taken && self.total >= TOTAL
    }

    /// Tries left before the sharing ends.
    pub fn left(&self) -> u32 {
        TOTAL.saturating_sub(self.total)
    }
}
