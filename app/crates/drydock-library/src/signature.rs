// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Signed versions: Ed25519 over the exact bytes of a version's manifest, checked before they
//! are parsed, with public keys the app holds and finds by key id
//! (`docs/specs/m21-library-signature.md`).

use crate::{Id, LibraryError, Version, VersionNumber};

/// A public key the app trusts: the 32 raw bytes of an Ed25519 key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicKey([u8; 32]);

impl PublicKey {
    /// The key with these raw bytes. Bytes that are no Ed25519 key verify nothing.
    pub const fn new(bytes: [u8; 32]) -> PublicKey {
        PublicKey(bytes)
    }

    /// The first 16 lowercase hex digits of the SHA-256 of the 32 raw bytes.
    pub fn key_id(&self) -> String {
        let _ = self.0;
        unimplemented!("m21-library-signature")
    }
}

/// A library's signature answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionSignature {
    /// 16 lowercase hex digits.
    pub key_id: String,
    pub signature: [u8; 64],
}

impl VersionSignature {
    /// Parses `{"key_id":"<16 hex>","signature":"<128 hex>"}`.
    pub fn from_json(bytes: &[u8]) -> Result<VersionSignature, LibraryError> {
        let _ = bytes;
        unimplemented!("m21-library-signature")
    }
}

/// A version whose signature checked out, with what is needed to check it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedVersion {
    pub version: Version,
    /// The manifest exactly as the library sent it.
    pub manifest: Vec<u8>,
    pub signature: VersionSignature,
}

/// Checks `signature` over `manifest` against `keys`, and only then parses the manifest and
/// checks that it is version `number` of `id`.
pub fn check_signed_version(
    id: &Id,
    number: VersionNumber,
    manifest: &[u8],
    signature: &VersionSignature,
    keys: &[PublicKey],
) -> Result<Version, LibraryError> {
    let _ = (id, number, manifest, signature, keys);
    unimplemented!("m21-library-signature")
}
