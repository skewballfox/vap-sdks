//! Runs both sides of a live direction over a link that loses packets. Everything goes through the real packets.
//! The clock starts just before it wraps around, so every test also covers that.

use coap_calls::live::{PushError, Receiver, Sender};
use coap_calls::message::{self, Ask, To};
use coap_calls::packet::{Body, Report};
use coap_calls::repeat::{Next, Repeat, StatusAgain};
use coap_calls::{Packet, live};
use coap_message::ReadableMessage;
use coap_message_implementations::inmemory::Message;

const START: u32 = u32::MAX - 2000;
const EVERY: u32 = 32;

fn random_loss(percent: u32) -> impl FnMut(u32, bool) -> bool {
    let mut x = 1u32;
    move |_, _| {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        x >> 16 < 65536 * percent / 100
    }
}

struct Run {
    got: Vec<bool>,
    /// Packets in each direction.
    sent: u32,
    reports: u32,
    settled: bool,
}

impl Run {
    fn lost(&self) -> usize {
        self.got.iter().filter(|g| !**g).count()
    }
}

/// Sends `count` messages, one every 32 ms, and then the end. `lost` gets the time and whether it goes to the receiver.
/// The start and the end are never lost, because another layer repeats them.
fn run(count: u32, delay: u32, mut lost: impl FnMut(u32, bool) -> bool) -> Run {
    let mut tx = Sender::<64, 4>::new(START);
    let mut rx = Receiver::default();
    assert!(rx.message(START, 0));
    let mut r = Run { got: vec![false; count as usize + 1], sent: 0, reports: 0, settled: false };
    r.got[0] = true;
    let (mut up, mut down) = (Vec::<(u32, Vec<u8>)>::new(), Vec::<(u32, Vec<u8>)>::new());
    let mut since_ask = 0;
    for t in 0..count * EVERY + 5000 {
        let now = START.wrapping_add(t);
        if t % EVERY == 0 && t / EVERY < count {
            assert_eq!(tx.push_bytes(now, &(t / EVERY + 1).to_be_bytes()), Ok(t / EVERY + 1));
        }
        for (_, b) in down.extract_if(.., |x| x.0 <= t) {
            let Ok(Packet { body: Body::Report(r), .. }) = Packet::decode(&b) else { panic!() };
            tx.report(now, r);
        }
        let wait = tx.wait(now);
        let mut any = false;
        while let Some(o) = tx.poll(now) {
            any = true;
            since_ask = if o.ask == Ask::Response { 0 } else { since_ask + 1 };
            assert!(since_ask < 32, "rule X21");
            r.sent += 1;
            let p = Packet { call: 5, body: Body::Message { number: o.number, content: o.content } };
            let mut b = [0; 64];
            let n = message::packet(To::Callee, o.ask, &p, &mut b).unwrap();
            if !lost(t, true) {
                up.push((t + delay, b[..n].to_vec()));
            }
        }
        assert_eq!(any, wait == Some(0));
        for (_, b) in up.extract_if(.., |x| x.0 <= t) {
            let m = Message::new_from_slice(b[0], &b[1..]);
            let Ok(Packet { body: Body::Message { number, content }, .. }) = Packet::decode(m.payload()) else {
                panic!()
            };
            assert_eq!(content, number.to_be_bytes());
            let expected = rx.expects(number);
            assert_eq!(rx.message(now, number), expected);
            if expected {
                assert!(!r.got[number as usize], "message {number} was given twice");
                r.got[number as usize] = true;
            }
        }
        if t == count * EVERY + delay {
            rx.end(now, tx.sent());
        }
        if let Some(report) = rx.poll(now) {
            r.reports += 1;
            if !lost(t, false) {
                let mut b = [0; 64];
                let p = Packet { call: 5, body: Body::Report(report) };
                let n = message::packet(To::Caller, Ask::Nothing, &p, &mut b).unwrap();
                down.push((t + delay, Message::new_from_slice(b[0], &b[1..n]).payload().to_vec()));
            }
        }
    }
    r.settled = tx.is_settled();
    r
}

#[test]
fn nothing_is_resent_without_loss() {
    let r = run(300, 5, |_, _| false);
    assert_eq!((r.lost(), r.sent, r.settled), (0, 300, true));
    // One report every 160 ms, and a few around the end.
    assert!((60..66).contains(&r.reports), "{}", r.reports);
}

