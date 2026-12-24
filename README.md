# VAP SDKs

Libraries for building parts of a voice assistant with VAP, the [Voice Assistant Protocol](https://github.com/skewballfox/voice-assistant-protocol/tree/v1-draft-spec/protocol). **Early work: the protocol is a draft, and nothing here can connect to anything yet.**

**You do not need these.** The [contract](https://github.com/skewballfox/vap-proto) and the specification are enough to build a component in any language. If something works only with an SDK, that is an error in the specification.

## Rust

Each layer uses only the ones above it:

| Crate | What it does | Knows about VAP? |
|---|---|---|
| [`coap-calls`](rust/coap-calls) | Turns protobuf calls into CoAP messages, and back. No std, no heap | No |
| [`coap-calls-build`](rust/coap-calls-build) | Generates messages and calls from any protobuf contract, in a build script | No |
| [`vap-messages`](rust/vap-messages) | What the generator makes from the VAP contract | Yes |

Still to come: resending and reports, encryption (OSCORE), connecting and pairing, and then a crate for each role, such as a satellite.

### For other projects

The first two crates work with any contract. [`examples/thermostat`](rust/examples/thermostat) is a small one that has nothing to do with VAP. When you compile, the generator reads:

- **the services,** and encodes the CoAP path of each method
- **the size limits,** from [Protovalidate](https://github.com/bufbuild/protovalidate) rules. So messages without a heap need no second list of sizes. A field with no limit is an error
- **how each stream delivers,** from the options in `calls/v1alpha1/delivery.proto`. Without them, streams are reliable

Messages come from [micropb](https://github.com/YuhanLiin/micropb). `protoc` is not needed.

## Test data

[`testdata/calls.jsonl`](testdata) has the messages of the specification's example conversations as bytes. Python's protobuf library made them, and they share no code with the SDKs. An implementation in any language can use them.

## Working on this

`just check` runs every check. `proto/` is a copy of the contract: do not change it here. `just pull-proto` gets the newest one.

The license is BSD 3-Clause. `buf/validate/validate.proto` belongs to Buf Technologies, under the Apache License 2.0.
