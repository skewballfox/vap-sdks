//! Protobuf service calls over CoAP, as in the document "Protobuf calls over CoAP" of the VAP specification.
//!
//! This crate turns calls into bytes and back, and decides what to send again and when. It has no sockets, no clock,
//! no encryption and no heap.
//! `coap-calls-build` generates a [`Method`] for each method of a protobuf contract.
//!
//! The functions here write the part of a CoAP message that OSCORE encrypts: the code, the options and the payload
//! ([RFC 8613, section 5.3](https://www.rfc-editor.org/rfc/rfc8613#section-5.3)).
//! For CoAP without OSCORE, put the message ID and token between the code and the rest.
#![no_std]

pub mod live;
pub mod message;
mod method;
pub mod packet;
pub mod repeat;
mod status;

pub use method::{Direction, Method, Service, Visitor};
pub use packet::Packet;
pub use status::{Code, Status};

/// The buffer is too small for the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooSmall;

/// Writes to the start of a slice.
pub(crate) struct Writer<'a> {
    buf: &'a mut [u8],
    used: usize,
}

impl<'a> Writer<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self {
        Writer { buf, used: 0 }
    }

    pub fn bytes(&mut self, data: &[u8]) -> Result<(), TooSmall> {
        let end = self.used + data.len();
        self.buf.get_mut(self.used..end).ok_or(TooSmall)?.copy_from_slice(data);
        self.used = end;
        Ok(())
    }

    pub fn varint(&mut self, mut n: u64) -> Result<(), TooSmall> {
        while n >= 0x80 {
            self.bytes(&[n as u8 | 0x80])?;
            n >>= 7;
        }
        self.bytes(&[n as u8])
    }

    pub fn message(&mut self, m: &impl micropb::MessageEncode) -> Result<(), TooSmall> {
        m.encode(&mut micropb::PbEncoder::new(&mut *self))
    }

    pub fn used(&self) -> usize {
        self.used
    }
}

impl micropb::PbWrite for Writer<'_> {
    type Error = TooSmall;

    fn pb_write(&mut self, data: &[u8]) -> Result<(), TooSmall> {
        self.bytes(data)
    }
}