#[test]
fn random_loss_is_repaired() {
    for (percent, delay) in [(10, 5), (10, 50), (30, 5)] {
        let r = run(3000, delay, random_loss(percent));
        assert_eq!(r.lost(), 0, "{percent}% {delay} ms");
        assert!(r.settled);
        assert!(r.sent < 3000 * (100 + 3 * percent) / 100, "{} for {percent}% {delay} ms", r.sent);
    }
}

#[test]
fn outages() {
    // One second is repaired completely, wherever it starts. Also at the beginning, and at the end.
    for from in [0, 3000, 3010, 3100, 299 * EVERY] {
        let r = run(300, 5, |t, _| (from..from + 1000).contains(&t));
        assert_eq!((r.lost(), r.settled), (0, true), "{from}");
    }
    // A longer one loses what no longer fits in the buffer of 64.
    let r = run(400, 5, |t, _| (3000..7000).contains(&t));
    assert!((50..80).contains(&r.lost()), "{}", r.lost());
    assert!(r.got[230..].iter().all(|g| *g));
    // The stream goes on after 20 seconds.
    assert!(run(1200, 5, |t, _| (3000..23000).contains(&t)).got[900..].iter().all(|g| *g));
}

#[test]
fn the_last_messages_are_repaired_after_the_end() {
    // The sender's last three messages are lost, and so are its probes for a while.
    let r = run(100, 5, |t, up| up && (97 * EVERY..100 * EVERY).contains(&t));
    assert_eq!((r.lost(), r.settled), (0, true));
}

#[test]
fn the_sender_stops_when_nobody_answers() {
    // 60 s with no answer: about 16 messages until it notices, and then probes.
    let r = run(1875, 5, |_, up| !up);
    assert!(r.sent < 100, "{}", r.sent);
}

const HOLDS: u32 = 16;

/// The whole answer is ready at once, for a device that holds 16 messages and plays one every 32 ms.
/// Returns how often it had nothing to play, and the time it took.
fn play(count: u32, paused: std::ops::Range<u32>, mut lost: impl FnMut(u32, bool) -> bool) -> (u32, u32) {
    let mut tx = Sender::<64, 4>::new(START);
    let mut rx = Receiver::default();
    tx.allow(HOLDS);
    rx.allow(HOLDS);
    rx.message(START, 0);
    let mut got = vec![false; count as usize + 1];
    let (mut up, mut down) = (Vec::new(), Vec::new());
    let (mut played, mut gaps) = (0, 0);
    for t in 0..count * EVERY * 4 + 20000 {
        let now = START.wrapping_add(t);
        while tx.sent() <= count && tx.push_bytes(now, &[0; 4]).is_ok() {}
        for (_, r) in down.extract_if(.., |x: &mut (u32, Report)| x.0 <= t) {
            tx.report(now, r);
        }
        while let Some(o) = tx.poll(now) {
            if !lost(t, true) {
                up.push((t + 5, o.number));
            }
        }
        for (_, number) in up.extract_if(.., |x| x.0 <= t) {
            assert!(number <= played + HOLDS, "message {number} does not fit: {played} played");
            if rx.message(now, number) {
                got[number as usize] = true;
            }
        }
        if t >= 100 && t % EVERY == 0 && !paused.contains(&t) {
            if got[played as usize + 1] {
                played += 1;
                rx.allow(played + HOLDS);
                if played == count {
                    return (gaps, t);
                }
            } else {
                gaps += 1;
            }
        }
        if let Some(r) = rx.poll(now).filter(|_| !lost(t, false)) {
            down.push((t + 5, r));
        }
    }
    panic!("stopped after {played} of {count} messages");
}

#[test]
fn a_limit_sets_the_speed() {
    let (gaps, took) = play(600, 0..0, |_, _| false);
    assert_eq!(gaps, 0);
    assert!((600 * EVERY..600 * EVERY + 200).contains(&took), "{took}");
}

#[test]
fn a_pause_ends_although_reports_are_lost() {
    // Longer than every time limit.
    assert_eq!(play(600, 3000..13000, |_, _| false).0, 0);
    for lost_for in [100, 1000, 5000] {
        play(600, 3000..6000, |t, up| !up && (5900..6000 + lost_for).contains(&t));
    }
    play(3000, 3000..6000, random_loss(10));
}

