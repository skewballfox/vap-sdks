//! Prints how much memory each message needs without a heap: `cargo run --example sizes`.

use coap_calls::{Method, Service, Visitor};
use vap_messages::fixed::vap::{approval, connect, live, v1alpha1 as vap};

struct Print;

impl Visitor for Print {
    fn method<M: Method>(&mut self) {
        println!("{:>8} {:>8}  {}.{}", size_of::<M::Request>(), size_of::<M::Response>(), M::SERVICE, M::NAME);
    }
}

fn main() {
    println!(" request response  bytes in memory");
    let p = &mut Print;
    connect::v1alpha1::ConnectService::visit(p);
    connect::v1alpha1::PairingRequestService::visit(p);
    connect::v1alpha1::PairingService::visit(p);
    connect::v1alpha1::ExtensionAgreementService::visit(p);
    vap::RegistryService::visit(p);
    vap::ComponentService::visit(p);
    vap::SatelliteRegistryService::visit(p);
    vap::ListenService::visit(p);
    vap::SatelliteService::visit(p);
    vap::KeywordService::visit(p);
    vap::KeywordSettingService::visit(p);
    vap::TextRegistryService::visit(p);
    vap::TextService::visit(p);
    vap::ListenTextService::visit(p);
    vap::SpeechRegistryService::visit(p);
    vap::DetectorService::visit(p);
    vap::RecognizerService::visit(p);
    vap::SynthesizerService::visit(p);
    vap::HandlerRegistryService::visit(p);
    vap::HandlerService::visit(p);
    vap::AnnounceService::visit(p);
    vap::ExtensionService::visit(p);
    approval::v1alpha1::VerifierService::visit(p);
    live::v1alpha1::LiveService::visit(p);
}
