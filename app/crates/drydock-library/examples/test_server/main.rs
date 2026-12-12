// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A local test library: `cargo run -p drydock-library --example test_server -- [--port N]`.
//! Behaviour: `docs/specs/m14-library-test-server.md`.

mod sample;
mod server;

fn main() {
    unimplemented!(
        "m14-library-test-server: parse --port, start the server, print the address, wait"
    )
}
