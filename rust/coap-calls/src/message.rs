//! Writes the CoAP messages of calls, and finds out what a received one is.
//!
//! Every function returns the number of bytes written. The first byte is the CoAP code.

use crate::{Method, Packet, Status, TooSmall, Writer, packet};
use coap_message::{MessageOption, ReadableMessage};
use micropb::MessageEncode;

const POST: u8 = 0x02;
/// The specification does not name the code for success yet. 2.04 (Changed) is the usual answer to POST.
pub const SUCCESS: u8 = 0x44;
const URI_PATH: u16 = 11;
const NO_RESPONSE: u16 = 258;
const MARKER: u8 = 0xff;

/// The path for the packets of a call that has started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// `/u`
    Callee,
    /// `/d`
    Caller,
}

/// Whether the other side should answer the CoAP request. This is not about the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Response,
    /// Adds the No-Response option (RFC 7967) for every kind of response.
    Nothing,
}

/// A single call.
pub fn request<M: Method>(m: &M::Request, buf: &mut [u8]) -> Result<usize, TooSmall> {
    const { assert!(!M::STREAMING, "this method streams: use `start`") };
    with_message(M::HEAD, m, buf)
}

/// The answer to a single call.
pub fn response<M: Method>(m: &M::Response, buf: &mut [u8]) -> Result<usize, TooSmall> {
    const { assert!(!M::STREAMING, "this method streams: use `message`") };
    with_message(&[SUCCESS], m, buf)
}

/// The answer to a single call that failed.
pub fn failure(status: Status, buf: &mut [u8]) -> Result<usize, TooSmall> {
    let mut w = Writer::new(buf);
    w.bytes(&[status.code.coap(), MARKER])?;
    w.varint(status.code as u64)?;
    w.bytes(status.text.as_bytes())?;
    Ok(w.used())
}

/// The start of a streaming call, with its first message.
pub fn start<M: Method>(call: u32, first: &M::Request, buf: &mut [u8]) -> Result<usize, TooSmall> {
    const { assert!(M::STREAMING, "this method does not stream: use `request`") };
    let mut w = Writer::new(buf);
    w.bytes(M::HEAD)?;
    w.bytes(&[MARKER])?;
    packet::head(&mut w, call, 0, 0)?;
    w.message(first)?;
    Ok(w.used())
}

/// A later message of a streaming call.
pub fn message(
    to: To,
    ask: Ask,
    call: u32,
    number: u32,
    m: &impl MessageEncode,
    buf: &mut [u8],
) -> Result<usize, TooSmall> {
    let mut w = Writer::new(buf);
    path(&mut w, to, ask)?;
    packet::head(&mut w, call, number, 0)?;
    w.message(m)?;
    Ok(w.used())
}

/// Any packet of a streaming call that has started.
pub fn packet(to: To, ask: Ask, p: &Packet, buf: &mut [u8]) -> Result<usize, TooSmall> {
    let mut w = Writer::new(buf);
    path(&mut w, to, ask)?;
    p.write(&mut w)?;
    Ok(w.used())
}

/// What a received CoAP request is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// `/u` or `/d`: the payload is a packet.
    Packet(To),
    /// The method at this position in the list.
    Method(usize),
    /// Answer with `UNIMPLEMENTED` (rule X8).
    Unknown,
    /// Not a POST. Answer with 4.05.
    WrongCode,
    /// It has an option that must be understood, and is not. Answer with 4.02 (RFC 7252, section 5.4.1).
    BadOption,
}

/// Finds the method of a request. `methods` holds the service and method names that this side has.
pub fn route(m: &impl ReadableMessage, methods: &[(&str, &str)]) -> Route {
    let mut path = [None, None];
    let mut parts = 0;
    for o in m.options() {
        match o.number() {
            URI_PATH => {
                if let Some(p) = path.get_mut(parts) {
                    *p = Some(o);
                }
                parts += 1;
            }
            // Odd numbers are critical.
            n if n % 2 == 1 => return Route::BadOption,
            _ => {}
        }
    }
    if m.code().into() != POST {
        return Route::WrongCode;
    }
    let path = path.each_ref().map(|p| p.as_ref().map_or(&[][..], |o| o.value()));
    match (parts, path) {
        (1, [b"u", _]) => Route::Packet(To::Callee),
        (1, [b"d", _]) => Route::Packet(To::Caller),
        (2, path) => methods
            .iter()
            .position(|(service, name)| path == [service.as_bytes(), name.as_bytes()])
            .map_or(Route::Unknown, Route::Method),
        _ => Route::Unknown,
    }
}

/// CoAP forbids the payload marker if the payload is empty, and a message with only default values is empty.
fn with_message(head: &[u8], m: &impl MessageEncode, buf: &mut [u8]) -> Result<usize, TooSmall> {
    let mut w = Writer::new(buf);
    w.bytes(head)?;
    let before = w.used();
    w.bytes(&[MARKER])?;
    w.message(m)?;
    Ok(if w.used() == before + 1 { before } else { w.used() })
}

fn path(w: &mut Writer, to: To, ask: Ask) -> Result<(), TooSmall> {
    w.bytes(&[POST, (URI_PATH as u8) << 4 | 1, if to == To::Callee { b'u' } else { b'd' }])?;
    if ask == Ask::Nothing {
        // The option number is written as the difference from the one before: 247 = 13 + 234.
        // 26 means: no 2.xx, 4.xx or 5.xx response.
        w.bytes(&[0xd1, (NO_RESPONSE - URI_PATH - 13) as u8, 26])?;
    }
    w.bytes(&[MARKER])
}
