//! Both sides of a live direction: resending, reports and the limit (rules X10 to X13 and X21 to X31).
//!
//! Neither side has a clock or a socket. Times are milliseconds on any clock that does not go backwards. The clock may
//! wrap around after 49 days. After each call, ask `poll` until it returns `None`, then again after `wait`.
//!
//! Message 0 starts the direction and is sent reliably, so the [`Sender`] begins with number 1. The end is also sent
//! reliably, as [`Body::End`](crate::packet::Body::End) with [`Sender::sent`].

use crate::message::Ask;
use crate::packet::Report;
use crate::{TooSmall, Writer};
use micropb::MessageEncode;

/// The longest live message (rule X12).
pub const MAX_LEN: usize = 1100;
/// A report covers this many messages. Older ones are given up.
const WINDOW: u32 = 64;
/// How often to report when nothing is missing.
const REPORT_MS: u32 = 160;
/// How often to report while something is missing.
const REPORT_MISSING_MS: u32 = 40;
/// The shortest time between two reports.
const REPORT_URGENT_MS: u32 = 20;
/// Stop reporting when nothing has arrived for this long.
const REPORT_STOP_MS: u32 = 2000;
/// Do not send the same message again sooner than this.
const RESEND_MS: u32 = 40;
/// Without a report for this long, send only probes.
const SILENT_MS: u32 = 500;
const PROBE_MS: u32 = 160;
const PROBE_MAX_MS: u32 = 1000;
/// Most messages to send in answer to one report.
const BURST: usize = 16;
/// One message in this many asks for a response.
const ASK_EVERY: u32 = 32;

/// The receiving side. It decides what to report, and the application keeps the messages.
#[derive(Debug, Default)]
pub struct Receiver {
    /// One more than the highest number received.
    next: u32,
    missing: u64,
    last_message: Option<u32>,
    last_report: Option<u32>,
    /// Something arrived since the last report.
    fresh: bool,
    urgent: bool,
    limit: Option<u32>,
}

impl Receiver {
    /// Lets the sender send messages up to this number. Raise it as messages are used. To pause the sender, stop
    /// raising it. It never goes down.
    pub fn allow(&mut self, number: u32) {
        if self.limit.is_none_or(|l| number > l) {
            // The sender had reached the limit, so it may be waiting for this.
            self.urgent |= self.limit.is_some_and(|l| self.next > l);
            self.limit = Some(number);
        }
    }

    /// Call for each message, including message 0. Returns false if the application must ignore it: it arrived before,
    /// was given up, or is above the limit.
    pub fn message(&mut self, now: u32, number: u32) -> bool {
        self.last_message = Some(now);
        self.fresh = true;
        if number == u32::MAX || self.limit.is_some_and(|l| number > l) {
            self.urgent = true;
            return false;
        }
        if number >= self.next {
            self.advance(number + 1);
            self.missing &= !1;
            self.urgent |= self.missing != 0 && self.missing.trailing_zeros() == 1;
            return true;
        }
        let bit = self.next - 1 - number;
        let new = bit < WINDOW && self.missing >> bit & 1 == 1;
        if new {
            self.missing &= !(1 << bit);
        } else {
            // The other side repeats itself, so it may have missed our report.
            self.urgent = true;
        }
        new
    }

    /// The sender has finished, after this many messages. Then the last ones can be reported as missing too.
    pub fn end(&mut self, now: u32, sent: u32) {
        self.last_message = Some(now);
        self.fresh = true;
        self.urgent = true;
        if sent > self.next {
            self.advance(sent);
        }
    }

    /// Whether a message with this number can still arrive for the first time.
    pub fn expects(&self, number: u32) -> bool {
        number >= self.next || (self.next - 1 - number < WINDOW && self.missing >> (self.next - 1 - number) & 1 == 1)
    }

