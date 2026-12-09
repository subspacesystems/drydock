// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The transport for Linux and every other non-Windows platform: HTTPS over rustls with the
//! system's trust store. Behaviour: `docs/specs/m14-net-transport.md`.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::{Transport, TransportError};

/// How long each phase may take. `Default` is the Windows transport's values
/// (`CONNECT_TIMEOUT_MS`, `RECEIVE_TIMEOUT_MS`, `GET_TOTAL_TIMEOUT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeouts {
    /// Name lookup plus TCP connect plus TLS handshake.
    pub connect: Duration,
    /// Longest wait for the next bytes of the response (the head, then each read of the body).
    pub receive: Duration,
    /// Longest a whole `get` may take, from the call to the last body byte. `download` has no
    /// total limit (installers are large), only `receive`.
    pub get_total: Duration,
}

impl Default for Timeouts {
    fn default() -> Timeouts {
        unimplemented!("m14-net-transport")
    }
}

/// HTTPS client for non-Windows platforms. Cheap to create and to clone; holds no connection
/// between calls (every call opens its own and closes it).
// The fields are read once the transport is written; remove this then.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct TlsTransport {
    timeouts: Timeouts,
    allow_loopback_http: bool,
}

impl TlsTransport {
    /// `https://` only, system trust store, default timeouts.
    pub fn new() -> TlsTransport {
        TlsTransport {
            timeouts: Timeouts::default(),
            allow_loopback_http: false,
        }
    }

    /// The same transport with other timeouts.
    pub fn with_timeouts(self, timeouts: Timeouts) -> TlsTransport {
        TlsTransport { timeouts, ..self }
    }

    /// The same transport that also accepts plain `http://` URLs whose host is the literal
    /// `127.0.0.1` or `[::1]` (for tests against a local fake server). Nothing else changes:
    /// every other `http://` URL, in a request or a redirect, is still refused.
    pub fn allowing_loopback_http(self) -> TlsTransport {
        TlsTransport {
            allow_loopback_http: true,
            ..self
        }
    }
}

impl Default for TlsTransport {
    fn default() -> TlsTransport {
        TlsTransport::new()
    }
}

impl Transport for TlsTransport {
    fn get(
        &self,
        _url: &str,
        _headers: &[(String, String)],
        _max_bytes: u64,
    ) -> Result<Vec<u8>, TransportError> {
        unimplemented!("m14-net-transport")
    }

    fn download(
        &self,
        _url: &str,
        _headers: &[(String, String)],
        _max_bytes: u64,
        _dest: &Path,
        _cancel: &AtomicBool,
        _progress: &mut dyn FnMut(u64),
    ) -> Result<(), TransportError> {
        unimplemented!("m14-net-transport")
    }
}
