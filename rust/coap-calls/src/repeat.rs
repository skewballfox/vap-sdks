//! Two ways to stop quickly although packets are lost (rules X32 and X33).

/// When to send the copies of an idempotent single call. Each copy is a new non-confirmable request, and the response
/// to any of them ends the repeating: then drop this.
#[derive(Clone, Copy, Debug)]
pub struct Repeat {
    started: u32,
    last: u32,
    copies: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Send,
    /// Ask again after this many milliseconds.
    Wait(u32),
    GiveUp,
}

impl Repeat {
    const LIMIT_MS: u32 = 10_000;

    pub fn new(now: u32) -> Self {
        Repeat { started: now, last: now, copies: 0 }
    }

    pub fn poll(&mut self, now: u32) -> Next {
        if now.wrapping_sub(self.started) >= Self::LIMIT_MS {
            return Next::GiveUp;
        }
        let wait = match self.copies {
            0 => 0,
            1..=4 => 40,
            n => (40 << (n - 4).min(5)).min(1000),
        };
        match u32::saturating_sub(wait, now.wrapping_sub(self.last)) {
            0 => {
                self.last = now;
                self.copies = self.copies.saturating_add(1);
                Next::Send
            }
            left => Next::Wait(left),
        }
    }
}

/// For a call that this side has ended, while live messages still arrive for it.
#[derive(Clone, Copy, Debug, Default)]
pub struct StatusAgain {
    last: Option<u32>,
}

impl StatusAgain {
    /// Call for each live message. Returns true if the status must be sent again.
    pub fn message(&mut self, now: u32) -> bool {
        let due = self.last.is_none_or(|t| now.wrapping_sub(t) >= 40);
        if due {
            self.last = Some(now);
        }
        due
    }
}