    /// Marks everything up to the new `next` as missing.
    fn advance(&mut self, next: u32) {
        let k = next - self.next;
        self.missing = if k < WINDOW { self.missing << k | ((1 << k) - 1) } else { u64::MAX };
        if next < WINDOW {
            self.missing &= (1 << next) - 1;
        }
        self.next = next;
    }

    /// How long until `poll` has a report. `None`: not before something else happens.
    pub fn wait(&self, now: u32) -> Option<u32> {
        if now.wrapping_sub(self.last_message?) > REPORT_STOP_MS {
            return None;
        }
        let every = if self.urgent {
            REPORT_URGENT_MS
        } else if self.missing != 0 {
            REPORT_MISSING_MS
        } else if self.fresh {
            REPORT_MS
        } else {
            return None;
        };
        Some(self.last_report.map_or(0, |t| every.saturating_sub(now.wrapping_sub(t))))
    }

    /// The report to send now.
    pub fn poll(&mut self, now: u32) -> Option<Report> {
        if self.wait(now) != Some(0) {
            return None;
        }
        self.last_report = Some(now);
        (self.urgent, self.fresh) = (false, false);
        Some(Report { next: self.next, missing: self.missing, limit: self.limit })
    }
}

#[derive(Clone, Copy)]
struct Slot<const S: usize> {
    /// 0 means empty, because message 0 is never here.
    number: u32,
    sent: Option<u32>,
    queued: bool,
    len: u16,
    data: [u8; S],
}

/// The sending side. It keeps the last `N` messages, of up to `S` bytes each, so that it can send them again.
pub struct Sender<const N: usize, const S: usize> {
    slots: [Slot<S>; N],
    next: u32,
    last_sent: u32,
    /// When the last report arrived.
    heard: u32,
    /// The highest `next` in a report.
    reported: u32,
    /// Every message below this one was received or given up.
    settled: u32,
    limit: Option<u32>,
    since_ask: u32,
}

/// A message to send now, as a packet with this number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outgoing<'a> {
    pub number: u32,
    pub ask: Ask,
    pub content: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushError {
    /// There is a limit, and every message is still needed. Try again after the next report.
    Full,
    /// The message is longer than `S`.
    TooLong,
}

impl<const N: usize, const S: usize> Sender<N, S> {
    /// Call this when message 0 is sent.
    pub fn new(now: u32) -> Self {
        const { assert!(N > 0 && S <= MAX_LEN, "a live message has at most 1,100 bytes") };
        Sender {
            slots: [Slot { number: 0, sent: None, queued: false, len: 0, data: [0; S] }; N],
            next: 1,
            last_sent: now,
            heard: now,
            reported: 1,
            settled: 1,
            limit: None,
            since_ask: 0,
        }
    }

    /// Allows messages up to this number, as a report does. Use it before the first message, if the contract of the
    /// application says how much the other side can hold.
    pub fn allow(&mut self, number: u32) {
        self.limit = self.limit.max(Some(number));
    }

    /// How many messages were pushed, counting message 0. The end carries this number.
    pub fn sent(&self) -> u32 {
        self.next
    }

    /// The other side has received every message, or given it up.
    pub fn is_settled(&self) -> bool {
        self.settled == self.next
    }

    /// Adds a protobuf message. Without a limit, it replaces the oldest one if there is no room. Returns its number.
    pub fn push(&mut self, now: u32, m: &impl MessageEncode) -> Result<u32, PushError> {
        self.place(now, m.compute_size(), |w| w.message(m))
    }

    /// Adds a message that is encoded already.
    pub fn push_bytes(&mut self, now: u32, content: &[u8]) -> Result<u32, PushError> {
        self.place(now, content.len(), |w| w.bytes(content))
    }

