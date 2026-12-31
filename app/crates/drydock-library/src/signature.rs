// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Signed versions: Ed25519 over the exact bytes of a version's manifest, checked before they
//! are parsed, with public keys the app holds and finds by key id
//! (`docs/specs/m21-library-signature.md`).

use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;

use crate::client::check_version_answer;
use crate::{BlobHash, Id, LibraryError, Version, VersionNumber, check_manifest_len};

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
        BlobHash::of(&self.0).as_str()[..16].to_owned()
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
        #[derive(Deserialize)]
        struct Raw {
            key_id: String,
            signature: String,
        }

        let raw: Raw = serde_json::from_slice(bytes)
            .map_err(|e| LibraryError::BadResponse(format!("bad signature answer: {e}")))?;
        let bad = || LibraryError::BadResponse("bad signature answer".into());
        let is_lower_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if raw.key_id.len() != 16 || !raw.key_id.bytes().all(is_lower_hex) {
            return Err(bad());
        }
        if raw.signature.len() != 128 || !raw.signature.bytes().all(is_lower_hex) {
            return Err(bad());
        }
        let mut signature = [0u8; 64];
        for (i, pair) in raw
            .signature
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
        {
            let hi = (pair[0] as char).to_digit(16).ok_or_else(bad)? as u8;
            let lo = (pair[1] as char).to_digit(16).ok_or_else(bad)? as u8;
            signature[i] = (hi << 4) | lo;
        }
        Ok(VersionSignature {
            key_id: raw.key_id,
            signature,
        })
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
    check_manifest_len(manifest.len())?;
    let key = keys
        .iter()
        .find(|key| key.key_id() == signature.key_id)
        .ok_or_else(|| LibraryError::UnknownKey(signature.key_id.clone()))?;
    let verifying = VerifyingKey::from_bytes(&key.0).map_err(|_| LibraryError::BadSignature)?;
    verifying
        .verify_strict(manifest, &Signature::from_bytes(&signature.signature))
        .map_err(|_| LibraryError::BadSignature)?;
    let version = Version::from_json(manifest)?;
    check_version_answer(&version, id, number)?;
    Ok(version)
}
