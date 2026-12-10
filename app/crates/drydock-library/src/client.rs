// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The client: one library, reached through a shared [`Transport`].

use std::sync::Arc;

use drydock_net::Transport;

use crate::{
    API_VERSION, BlobHash, CatalogPage, CategoryTree, Handshake, Id, ItemResponse, Kind,
    LibraryError, MAX_BLOB_BYTES, MAX_CATALOG_LIMIT, MAX_ITEM_RESPONSE_BYTES, MAX_JSON_BYTES,
    MAX_MANIFEST_BYTES, MAX_MOVES, Version, VersionNumber, check_blob_size,
};

const JSON_HEADERS: [(&str, &str); 1] = [("Accept", "application/json")];

fn json_headers() -> Vec<(String, String)> {
    JSON_HEADERS
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn valid_root(root: &str, https_only: bool) -> Result<String, LibraryError> {
    if root.is_empty() || root.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(LibraryError::BadUrl(
            "empty or whitespace in the address".into(),
        ));
    }
    let rest = if https_only {
        root.strip_prefix("https://")
            .ok_or_else(|| LibraryError::BadUrl("the address must use https".into()))?
    } else {
        root.strip_prefix("https://")
            .or_else(|| root.strip_prefix("http://"))
            .ok_or_else(|| LibraryError::BadUrl("the address must use http or https".into()))?
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err(LibraryError::BadUrl("the address has no host".into()));
    }
    Ok(root.trim_end_matches('/').to_owned())
}

fn get(
    transport: &Arc<dyn Transport>,
    url: &str,
    headers: Vec<(String, String)>,
    max_bytes: u64,
) -> Result<Vec<u8>, LibraryError> {
    transport
        .get(url, &headers, max_bytes)
        .map_err(LibraryError::from)
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, LibraryError> {
    serde_json::from_slice(bytes).map_err(|e| LibraryError::BadResponse(e.to_string()))
}

fn check_handshake(h: &Handshake, app_version: &str) -> Result<(), LibraryError> {
    if h.api != API_VERSION {
        return Err(LibraryError::UnsupportedApi(h.api));
    }
    let library_ok = !h.library.is_empty()
        && h.library
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !library_ok {
        return Err(LibraryError::BadResponse(format!(
            "bad library id {:?}",
            h.library
        )));
    }
    match version_at_least(app_version, &h.min_client) {
        None => Err(LibraryError::BadResponse(format!(
            "bad min_client {:?}",
            h.min_client
        ))),
        Some(false) => Err(LibraryError::NeedsNewerClient {
            min_client: h.min_client.clone(),
        }),
        Some(true) => Ok(()),
    }
}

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
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// True when the dotted version `app` is at least `min` (`0.15.0`, `1.2`): compared number by
/// number, a missing number counts as 0. `None` when either text is not 1 to 4 dot-separated
/// decimal numbers.
pub fn version_at_least(app: &str, min: &str) -> Option<bool> {
    fn parse(text: &str) -> Option<Vec<u64>> {
        let parts: Vec<&str> = text.split('.').collect();
        if parts.is_empty() || parts.len() > 4 {
            return None;
        }
        parts
            .iter()
            .map(|p| {
                if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                    None
                } else {
                    p.parse::<u64>().ok()
                }
            })
            .collect()
    }
    let a = parse(app)?;
    let b = parse(min)?;
    let len = a.len().max(b.len());
    for i in 0..len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return Some(x > y);
        }
    }
    Some(true)
}

/// A connected library: the handshake has been read and checked.
#[derive(Clone)]
pub struct Client {
    transport: Arc<dyn Transport>,
    root: String,
    handshake: Handshake,
}

impl Client {
    /// Reads `GET {root}/v1` and follows `base` moves. See the spec for the rules and the order
    /// of the checks. `app_version` is Drydock's own version, such as `0.13.4`.
    pub fn connect(
        transport: Arc<dyn Transport>,
        root: &str,
        app_version: &str,
    ) -> Result<Client, LibraryError> {
        let mut root = valid_root(root, false)?;
        let mut moves = 0;
        loop {
            let url = format!("{root}/v1");
            let body = get(&transport, &url, json_headers(), MAX_JSON_BYTES)?;
            let handshake: Handshake = parse(&body)?;
            check_handshake(&handshake, app_version)?;
            match &handshake.base {
                Some(base) => {
                    let base = valid_root(base, true)?;
                    if base == root {
                        return Ok(Client {
                            transport,
                            root,
                            handshake,
                        });
                    }
                    moves += 1;
                    if moves > MAX_MOVES {
                        return Err(LibraryError::BadUrl("too many moves".into()));
                    }
                    root = base;
                }
                None => {
                    return Ok(Client {
                        transport,
                        root,
                        handshake,
                    });
                }
            }
        }
    }

    /// Builds a client from a handshake read earlier. See the spec for the rules.
    pub fn resume(
        transport: Arc<dyn Transport>,
        root: &str,
        handshake: Handshake,
        app_version: &str,
    ) -> Result<Client, LibraryError> {
        let root = valid_root(root, false)?;
        if handshake.api != API_VERSION {
            return Err(LibraryError::UnsupportedApi(handshake.api));
        }
        match version_at_least(app_version, &handshake.min_client) {
            None => {
                return Err(LibraryError::BadResponse(format!(
                    "bad min_client {:?}",
                    handshake.min_client
                )));
            }
            Some(false) => {
                return Err(LibraryError::NeedsNewerClient {
                    min_client: handshake.min_client.clone(),
                });
            }
            Some(true) => {}
        }
        Ok(Client {
            transport,
            root,
            handshake,
        })
    }

