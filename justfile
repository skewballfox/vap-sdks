_default:
    @just --list --unsorted

# Run every check of the Rust SDK
check:
    cd rust && cargo fmt --check
    cd rust && cargo clippy --all-targets --all-features -- -D warnings
    cd rust && cargo test --all-features
    # A microcontroller with no operating system. Needs `rustup target add thumbv7em-none-eabihf`.
    cd rust && cargo build -p vap-messages --no-default-features --features fixed --target thumbv7em-none-eabihf
    cd rust && cargo build -p vap-messages --no-default-features --features heap --target thumbv7em-none-eabihf

# Get the newest contract. It is changed only in the specification.
pull-proto:
    git subtree pull --prefix=proto https://github.com/skewballfox/vap-proto.git main --squash

# Make the test data again, from a checkout of the specification in which `just generate` has run
test-data spec="../voice-assistant-protocol/protocol":
    {{ spec }}/../bench/formats/.venv/bin/python testdata/make.py {{ spec }}