/// The sender knows no limit until the first report, and fills its buffer. The receiver has room for `room` messages
/// (if 0, for one from second 1), uses one every 32 ms from second 1, and `lost` packets are lost. Every message must arrive in the end.
fn late_limit(room: u32, sent_before: bool, mut lost: impl FnMut(u32, bool) -> bool) {
    const COUNT: u32 = 200;
    let mut tx = Sender::<8, 4>::new(START);
    let mut rx = Receiver::default();
    rx.allow(room);
    rx.message(START, 0);
    if !sent_before {
        // Pushed after a long silence, so nothing is sent, and the buffer holds only unsent messages.
        tx.push_bytes(START, &[0; 4]).unwrap();
        while tx.poll(START).is_some() {}
        for _ in 0..7 {
            tx.push_bytes(START.wrapping_add(900), &[0; 4]).unwrap();
        }
        assert!(rx.message(START, 1) || room == 0);
    } else {
        for _ in 0..8 {
            tx.push_bytes(START, &[0; 4]).unwrap();
        }
    }
    let mut got = vec![false; COUNT as usize + 1];
    got[1] = !sent_before && room > 0;
    let first = room;
    let room = room.max(1);
    let mut used = 0;
    let mut down = vec![];
    for t in 1..120_000 {
        let now = START.wrapping_add(t);
        for (_, r) in down.extract_if(.., |x: &mut (u32, Report)| x.0 <= t) {
            tx.report(now, r);
            while tx.sent() <= COUNT && tx.push_bytes(now, &[0; 4]).is_ok() {}
        }
        while let Some(o) = tx.poll(now) {
            if !lost(t, true) && rx.message(now, o.number) {
                assert!(o.number <= used + room, "above the limit");
                got[o.number as usize] = true;
            }
        }
        if t == 1000 {
            rx.allow(room);
        }
        if t >= 1000 && t % EVERY == 0 && got[used as usize + 1] {
            used += 1;
            rx.allow(used + room);
            if used == COUNT {
                break;
            }
        }
        if let Some(r) = rx.poll(now).filter(|_| !lost(t, false)) {
            down.push((t + 5, r));
        }
    }
    assert!(used == COUNT, "stopped after {used} with a first limit of {first}, sent before: {sent_before}");
}

#[test]
fn a_limit_that_comes_late_or_is_zero() {
    for room in [0, 1, 2, 5] {
        for sent_before in [true, false] {
            late_limit(room, sent_before, |_, _| false);
            // Every report around the first raise is lost.
            late_limit(room, sent_before, |t, up| !up && (990..3000).contains(&t));
            late_limit(room, sent_before, random_loss(20));
        }
    }
}

#[test]
fn a_message_above_the_limit_only_asks() {
    let mut tx = Sender::<4, 4>::new(0);
    tx.allow(0);
    for _ in 0..4 {
        tx.push_bytes(0, &[0; 4]).unwrap();
    }
    assert_eq!(tx.push_bytes(0, &[0; 4]), Err(PushError::Full));
    assert_eq!(tx.poll(0), None);
    assert_eq!(tx.poll(160).unwrap().number, 1);
    assert_eq!(tx.poll(161), None);
    // Then it is sent as soon as it is allowed.
    tx.report(162, Report { next: 1, missing: 0, limit: Some(1) });
    assert_eq!(tx.poll(162).unwrap().number, 1);
}

#[test]
fn reports_end_and_start_again() {
    let mut rx = Receiver::default();
    rx.message(0, 0);
    rx.message(0, 5);
    let count = |rx: &mut Receiver, t: std::ops::Range<u32>| t.filter(|t| rx.poll(*t).is_some()).count();
    assert_eq!(count(&mut rx, 0..2001), 51);
    assert_eq!(count(&mut rx, 2001..9000), 0);
    rx.message(9000, 5);
    assert!(count(&mut rx, 9000..9100) > 1);
}

#[test]
fn the_end_shows_that_the_last_messages_are_missing() {
    let mut rx = Receiver::default();
    rx.message(0, 0);
    rx.end(0, 4);
    assert_eq!(rx.poll(0).unwrap().missing().collect::<Vec<_>>(), [3, 2, 1]);
}

