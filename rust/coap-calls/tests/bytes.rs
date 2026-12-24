//! Checks the bytes against the tables of the specification, written out by hand.

use coap_calls::message::{self, Ask, Route, To};
use coap_calls::packet::{Body, Report};
use coap_calls::{Code, Packet, Status, TooSmall};
use coap_message::{MessageOption, ReadableMessage};
use coap_message_implementations::inmemory::Message;

fn written(p: Packet) -> Vec<u8> {
    let mut b = [0; 100];
    let n = message::packet(To::Callee, Ask::Response, &p, &mut b).unwrap();
    assert_eq!(b[..4], [0x02, 0xb1, b'u', 0xff]);
    assert_eq!(Packet::decode(&b[4..n]), Ok(p));
    b[4..n].to_vec()
}

#[test]
fn packets() {
    let status = Status { code: Code::Cancelled, text: "no" };
    let report = Report { next: 3, missing: 0b10, limit: None };
    for (body, bytes) in [
        (Body::Message { number: 2, content: &[9, 9] }, &[7, 8, 9, 9][..]),
        (Body::End { sent: 40 }, &[7, 0xa1, 0x01]),
        (Body::Report(report), &[7, 14, 0, 0, 0, 0, 0, 0, 0, 2]),
        (Body::Report(Report { limit: Some(258), ..report }), &[7, 14, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 1, 2]),
        (Body::Status { sent: 1, status }, &[7, 7, 1, b'n', b'o']),
    ] {
        assert_eq!(written(Packet { call: 7, body }), bytes);
    }
    written(Packet { call: u32::MAX, body: Body::End { sent: u32::MAX } });
    assert_eq!(report.missing().collect::<Vec<_>>(), [1]);
    // Bits for messages before the first one mean nothing.
    assert_eq!(Report { next: 2, missing: u64::MAX, limit: None }.missing().collect::<Vec<_>>(), [1, 0]);
}

#[test]
fn bad_packets_are_refused() {
    for b in [
        &[][..],
        &[1],
        &[0x80],
        &[1, 0x80],
        &[1, 1, 0],                                                       // an end with content
        &[1, 2, 0, 0, 0],                                                 // a short report
        &[1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1],                               // a report with part of a limit
        &[1, 3],                                                          // a status with no code
        &[1, 3, 1, 0xff],                                                 // text that is not UTF-8
        &[0xff, 0xff, 0xff, 0xff, 0x1f, 0],                               // a call number above 32 bits
        &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02, 0], // more than 64 bits
    ] {
        assert!(Packet::decode(b).is_err(), "{b:?}");
    }
    // Any other bytes must not panic.
    let mut x = 1u32;
    for n in 0..200_000 {
        let b: [u8; 24] = std::array::from_fn(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        });
        let _ = Packet::decode(&b[..n % 25]);
    }
}

#[test]
fn a_library_reads_the_no_response_option() {
    let mut b = [0; 50];
    let p = Packet { call: 1, body: Body::End { sent: 0 } };
    let n = message::packet(To::Caller, Ask::Nothing, &p, &mut b).unwrap();
    let m = Message::new_from_slice(b[0], &b[1..n]);
    let options: Vec<_> = m.options().map(|o| (o.number(), o.value().to_vec())).collect();
    assert_eq!(options, [(11, b"d".to_vec()), (258, vec![26])]);
    assert_eq!(Packet::decode(m.payload()), Ok(p));
    assert_eq!(message::route(&m, &[]), Route::Packet(To::Caller));
    for size in 0..n {
        assert_eq!(message::packet(To::Caller, Ask::Nothing, &p, &mut b[..size]), Err(TooSmall));
    }
}

#[test]
fn failures() {
    let mut b = [0; 50];
    let status = Status { code: Code::Unimplemented, text: "no such method" };
    let n = message::failure(status, &mut b).unwrap();
    assert_eq!(b[..3], [0xa1, 0xff, 12]); // 5.01
    assert_eq!(Status::decode(&b[2..n]), Some(status));
    // A long text is cut to 128 bytes, and not inside a character.
    let text = "é".repeat(63) + "a" + &"é".repeat(9);
    let mut b = [0; 200];
    let n = message::failure(Status { code: Code::Internal, text: &text }, &mut b).unwrap();
    assert_eq!(Status::decode(&b[2..n]).unwrap().text, &text[..127]);
    assert_eq!(Code::from(16), Code::Unauthenticated);
    assert_eq!(Code::from(99), Code::Unknown);
    for (i, c) in Code::ALL.into_iter().enumerate() {
        assert_eq!(c as usize, i);
    }
}

#[test]
fn routes() {
    let methods = [("a.S", "One"), ("a.S", "Two")];
    let go = |code, options: &[u8]| message::route(&Message::new_from_slice(code, options), &methods);
    assert_eq!(go(2, b"\xb3a.S\x03Two"), Route::Method(1));
    assert_eq!(go(2, b"\xb3a.S\x03Six"), Route::Unknown);
    assert_eq!(go(2, b"\xb3a.S"), Route::Unknown);
    assert_eq!(go(2, b"\xb3a.S\x03Two\x01x"), Route::Unknown);
    assert_eq!(go(2, b"\xb1u\x01u"), Route::Unknown);
    assert_eq!(go(2, b"\xb1u"), Route::Packet(To::Callee));
    assert_eq!(go(2, b""), Route::Unknown);
    assert_eq!(go(1, b"\xb3a.S\x03Two"), Route::WrongCode);
    assert_eq!(go(2, b"\xb3a.S\x03Two\x41q"), Route::BadOption); // 15, Uri-Query
    assert_eq!(go(2, b"\xb3a.S\x03Two\x10"), Route::Method(1)); // 12, Content-Format, can be ignored
}
