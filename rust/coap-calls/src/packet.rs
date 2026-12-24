//! The packets of a streaming call: call number, message number and kind, content.

use crate::{Status, TooSmall, Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet<'a> {
    /// Chosen by the caller.
    pub call: u32,
    pub body: Body<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body<'a> {
    /// A protobuf message, and its position from 0.
    Message { number: u32, content: &'a [u8] },
    /// The sender has finished.
    End { sent: u32 },
    /// Goes the other way: what has arrived.
    Report(Report),
    /// The callee ends the call, or the caller cancels it.
    Status { sent: u32, status: Status<'a> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// One more than the highest message number received.
    pub next: u32,
    /// Bit `i` is set if message `next - 1 - i` is missing.
    pub missing: u64,
    /// The highest message number that the sender may send. `None` means any.
    pub limit: Option<u32>,
}

impl Report {
    /// The numbers of the missing messages, newest first.
    pub fn missing(self) -> impl Iterator<Item = u32> {
        (0..64).filter(move |i| self.missing >> i & 1 == 1).filter_map(move |i| self.next.checked_sub(1 + i))
    }
}

/// The bytes are not a packet of this version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid;

impl<'a> Packet<'a> {
    pub fn decode(mut b: &'a [u8]) -> Result<Self, Invalid> {
        let call = take_varint(&mut b).and_then(|n| n.try_into().ok()).ok_or(Invalid)?;
        let n = take_varint(&mut b).ok_or(Invalid)?;
        let number = (n >> 2).try_into().map_err(|_| Invalid)?;
        let body = match n & 3 {
            0 => Body::Message { number, content: b },
            1 if b.is_empty() => Body::End { sent: number },
            1 => return Err(Invalid),
            2 => {
                let (missing, limit) = b.split_first_chunk().ok_or(Invalid)?;
                Body::Report(Report {
                    next: number,
                    missing: u64::from_be_bytes(*missing),
                    limit: match limit {
                        [] => None,
                        l => Some(u32::from_be_bytes(l.try_into().map_err(|_| Invalid)?)),
                    },
                })
            }
            _ => Body::Status { sent: number, status: Status::decode(b).ok_or(Invalid)? },
        };
        Ok(Packet { call, body })
    }

    pub(crate) fn write(&self, w: &mut Writer) -> Result<(), TooSmall> {
        match self.body {
            Body::Message { number, content } => {
                head(w, self.call, number, 0)?;
                w.bytes(content)
            }
            Body::End { sent } => head(w, self.call, sent, 1),
            Body::Report(r) => {
                head(w, self.call, r.next, 2)?;
                w.bytes(&r.missing.to_be_bytes())?;
                r.limit.map_or(Ok(()), |l| w.bytes(&l.to_be_bytes()))
            }
            Body::Status { sent, status } => {
                head(w, self.call, sent, 3)?;
                w.varint(status.code as u64)?;
                w.bytes(status.text.as_bytes())
            }
        }
    }
}

pub(crate) fn head(w: &mut Writer, call: u32, number: u32, kind: u64) -> Result<(), TooSmall> {
    w.varint(call.into())?;
    w.varint(u64::from(number) << 2 | kind)
}

pub(crate) fn take_varint(b: &mut &[u8]) -> Option<u64> {
    let mut n = 0u64;
    for i in 0..10 {
        let (&x, rest) = b.split_first()?;
        *b = rest;
        // The tenth byte has room for one bit.
        if i == 9 && x > 1 {
            return None;
        }
        n |= u64::from(x & 0x7f) << (7 * i);
        if x < 0x80 {
            return Some(n);
        }
    }
    None
}
