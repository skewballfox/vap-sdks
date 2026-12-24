//! Compares the generated code with bytes that Python's protobuf library made from the examples of the specification.

use coap_calls::message::{self, Ask, Route, To};
use coap_calls::{Direction, Method, Packet, Service, Visitor, packet::Body};
use coap_message::ReadableMessage;
use coap_message_implementations::inmemory::Message;
use micropb::{MessageDecode, MessageEncode, PbEncoder};
use std::collections::{BTreeMap, BTreeSet};

/// The call number in the test data.
const CALL: u32 = 300;

struct Example {
    way: String,
    message: Vec<u8>,
    coap: Vec<u8>,
}

/// By the path of the method.
fn examples() -> BTreeMap<String, Vec<Example>> {
    let mut all = BTreeMap::<_, Vec<_>>::new();
    for line in include_str!("../../../testdata/calls.jsonl").lines() {
        let get = |key: &str| line.split(&format!("\"{key}\": \"")).nth(1).unwrap().split('"').next().unwrap();
        let hex = |key| {
            let h = get(key).as_bytes();
            h.chunks(2).map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap()).collect()
        };
        all.entry(get("method").to_owned()).or_default().push(Example {
            way: get("way").to_owned(),
            message: hex("message"),
            coap: hex("coap"),
        });
    }
    all
}

fn decode<T: MessageDecode + Default>(b: &[u8]) -> T {
    let mut m = T::default();
    m.decode_from_bytes(b).expect("the example is a valid message");
    m
}

fn encode(m: &impl MessageEncode) -> Vec<u8> {
    let mut b = vec![0; m.compute_size()];
    let mut w = &mut b[..];
    m.encode(&mut PbEncoder::new(&mut w)).unwrap();
    assert!(w.is_empty(), "compute_size is exact");
    b
}

#[derive(Default)]
struct Check {
    examples: BTreeMap<String, Vec<Example>>,
    methods: Vec<(&'static str, &'static str)>,
    checked: usize,
}

impl Visitor for Check {
    fn method<M: Method>(&mut self) {
        self.methods.push((M::SERVICE, M::NAME));
        let path = format!("/{}/{}", M::SERVICE, M::NAME);
        for e in self.examples.remove(&path).unwrap_or_default() {
            let again = if e.way == "in" {
                encode(&decode::<M::Request>(&e.message))
            } else {
                encode(&decode::<M::Response>(&e.message))
            };
            assert_eq!(again, e.message, "{path}: a field was lost or changed");

            // The CoAP message: a real library reads it, and it starts with the bytes that were generated.
            let received = Message::new_from_slice(e.coap[0], &e.coap[1..]);
            let route = message::route(&received, &self.methods);
            if e.way == "in" {
                assert_eq!(route, Route::Method(self.methods.len() - 1));
                assert!(e.coap.starts_with(M::HEAD), "{path}: the options differ");
            } else if M::STREAMING {
                assert_eq!(route, Route::Packet(To::Caller));
            } else {
                assert_eq!(e.coap[0], message::SUCCESS);
            }
            if M::STREAMING {
                let p = Packet::decode(received.payload()).unwrap();
                assert_eq!(p, Packet { call: CALL, body: Body::Message { number: 0, content: &e.message } });
            } else {
                assert_eq!(received.payload(), e.message);
            }
            self.checked += 1;
        }
    }
}

/// Every service of the contract. The second test fails if one is missing here.
macro_rules! visit_all {
    ($version:ident, $visitor:expr) => {{
        use vap_messages::$version::vap::{approval, connect, live, v1alpha1 as vap};
        let v = $visitor;
        connect::v1alpha1::ConnectService::visit(v);
        connect::v1alpha1::PairingRequestService::visit(v);
        connect::v1alpha1::PairingService::visit(v);
        connect::v1alpha1::ExtensionAgreementService::visit(v);
        vap::RegistryService::visit(v);
        vap::ComponentService::visit(v);
        vap::SatelliteRegistryService::visit(v);
        vap::ListenService::visit(v);
        vap::SatelliteService::visit(v);
        vap::KeywordService::visit(v);
        vap::KeywordSettingService::visit(v);
        vap::TextRegistryService::visit(v);
        vap::TextService::visit(v);
        vap::ListenTextService::visit(v);
        vap::SpeechRegistryService::visit(v);
        vap::DetectorService::visit(v);
        vap::RecognizerService::visit(v);
        vap::SynthesizerService::visit(v);
        vap::HandlerRegistryService::visit(v);
        vap::HandlerService::visit(v);
        vap::AnnounceService::visit(v);
        vap::ExtensionService::visit(v);
        approval::v1alpha1::VerifierService::visit(v);
        live::v1alpha1::LiveService::visit(v);
    }};
}

