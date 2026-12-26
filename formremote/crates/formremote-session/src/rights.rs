use formremote_proto::{Message, Right, Role};

/// Refusals of one right after which it is not asked for again.
pub const DENIALS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    /// The right was taken back while the message was on its way.
    Drop,
    /// The other side does what it was never allowed to do. The session ends.
    Break,
}

#[derive(Default, Clone, Copy)]
struct State {
    given: bool,
    ever: bool,
    denied: u32,
}

/// What the viewer may do. It starts with nothing. Both sides keep one: the
/// sharer's decides, the viewer's keeps an honest viewer from asking twice.
#[derive(Default)]
pub struct Rights {
    states: [State; 3],
    open: Option<Right>,
}

impl Rights {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has(&self, right: Right) -> bool {
        self.states[right as usize].given
    }

    pub fn given(&self) -> Vec<Right> {
        Right::ALL.into_iter().filter(|right| self.has(*right)).collect()
    }

    /// The right a question is open for.
    pub fn open(&self) -> Option<Right> {
        self.open
    }

    /// Opens the question for one right. False when it cannot be asked now:
    /// another question is open, it is given already, control without a view,
    /// or it was refused too often.
    pub fn ask(&mut self, right: Right) -> bool {
        let state = self.states[right as usize];
        let ready = right != Right::Control || self.has(Right::View);
        if self.open.is_some() || state.given || state.denied >= DENIALS || !ready {
            return false;
        }
        self.open = Some(right);
        true
    }

    /// Closes the open question. Returns the right it was about.
    pub fn answer(&mut self, given: bool) -> Option<Right> {
        let right = self.open.take()?;
        let state = &mut self.states[right as usize];
        state.given = given;
        state.ever |= given;
        state.denied += u32::from(!given);
        Some(right)
    }

    /// Takes a right back. Without the view there is no control either.
    pub fn take(&mut self, right: Right) -> Vec<Right> {
        let gone: Vec<Right> = Right::ALL
            .into_iter()
            .filter(|other| *other == right || (right == Right::View && *other == Right::Control))
            .filter(|other| self.has(*other))
            .collect();
        for right in &gone {
            self.states[*right as usize].given = false;
        }
        gone
    }

    /// Whether a message from the side `from` may pass now.
    pub fn judge(&self, from: Role, message: &Message) -> Verdict {
        if message.sender().is_some_and(|sender| sender != from) {
            return Verdict::Break;
        }
        match message {
            Message::Hello(_) | Message::Exchange(_) | Message::Confirm(_) => return Verdict::Break,
            _ => {}
        }
        match message.needs() {
            None => Verdict::Pass,
            Some(right) if self.has(right) => Verdict::Pass,
            Some(right) if self.states[right as usize].ever => Verdict::Drop,
            Some(_) => Verdict::Break,
        }
    }
}
