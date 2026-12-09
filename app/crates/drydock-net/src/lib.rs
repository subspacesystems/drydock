// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The HTTP transport the updater and the library client share. `Transport` is the trait they
//! call; the platform implementations and the platform-neutral rules they follow live here.
//! Behaviour: `docs/specs/m13-update-winhttp.md`, `docs/specs/m14-net-transport.md`.

mod net;
mod transport;
#[cfg(windows)]
mod winhttp;

pub use net::{
    BodyBudget, CHUNK_BYTES, CONNECT_TIMEOUT_MS, GET_TOTAL_TIMEOUT, HttpsUrl, RECEIVE_TIMEOUT_MS,
    RESOLVE_TIMEOUT_MS, SEND_TIMEOUT_MS, USER_AGENT, check_status, error_from_win32, header_block,
    parse_https_url,
};
pub use transport::{Transport, TransportError};
#[cfg(windows)]
pub use winhttp::WinHttpTransport;
