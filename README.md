# vap-sdks

SDKs for VAP, the [Voice Assistant Protocol](https://github.com/skewballfox/voice-assistant-protocol/tree/v1-draft-spec/protocol). They are optional: the specification and [vap-proto](https://github.com/skewballfox/vap-proto) are enough to build a component in any language.

**Status:** early work. The Rust crates write, read and resend messages, but cannot connect yet.

## Rust crates

| Crate | Purpose |
|---|---|
| [`coap-calls`](rust/coap-calls) | Protobuf service calls as CoAP messages, and resending for live streams. `no_std`, no heap |
| [`coap-calls-build`](rust/coap-calls-build) | Code generator for any protobuf contract, for use in `build.rs` |
| [`vap-messages`](rust/vap-messages) | The messages and calls of VAP |

## Usage

The crates are not on crates.io yet:

```toml
[dependencies]
coap-calls = { git = "https://github.com/skewballfox/vap-sdks" }
vap-messages = { git = "https://github.com/skewballfox/vap-sdks" }
```

```rust
use coap_calls::message;
use vap_messages::fixed::vap::v1alpha1::{StopSpeakingRequest, satellite_service::StopSpeaking};

let mut buf = [0; 128];
let len = message::request::<StopSpeaking>(&StopSpeakingRequest { speak: 1 }, &mut buf)?;
```

To use the generator with your own contract, see [`examples/thermostat`](rust/examples/thermostat).

## Development

Needs Rust, [just](https://just.systems) and `rustup target add thumbv7em-none-eabihf`.

```sh
just check       # run every check
just pull-proto  # update proto/, which is a copy of vap-proto
```

## License

[BSD 3-Clause](LICENSE). The bundled `buf/validate/validate.proto` is Apache-2.0, by Buf Technologies.