#[test]
fn a_higher_limit_is_reported_at_once_and_an_old_one_is_ignored() {
    let mut rx = Receiver::default();
    rx.allow(1);
    assert!(rx.message(0, 0) && rx.message(0, 1) && !rx.message(0, 2));
    assert_eq!(rx.poll(0).unwrap().limit, Some(1));
    assert_eq!(rx.poll(30), None);
    rx.allow(2);
    assert_eq!(rx.poll(30).unwrap().limit, Some(2));

    let mut tx = Sender::<64, 4>::new(0);
    tx.report(0, Report { next: 1, missing: 0, limit: Some(3) });
    tx.report(1, Report { next: 1, missing: 0, limit: Some(1) });
    for _ in 0..6 {
        tx.push_bytes(2, &[0; 4]).unwrap();
    }
    let sent: Vec<_> = std::iter::from_fn(|| tx.poll(2).map(|o| o.number)).collect();
    assert_eq!(sent, [1, 2, 3]);
}

#[test]
fn strange_input_does_no_harm() {
    let mut tx = Sender::<4, 4>::new(0);
    assert_eq!(tx.push_bytes(0, &[0; 5]), Err(PushError::TooLong));
    assert_eq!(tx.sent(), 1);
    // A report about messages that were never sent.
    tx.report(0, Report { next: 9, missing: u64::MAX, limit: Some(0) });
    assert_eq!((tx.wait(0), tx.is_settled()), (None, true));
    tx.report(0, Report { next: 0, missing: u64::MAX, limit: None });

    let mut rx = Receiver::default();
    assert!(!rx.message(0, u32::MAX));
    assert!(rx.message(0, u32::MAX - 1));
    rx.end(0, u32::MAX);
    rx.end(0, 0);
    assert!(rx.poll(0).unwrap().missing().count() > 60);

    let mut x = 1u32;
    let mut random = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        // Mostly small numbers, and some of any size.
        if x & 7 == 0 { x } else { x >> 25 }
    };
    let (mut tx, mut rx, mut now) = (Sender::<8, 4>::new(START), Receiver::default(), START);
    for _ in 0..300_000 {
        now = now.wrapping_add(random() & 0xff);
        match random() % 6 {
            0 => _ = tx.push_bytes(now, &[1; 4]),
            1 => tx.report(now, Report { next: random(), missing: random().into(), limit: None }),
            2 => _ = rx.message(now, random()),
            3 => rx.end(now, random()),
            4 => _ = rx.poll(now),
            _ => while tx.poll(now).is_some() {},
        }
    }
}

#[test]
fn copies_are_sent_as_in_rule_x33() {
    let mut r = Repeat::new(START);
    let (mut t, mut sent) = (0, vec![]);
    loop {
        match r.poll(START.wrapping_add(t)) {
            Next::Send => sent.push(t),
            Next::Wait(ms) => t += ms,
            Next::GiveUp => break,
        }
    }
    assert_eq!(sent[..9], [0, 40, 80, 120, 160, 240, 400, 720, 1360]);
    assert!(sent[8..].windows(2).all(|w| w[1] - w[0] == 1000));
    assert_eq!(t / 1000, 10);
}

#[test]
fn the_status_is_repeated_at_most_every_40_ms() {
    let mut s = StatusAgain::default();
    let sent: Vec<_> = (0..100).filter(|t| t % 10 == 0 && s.message(START.wrapping_add(*t))).collect();
    assert_eq!(sent, [0, 40, 80]);
}

#[test]
fn the_longest_message_fits_in_one_packet() {
    let mut tx = Box::new(Sender::<1, { live::MAX_LEN }>::new(0));
    tx.push_bytes(0, &[7; live::MAX_LEN]).unwrap();
    let o = tx.poll(0).unwrap();
    let p = Packet { call: u32::MAX, body: Body::Message { number: u32::MAX, content: o.content } };
    let n = message::packet(To::Callee, Ask::Nothing, &p, &mut [0; 1300]).unwrap();
    assert!(n <= live::MAX_LEN + 17, "{n}");
}

#[test]
fn a_jump_as_long_as_the_window() {
    for (number, missing) in [(63, 62), (64, 63), (65, 63), (1000, 63)] {
        let mut rx = Receiver::default();
        assert!(rx.message(0, 0) && rx.message(0, number));
        let r = rx.poll(0).unwrap();
        assert_eq!((r.next, r.missing().count()), (number + 1, missing), "{number}");
        assert!(r.missing().all(|n| n > 0 && n < number && rx.expects(n)));
    }
}
