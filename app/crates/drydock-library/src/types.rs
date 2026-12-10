// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The JSON bodies of the library protocol (`docs/library-protocol.md`). Unknown fields are
//! ignored on read (serde's default; do not add `deny_unknown_fields`). Optional fields are left
//! out of the JSON when `None`.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::LibraryError;

/// The protocol version this crate speaks.
pub const API_VERSION: u32 = 1;

/// A published version's number (a positive integer).
pub type VersionNumber = u32;

/// An item id such as `stock/us/lumber/2x4-spf`: one or more `/`-separated segments, each
/// non-empty and made of `a-z`, `0-9`, `-` and `_`; at most 200 bytes. Reading JSON validates it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id(String);

impl Id {
    /// Validates `s`; otherwise `LibraryError::BadResponse` naming it.
    pub fn new(s: &str) -> Result<Id, LibraryError> {
        let bad = || LibraryError::BadResponse(format!("bad item id {s:?}"));
        if s.is_empty() || s.len() > 200 {
            return Err(bad());
        }
        for segment in s.split('/') {
            if segment.is_empty()
                || !segment
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
            {
                return Err(bad());
            }
        }
        Ok(Id(s.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Id {
    type Error = LibraryError;
    fn try_from(s: String) -> Result<Id, LibraryError> {
        Id::new(&s)
    }
}

impl From<Id> for String {
    fn from(id: Id) -> String {
        id.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The SHA-256 of a blob as 64 lowercase hex digits; it is the blob's address. Reading JSON
/// validates it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BlobHash(String);

impl BlobHash {
    /// Fails unless `s` is exactly 64 characters of `0-9a-f`.
    pub fn new(s: &str) -> Result<BlobHash, LibraryError> {
        if s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Ok(BlobHash(s.to_owned()))
        } else {
            Err(LibraryError::BadResponse(format!("bad blob hash {s:?}")))
        }
    }

    /// The hash of `bytes`.
    pub fn of(bytes: &[u8]) -> BlobHash {
        use std::fmt::Write as _;

        let digest = Sha256::digest(bytes);
        let mut hex = String::with_capacity(64);
        for byte in digest {
            write!(&mut hex, "{byte:02x}").expect("writing to a String cannot fail");
        }
        BlobHash(hex)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BlobHash {
    type Error = LibraryError;
    fn try_from(s: String) -> Result<BlobHash, LibraryError> {
        BlobHash::new(&s)
    }
}

impl From<BlobHash> for String {
    fn from(h: BlobHash) -> String {
        h.0
    }
}

impl fmt::Display for BlobHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What an item is. A kind this client does not know reads as `Other` (keeping its text) and
/// writes back as the same text.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Kind {
    Component,
    Material,
    Stock,
    Other(String),
}

impl Kind {
    pub fn as_str(&self) -> &str {
        match self {
            Kind::Component => "component",
            Kind::Material => "material",
            Kind::Stock => "stock",
            Kind::Other(s) => s,
        }
    }

    /// False for `Other`.
    pub fn is_known(&self) -> bool {
        !matches!(self, Kind::Other(_))
    }
}

impl From<String> for Kind {
    fn from(s: String) -> Kind {
        match s.as_str() {
            "component" => Kind::Component,
            "material" => Kind::Material,
            "stock" => Kind::Stock,
            _ => Kind::Other(s),
        }
    }
}

impl From<Kind> for String {
    fn from(k: Kind) -> String {
        match k {
            Kind::Other(s) => s,
            k => k.as_str().to_owned(),
        }
    }
}

/// `GET /v1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handshake {
    pub api: u32,
    /// The library's stable id: letters, digits, `-` and `_`.
    pub library: String,
    pub title: String,
    /// The root URL to use from now on.
    #[serde(default)]
    pub base: Option<String>,
    /// The oldest Drydock that should use this library, such as `0.15.0`.
    pub min_client: String,
    #[serde(default)]
    pub notice: Option<String>,
}

/// One entry of a catalog page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSummary {
    pub id: Id,
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub latest: VersionNumber,
    /// The hash of a small PNG blob.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<BlobHash>,
}

/// `GET /v1/catalog`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub items: Vec<ItemSummary>,
    /// The cursor of the next page; `None` on the last page.
    #[serde(default)]
    pub next: Option<String>,
}

/// One category and the number of items in it and below it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryNode {
    /// One path segment.
    pub name: String,
    pub count: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<CategoryNode>,
}

/// `GET /v1/categories`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryTree {
    pub categories: Vec<CategoryNode>,
}

/// Where an item came from. `author` is required.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
}

/// One thing in the library, the same across its versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: Id,
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// A category path such as `Hardware/Hinges`; empty for none.
    #[serde(default)]
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    pub license: String,
    pub provenance: Provenance,
    pub latest: VersionNumber,
}

/// A file of a version: its blob's hash and its size in bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub sha256: BlobHash,
    pub size: u64,
}

/// A version's manifest. Never changes once published.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub id: Id,
    pub version: VersionNumber,
    pub kind: Kind,
    /// The manifest layout for the kind.
    pub schema: u32,
    /// Path inside the version -> file.
    #[serde(default)]
    pub files: BTreeMap<String, FileEntry>,
    /// Typed facts per kind (`docs/library-protocol.md`).
    #[serde(default)]
    pub attributes: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_client: Option<String>,
}

impl Version {
    /// Checks the version number is at least 1, every key of `files` with [`validate_path`] and
    /// every size with [`crate::check_blob_size`].
    pub fn validate(&self) -> Result<(), LibraryError> {
        if self.version == 0 {
            return Err(LibraryError::BadResponse(
                "a version number must be at least 1".into(),
            ));
        }
        for (path, entry) in &self.files {
            validate_path(path)?;
            crate::check_blob_size(entry.size)?;
        }
        Ok(())
    }

    /// Parses a manifest: refuses input over [`crate::MAX_MANIFEST_BYTES`] before parsing
    /// (`TooLarge`), then parses (`BadResponse` for bad JSON, ids, hashes or a missing field) and
    /// calls [`Version::validate`].
    pub fn from_json(bytes: &[u8]) -> Result<Version, LibraryError> {
        crate::check_manifest_len(bytes.len())?;
        let version: Version = serde_json::from_slice(bytes)
            .map_err(|e| LibraryError::BadResponse(format!("bad manifest: {e}")))?;
        version.validate()?;
        Ok(version)
    }
}

/// `GET /v1/items/{id}`: the item and its latest version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemResponse {
    pub item: Item,
    pub version: Version,
}

/// Checks a path used as a key of `Version::files`: non-empty, at most 255 bytes, not starting
/// with `/`, no empty, `.` or `..` segment, and no backslash, colon or control character
/// (bytes below 0x20 and 0x7f). Otherwise `LibraryError::BadResponse` naming the path.
pub fn validate_path(path: &str) -> Result<(), LibraryError> {
    let bad = || LibraryError::BadResponse(format!("bad path {path:?}"));
    if path.is_empty() || path.len() > 255 || path.starts_with('/') {
        return Err(bad());
    }
    if path
        .bytes()
        .any(|b| b == b'\\' || b == b':' || b < 0x20 || b == 0x7f)
    {
        return Err(bad());
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(bad());
        }
    }
    Ok(())
}
