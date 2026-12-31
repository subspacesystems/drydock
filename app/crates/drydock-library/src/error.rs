// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use std::fmt;

use drydock_net::TransportError;

/// Why a library call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryError {
    /// No network, or the library did not answer in time.
    Offline,
    /// The server answered 404: no such item, version or blob.
    NotFound,
    /// Any other non-success status.
    Http(u16),
    /// A body or a declared size is over its limit.
    TooLarge,
    /// The root URL (or a `base`) is not usable; the text says why.
    BadUrl(String),
    /// The answer is not what the protocol allows (bad JSON, a bad id or hash, an item that is
    /// not the one asked for, ...); the text says what.
    BadResponse(String),
    /// The handshake's `api` is not [`crate::API_VERSION`].
    UnsupportedApi(u32),
    /// The library needs a newer Drydock than this one.
    NeedsNewerClient { min_client: String },
    /// The item or version has a kind this client does not know (`Kind::Other`).
    UnknownKind(String),
    /// A downloaded blob's SHA-256 is not the hash it was asked for by.
    HashMismatch,
    /// A downloaded blob's length is not the size its manifest gave.
    SizeMismatch { expected: u64, actual: u64 },
    /// `Client::file` asked for a path the version does not list.
    NoSuchFile(String),
    /// The library has no signature for a version that must be signed.
    NotSigned,
    /// The signature names a key id that is not among the trusted keys.
    UnknownKey(String),
    /// The signature does not match the manifest bytes.
    BadSignature,
    /// Any other transport failure (cancelled, file error, TLS, ...).
    Transport(String),
}

impl From<TransportError> for LibraryError {
    fn from(e: TransportError) -> LibraryError {
        match e {
            TransportError::Offline => LibraryError::Offline,
            TransportError::Http(404) => LibraryError::NotFound,
            TransportError::Http(code) => LibraryError::Http(code),
            TransportError::TooLarge => LibraryError::TooLarge,
            TransportError::Other(message) => LibraryError::Transport(message),
            other => LibraryError::Transport(format!("{other:?}")),
        }
    }
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibraryError::Offline => f.write_str("the library is not reachable"),
            LibraryError::NotFound => f.write_str("the library does not have that"),
            LibraryError::Http(code) => write!(f, "the library answered with status {code}"),
            LibraryError::TooLarge => f.write_str("the library sent something too large"),
            LibraryError::BadUrl(why) => write!(f, "bad library address: {why}"),
            LibraryError::BadResponse(why) => write!(f, "bad answer from the library: {why}"),
            LibraryError::UnsupportedApi(n) => {
                write!(
                    f,
                    "the library speaks protocol {n}, which this Drydock does not"
                )
            }
            LibraryError::NeedsNewerClient { min_client } => {
                write!(f, "the library needs Drydock {min_client} or newer")
            }
            LibraryError::UnknownKind(kind) => write!(f, "unknown kind of item: {kind}"),
            LibraryError::HashMismatch => f.write_str("a downloaded file does not match its hash"),
            LibraryError::SizeMismatch { expected, actual } => {
                write!(
                    f,
                    "a downloaded file is {actual} bytes, expected {expected}"
                )
            }
            LibraryError::NoSuchFile(path) => write!(f, "the version has no file {path}"),
            LibraryError::NotSigned => f.write_str("the library did not sign this version"),
            LibraryError::UnknownKey(id) => write!(
                f,
                "this version is signed with a key this Drydock does not know ({id}); a newer Drydock may"
            ),
            LibraryError::BadSignature => {
                f.write_str("the signature of this version does not match it")
            }
            LibraryError::Transport(why) => write!(f, "network error: {why}"),
        }
    }
}

impl std::error::Error for LibraryError {}
