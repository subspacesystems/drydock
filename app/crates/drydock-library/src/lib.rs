// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The library client: the types of the library protocol, its limits and hash checks, and a
//! client over the shared HTTP transport. The protocol is `docs/library-protocol.md`; this
//! crate's behaviour is `docs/specs/m14-library-protocol.md`. No cache and no UI here.

pub mod cache;
mod client;
mod error;
pub mod fake;
mod limits;
mod signature;
mod types;

pub use client::{CatalogQuery, Client, percent_encode, version_at_least};
pub use error::LibraryError;
pub use limits::{
    MAX_BLOB_BYTES, MAX_CATALOG_LIMIT, MAX_ITEM_RESPONSE_BYTES, MAX_JSON_BYTES, MAX_MANIFEST_BYTES,
    MAX_MOVES, MAX_SIGNATURE_BYTES, MAX_TEXTURE_PX, check_blob_size, check_manifest_len,
    check_texture_size,
};
pub use signature::{PublicKey, SignedVersion, VersionSignature, check_signed_version};
pub use types::{
    API_VERSION, BlobHash, CatalogPage, CategoryNode, CategoryTree, FileEntry, Handshake, Id, Item,
    ItemResponse, ItemSummary, Kind, Provenance, Version, VersionNumber, validate_path,
};
