// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The HTTP side of the test library: a std `TcpListener` on 127.0.0.1 that hands each GET to the
//! `FakeServer` built by `sample::build`. Also compiled into `tests/test_server.rs`.
#![allow(dead_code)]

use std::io;
use std::net::SocketAddr;

/// A running server. Dropping it stops it and frees the port.
pub struct TestServer {}

impl TestServer {
    /// Binds 127.0.0.1:`port` (0 picks a free one) and serves in background threads.
    pub fn start(_port: u16) -> io::Result<TestServer> {
        unimplemented!("m14-library-test-server")
    }

    pub fn addr(&self) -> SocketAddr {
        unimplemented!("m14-library-test-server")
    }

    pub fn port(&self) -> u16 {
        self.addr().port()
    }

    /// The root URL, `http://127.0.0.1:PORT`, no trailing slash.
    pub fn url(&self) -> String {
        format!("http://{}", self.addr())
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        // The worker stops the accept loop here (see the spec).
    }
}