    /// The root URL in use, after any `base` move and without a trailing `/`. The caller stores
    /// it so the next run starts there.
    pub fn root(&self) -> &str {
        &self.root
    }

    pub fn handshake(&self) -> &Handshake {
        &self.handshake
    }

    /// `GET /v1/catalog` with the query's filters. Items of an unknown kind are dropped from
    /// the page (`next` is kept as it is).
    pub fn catalog(&self, query: &CatalogQuery) -> Result<CatalogPage, LibraryError> {
        let mut params = Vec::new();
        if !query.q.is_empty() {
            params.push(format!("q={}", percent_encode(&query.q)));
        }
        if let Some(kind) = &query.kind {
            params.push(format!("kind={}", percent_encode(kind.as_str())));
        }
        if !query.category.is_empty() {
            params.push(format!("category={}", percent_encode(&query.category)));
        }
        if !query.tag.is_empty() {
            params.push(format!("tag={}", percent_encode(&query.tag)));
        }
        if !query.region.is_empty() {
            params.push(format!("region={}", percent_encode(&query.region)));
        }
        if let Some(cursor) = &query.cursor {
            params.push(format!("cursor={}", percent_encode(cursor)));
        }
        if let Some(limit) = query.limit {
            let limit = limit.clamp(1, MAX_CATALOG_LIMIT);
            params.push(format!("limit={limit}"));
        }
        let mut url = format!("{}/v1/catalog", self.root);
        if !params.is_empty() {
            url.push('?');
            url.push_str(&params.join("&"));
        }
        let body = get(&self.transport, &url, json_headers(), MAX_JSON_BYTES)?;
        let mut page: CatalogPage = parse(&body)?;
        page.items.retain(|item| item.kind.is_known());
        Ok(page)
    }

    /// `GET /v1/categories`, with `?kind=` when a kind is given.
    pub fn categories(&self, kind: Option<&Kind>) -> Result<CategoryTree, LibraryError> {
        let mut url = format!("{}/v1/categories", self.root);
        if let Some(kind) = kind {
            url.push_str("?kind=");
            url.push_str(&percent_encode(kind.as_str()));
        }
        let body = get(&self.transport, &url, json_headers(), MAX_JSON_BYTES)?;
        parse(&body)
    }

    /// `GET /v1/items/{id}`: the item and its latest version. An unknown kind is
    /// `UnknownKind`; an answer for another id, a version of another id or kind, or a latest
    /// version that is not the item's `latest`, is `BadResponse`.
    pub fn item(&self, id: &Id) -> Result<ItemResponse, LibraryError> {
        let url = format!("{}/v1/items/{}", self.root, id.as_str());
        let body = get(
            &self.transport,
            &url,
            json_headers(),
            MAX_ITEM_RESPONSE_BYTES,
        )?;
        let answer: ItemResponse = parse(&body)?;
        if !answer.item.kind.is_known() {
            return Err(LibraryError::UnknownKind(answer.item.kind.as_str().into()));
        }
        if answer.item.id != *id
            || answer.version.id != *id
            || answer.version.kind != answer.item.kind
            || answer.version.version != answer.item.latest
        {
            return Err(LibraryError::BadResponse(
                "the item answer is for something else".into(),
            ));
        }
        answer.version.validate()?;
        Ok(answer)
    }

    /// `GET /v1/items/{id}/versions/{n}`; the same checks, against the id and `n`.
    pub fn version(&self, id: &Id, number: VersionNumber) -> Result<Version, LibraryError> {
        let url = format!("{}/v1/items/{}/versions/{number}", self.root, id.as_str());
        let body = get(
            &self.transport,
            &url,
            json_headers(),
            MAX_MANIFEST_BYTES as u64,
        )?;
        let version = Version::from_json(&body)?;
        if !version.kind.is_known() {
            return Err(LibraryError::UnknownKind(version.kind.as_str().into()));
        }
        if version.id != *id || version.version != number {
            return Err(LibraryError::BadResponse(
                "the version answer is for something else".into(),
            ));
        }
        Ok(version)
    }

    /// `GET /v1/blobs/{hash}`: the bytes, checked against `hash` (`HashMismatch`) and, when
    /// `size` is given, against it (`SizeMismatch`). A `size` over the blob limit is `TooLarge`
    /// before any request.
    pub fn blob(&self, hash: &BlobHash, size: Option<u64>) -> Result<Vec<u8>, LibraryError> {
        if let Some(size) = size {
            check_blob_size(size)?;
        }
        let url = format!("{}/v1/blobs/{}", self.root, hash.as_str());
        let max_bytes = size.unwrap_or(MAX_BLOB_BYTES);
        let bytes = get(&self.transport, &url, Vec::new(), max_bytes)?;
        if let Some(expected) = size
            && bytes.len() as u64 != expected
        {
            return Err(LibraryError::SizeMismatch {
                expected,
                actual: bytes.len() as u64,
            });
        }
        if BlobHash::of(&bytes) != *hash {
            return Err(LibraryError::HashMismatch);
        }
        Ok(bytes)
    }

    /// The blob of the file `path` of `version`, with its hash and size from the manifest;
    /// `NoSuchFile` when the manifest does not list it.
    pub fn file(&self, version: &Version, path: &str) -> Result<Vec<u8>, LibraryError> {
        let entry = version
            .files
            .get(path)
            .ok_or_else(|| LibraryError::NoSuchFile(path.to_owned()))?;
        self.blob(&entry.sha256, Some(entry.size))
    }
}