    fn place(
        &mut self,
        now: u32,
        len: usize,
        write: impl FnOnce(&mut Writer) -> Result<(), TooSmall>,
    ) -> Result<u32, PushError> {
        if len > S {
            return Err(PushError::TooLong);
        }
        // The message at the limit is needed too, because it is sent again to ask for a report.
        let oldest = self.next.checked_sub(N as u32);
        if self.next == u32::MAX || self.limit.zip(oldest).is_some_and(|(l, o)| o > 0 && o >= self.settled.min(l)) {
            return Err(PushError::Full);
        }
        if self.reported == self.next {
            // Nothing was waiting for a report, so silence so far means nothing.
            self.heard = now;
        }
        let number = self.next;
        let queued = now.wrapping_sub(self.heard) <= SILENT_MS && self.allowed(number);
        let slot = &mut self.slots[number as usize % N];
        write(&mut Writer::new(&mut slot.data)).map_err(|_| PushError::TooLong)?;
        (slot.number, slot.sent, slot.queued, slot.len) = (number, None, queued, len as u16);
        self.next += 1;
        Ok(number)
    }

    fn allowed(&self, number: u32) -> bool {
        self.limit.is_none_or(|l| number <= l)
    }

    /// The oldest number that can still be here.
    fn oldest(&self) -> u32 {
        self.next.saturating_sub(N as u32).max(1)
    }

    /// Call for each report that arrives.
    pub fn report(&mut self, now: u32, r: Report) {
        if r.next > self.next {
            return;
        }
        self.heard = now;
        self.reported = self.reported.max(r.next);
        self.settled = self.settled.max(r.next.saturating_sub(u64::BITS - r.missing.leading_zeros()));
        if let Some(l) = r.limit {
            self.allow(l);
        }
        let mut left = BURST;
        for number in r.next.saturating_sub(WINDOW).max(self.oldest())..self.next {
            let wanted = number >= r.next || r.missing >> (r.next - 1 - number) & 1 == 1;
            let allowed = self.allowed(number);
            let slot = &mut self.slots[number as usize % N];
            let due = match slot.sent {
                // Sent, and newer than the report: it is probably still on its way.
                Some(_) if number >= r.next => false,
                Some(t) => now.wrapping_sub(t) >= RESEND_MS,
                None => true,
            };
            if wanted && allowed && due && !slot.queued {
                slot.queued = true;
                left -= 1;
                if left == 0 {
                    break;
                }
            }
        }
    }

    fn queued(&self) -> Option<u32> {
        (self.oldest()..self.next).find(|n| self.slots[*n as usize % N].queued)
    }

    /// The message that asks for a report (rule X29): the newest allowed one, or the oldest if none is allowed.
    fn probe(&self) -> Option<u32> {
        let newest = self.next - 1;
        let allowed = self.limit.map_or(newest, |l| l.min(newest));
        (newest > 0).then(|| allowed.max(self.oldest()))
    }

    /// How long until `poll` has something to send. It can be too short, but never too long. `None`: not before
    /// something else happens.
    pub fn wait(&self, now: u32) -> Option<u32> {
        if self.queued().is_some() {
            return Some(0);
        }
        if self.reported >= self.next {
            return None;
        }
        self.probe()?;
        // The longer the silence, the longer the time between probes.
        let every = (now.wrapping_sub(self.heard) / 4).clamp(PROBE_MS, PROBE_MAX_MS);
        Some(every.saturating_sub(now.wrapping_sub(self.last_sent)))
    }

    /// The next message to send now: a new one, a missing one, or a probe that makes the other side report.
    pub fn poll(&mut self, now: u32) -> Option<Outgoing<'_>> {
        if self.wait(now) != Some(0) {
            return None;
        }
        let number = self.queued().or_else(|| self.probe())?;
        self.last_sent = now;
        self.since_ask += 1;
        let ask = if self.since_ask == ASK_EVERY {
            self.since_ask = 0;
            Ask::Response
        } else {
            Ask::Nothing
        };
        let allowed = self.allowed(number);
        let slot = &mut self.slots[number as usize % N];
        slot.queued = false;
        // The other side ignores one above the limit, so it still has to be sent.
        if allowed {
            slot.sent = Some(now);
        }
        Some(Outgoing { number, ask, content: &slot.data[..slot.len.into()] })
    }
}
