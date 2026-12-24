use coap_calls_build::{Builder, Containers};

fn main() {
    let out = std::env::var("OUT_DIR").unwrap() + "/thermostat.rs";
    Builder::new(Containers::Heapless).include(".").compile(&["thermostat.proto"], out).unwrap();
}
