// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The client: one library, reached through a shared [`Transport`].

use std::sync::Arc;

use drydock_net::Transport;

use crate::{
    BlobHash, CatalogPage, CategoryTree, Handshake, Id, ItemResponse, Kind, LibraryError, Version,
    VersionNumber,
};

/// The filters of `GET /v1/catalog`. Empty strings and `None` are left out of the URL.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogQuery {
    pub q: String,
    pub kind: Option<Kind>,
    pub category: String,
    pub tag: String,
    pub region: String,
    /// The `next` of the previous page.
    pub cursor: Option<String>,
    /// Items wanted; sent clamped to `1..=MAX_CATALOG_LIMIT`.
    pub limit: Option<u32>,
}

/// Percent-encodes `s` for a URL query value: bytes `A-Z a-z 0-9 - . _ ~` stay, every other
/// byte of the UTF-8 text becomes `%XX` with uppercase hex.
pub fn percent_encode(_s: &str) -> String {
    unimplemented!("m14-library-protocol")
}

/// True when the dotted version `app` is at least `min` (`0.15.0`, `1.2`): compared number by
/// number, a missing number counts as 0. `None` when either text is not 1 to 4 dot-separated
/// decimal numbers.
pub fn version_at_least(_app: &str, _min: &str) -> Option<bool> {
    unimplemented!("m14-library-protocol")
}

/// A connected library: the handshake has been read and checked.
// The fields are read once the client is written; remove this then.
#[allow(dead_code)]
pub struct Client {
    transport: Arc<dyn Transport>,
    root: String,
    handshake: Handshake,
}

impl Client {
    /// Reads `GET {root}/v1` and follows `base` moves. See the spec for the rules and the order
    /// of the checks. `app_version` is Drydock's own version, such as `0.13.4`.
    pub fn connect(
        _transport: Arc<dyn Transport>,
        _root: &str,
        _app_version: &str,
    ) -> Result<Client, LibraryError> {
        unimplemented!("m14-library-protocol")
    }

    /// The root URL in use, after any `base` move and without a trailing `/`. The caller stores
    /// it so the next run starts there.
    pub fn root(&self) -> &str {
        unimplemented!("m14-library-protocol")
    }

    pub fn handshake(&self) -> &Handshake {
        unimplemented!("m14-library-protocol")
    }

    /// `GET /v1/catalog` with the query's filters. Items of an unknown kind are dropped from
    /// the page (`next` is kept as it is).
    pub fn catalog(&self, _query: &CatalogQuery) -> Result<CatalogPage, LibraryError> {
        unimplemented!("m14-library-protocol")
    }

    /// `GET /v1/categories`, with `?kind=` when a kind is given.
    pub fn categories(&self, _kind: Option<&Kind>) -> Result<CategoryTree, LibraryError> {
        unimplemented!("m14-library-protocol")
    }

    /// `GET /v1/items/{id}`: the item and its latest version. An unknown kind is
    /// `UnknownKind`; an answer for another id, a version of another id or kind, or a latest
    /// version that is not the item's `latest`, is `BadResponse`.
    pub fn item(&self, _id: &Id) -> Result<ItemResponse, LibraryError> {
        unimplemented!("m14-library-protocol")
    }

    /// `GET /v1/items/{id}/versions/{n}`; the same checks, against the id and `n`.
    pub fn version(&self, _id: &Id, _number: VersionNumber) -> Result<Version, LibraryError> {
        unimplemented!("m14-library-protocol")
    }

    /// `GET /v1/blobs/{hash}`: the bytes, checked against `hash` (`HashMismatch`) and, when
    /// `size` is given, against it (`SizeMismatch`). A `size` over the blob limit is `TooLarge`
    /// before any request.
    pub fn blob(&self, _hash: &BlobHash, _size: Option<u64>) -> Result<Vec<u8>, LibraryError> {
        unimplemented!("m14-library-protocol")
    }

    /// The blob of the file `path` of `version`, with its hash and size from the manifest;
    /// `NoSuchFile` when the manifest does not list it.
    pub fn file(&self, _version: &Version, _path: &str) -> Result<Vec<u8>, LibraryError> {
        unimplemented!("m14-library-protocol")
    }
}