/// The large messages of `fixed` need a large stack here.
fn with_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(256 << 20).spawn(f).unwrap().join().unwrap();
}

macro_rules! same_as_python {
    ($version:ident) => {
        #[test]
        fn $version() {
            with_stack(|| {
                let mut c = Check { examples: examples(), ..Default::default() };
                visit_all!($version, &mut c);
                assert!(c.examples.is_empty(), "no such method: {:?}", c.examples.keys());
                assert!(c.checked > 100);
            });
        }
    };
}

#[cfg(feature = "fixed")]
same_as_python!(fixed);
#[cfg(feature = "heap")]
same_as_python!(heap);

/// Writes whole messages with the functions that an application uses, and compares them with the test data.
#[cfg(feature = "fixed")]
#[test]
fn written_messages() {
    use vap_messages::fixed::vap::v1alpha1::*;
    let all = examples();
    let same = |method: &str, way: &str, b: &[u8]| {
        let e = &all[&format!("/vap.v1alpha1.{method}")];
        assert!(e.iter().any(|e| e.way == way && e.coap == b), "{method} {way}");
    };
    fn first<T: MessageDecode + Default>(all: &BTreeMap<String, Vec<Example>>, method: &str, way: &str) -> T {
        decode(&all[&format!("/vap.v1alpha1.{method}")].iter().find(|e| e.way == way).unwrap().message)
    }
    let mut b = [0; 2048];

    let m = first(&all, "SatelliteService/StopSpeaking", "in");
    let n = message::request::<satellite_service::StopSpeaking>(&m, &mut b).unwrap();
    same("SatelliteService/StopSpeaking", "in", &b[..n]);

    let m = first(&all, "SatelliteService/StopSpeaking", "out");
    let n = message::response::<satellite_service::StopSpeaking>(&m, &mut b).unwrap();
    same("SatelliteService/StopSpeaking", "out", &b[..n]);

    let m = first(&all, "ListenService/Listen", "in");
    let n = message::start::<listen_service::Listen>(CALL, &m, &mut b).unwrap();
    same("ListenService/Listen", "in", &b[..n]);

    let m: ListenDown = first(&all, "ListenService/Listen", "out");
    let n = message::message(To::Caller, Ask::Response, CALL, 0, &m, &mut b).unwrap();
    same("ListenService/Listen", "out", &b[..n]);

    // An empty message has no payload marker.
    let n = message::response::<satellite_service::ShowState>(&Default::default(), &mut b).unwrap();
    assert_eq!(b[..n], [message::SUCCESS]);
}

/// Reads the contract as text, so that a method that the generator leaves out is noticed.
#[cfg(feature = "fixed")]
#[test]
fn nothing_is_missing() {
    fn find(dir: &std::path::Path, out: &mut BTreeSet<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                find(&p, out);
            } else if p.extension().is_some_and(|x| x == "proto") {
                let text = std::fs::read_to_string(p).unwrap();
                let word = |line: &str, n| line.split([' ', ';', '(']).nth(n).unwrap().to_owned();
                let (mut package, mut service) = (String::new(), String::new());
                for line in text.lines().map(str::trim) {
                    match line.split(' ').next() {
                        Some("package") => package = word(line, 1),
                        Some("service") => service = word(line, 1),
                        Some("rpc") => {
                            let live = |way| {
                                text.split(line)
                                    .nth(1)
                                    .unwrap()
                                    .split('}')
                                    .next()
                                    .unwrap()
                                    .lines()
                                    .take(4)
                                    .any(|l| line.ends_with('{') && l.contains(way))
                            };
                            out.insert(format!(
                                "/{package}.{service}/{} {} {} {}",
                                word(line, 1),
                                live("request_delivery"),
                                live("response_delivery"),
                                live("IDEMPOTENT"),
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    struct All(BTreeSet<String>);
    impl Visitor for All {
        fn method<M: Method>(&mut self) {
            let live = |d| d == Direction::Live;
            self.0.insert(format!(
                "/{}/{} {} {} {}",
                M::SERVICE,
                M::NAME,
                live(M::REQUEST),
                live(M::RESPONSE),
                M::IDEMPOTENT
            ));
        }
    }
    let (mut contract, mut ours) = (BTreeSet::new(), All(BTreeSet::new()));
    find(concat!(env!("CARGO_MANIFEST_DIR"), "/proto/vap").as_ref(), &mut contract);
    visit_all!(fixed, &mut ours);
    assert!(contract.len() > 30);
    assert_eq!(contract, ours.0);
}
