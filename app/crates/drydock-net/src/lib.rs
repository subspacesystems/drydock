// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The HTTP transport the updater and the library client share. `Transport` is the trait they
//! call; the platform implementations and the platform-neutral rules they follow live here.
//! Behaviour: `docs/specs/m13-update-winhttp.md`, `docs/specs/m14-net-transport.md`.

mod net;
#[cfg(not(windows))]
mod tls;
mod transport;
#[cfg(windows)]
mod winhttp;

pub use net::{
    BodyBudget, CHUNK_BYTES, CONNECT_TIMEOUT_MS, GET_TOTAL_TIMEOUT, HttpsUrl, ParsedUrl,
    RECEIVE_TIMEOUT_MS, RESOLVE_TIMEOUT_MS, SEND_TIMEOUT_MS, USER_AGENT, check_status,
    error_from_win32, header_block, parse_https_url, parse_url, redirect_allowed,
};
#[cfg(not(windows))]
pub use tls::{Timeouts, TlsTransport};
pub use transport::{Transport, TransportError};
#[cfg(windows)]
pub use winhttp::WinHttpTransport;

/// The transport the app uses on this platform.
#[cfg(windows)]
pub type NativeTransport = WinHttpTransport;
/// The transport the app uses on this platform.
#[cfg(not(windows))]
pub type NativeTransport = TlsTransport;
