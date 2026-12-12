// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A local test library: `cargo run -p drydock-library --example test_server -- [--port N]`.
//! Behaviour: `docs/specs/m14-library-test-server.md`.

mod sample;
mod server;

use std::io::Write;

use server::TestServer;

fn usage() -> ! {
    eprintln!("usage: test_server [--port N]");
    std::process::exit(2);
}

fn main() {
    let mut port = 0u16;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--port" {
            let Some(value) = arguments.next() else {
                usage();
            };
            port = value.parse().unwrap_or_else(|_| usage());
        } else {
            usage();
        }
    }
    let server = match TestServer::start(port) {
        Ok(server) => server,
        Err(error) => {
            eprintln!("test_server: {error}");
            std::process::exit(1);
        }
    };
    println!("Library test server listening on {}", server.url());
    let _ = std::io::stdout().flush();
    loop {
        std::thread::park();
    }
}
