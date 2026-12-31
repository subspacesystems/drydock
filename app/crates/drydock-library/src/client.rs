// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The client: one library, reached through a shared [`Transport`].

use std::sync::Arc;

use drydock_net::Transport;

use crate::{
    API_VERSION, BlobHash, CatalogPage, CategoryTree, Handshake, Id, ItemResponse, Kind,
    LibraryError, MAX_BLOB_BYTES, MAX_CATALOG_LIMIT, MAX_ITEM_RESPONSE_BYTES, MAX_JSON_BYTES,
    MAX_MANIFEST_BYTES, MAX_MOVES, MAX_SIGNATURE_BYTES, PublicKey, SignedVersion, Version,
    VersionNumber, VersionSignature, check_blob_size, check_signed_version,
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
pub fn percent_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";

    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

/// True when the dotted version `app` is at least `min` (`0.15.0`, `1.2`): compared number by
/// number, a missing number counts as 0. `None` when either text is not 1 to 4 dot-separated
/// decimal numbers.
pub fn version_at_least(app: &str, min: &str) -> Option<bool> {
    let parse = |text: &str| -> Option<Vec<u64>> {
        let parts: Vec<&str> = text.split('.').collect();
        if parts.is_empty() || parts.len() > 4 {
            return None;
        }
        parts
            .into_iter()
            .map(|part| {
                if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                    None
                } else {
                    part.parse().ok()
                }
            })
            .collect()
    };

    let app = parse(app)?;
    let min = parse(min)?;
    for i in 0..app.len().max(min.len()) {
        let a = app.get(i).copied().unwrap_or(0);
        let b = min.get(i).copied().unwrap_or(0);
        if a != b {
            return Some(a > b);
        }
    }
    Some(true)
}

/// A connected library: the handshake has been read and checked.
pub struct Client {
    transport: Arc<dyn Transport>,
    root: String,
    handshake: Handshake,
}

fn json_headers() -> Vec<(String, String)> {
    vec![("Accept".to_string(), "application/json".to_string())]
}

fn check_url(url: &str, https_only: bool) -> Result<(), LibraryError> {
    let rest = if let Some(rest) = url.strip_prefix("https://") {
        rest
    } else if !https_only {
        url.strip_prefix("http://")
            .ok_or_else(|| LibraryError::BadUrl("must start with http:// or https://".into()))?
    } else {
        return Err(LibraryError::BadUrl("must start with https://".into()));
    };
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(LibraryError::BadUrl(
            "contains whitespace or control characters".into(),
        ));
    }
    if rest.split('/').next().unwrap_or("").is_empty() {
        return Err(LibraryError::BadUrl("has no host".into()));
    }
    Ok(())
}

pub(crate) fn check_version_answer(
    version: &Version,
    id: &Id,
    number: VersionNumber,
) -> Result<(), LibraryError> {
    if !version.kind.is_known() {
        return Err(LibraryError::UnknownKind(version.kind.as_str().to_owned()));
    }
    if &version.id != id || version.version != number {
        return Err(LibraryError::BadResponse(
            "the version answer does not match the request".into(),
        ));
    }
    Ok(())
}

impl Client {
    /// Reads `GET {root}/v1` and follows `base` moves. See the spec for the rules and the order
    /// of the checks. `app_version` is Drydock's own version, such as `0.13.4`.
    pub fn connect(
        transport: Arc<dyn Transport>,
        root: &str,
        app_version: &str,
    ) -> Result<Client, LibraryError> {
        check_url(root, false)?;
        let mut root = root.trim_end_matches('/').to_owned();
        let mut moves = 0;

        loop {
            let url = format!("{root}/v1");
            let body = transport
                .get(&url, &json_headers(), MAX_JSON_BYTES)
                .map_err(LibraryError::from)?;
            let handshake: Handshake = serde_json::from_slice(&body)
                .map_err(|e| LibraryError::BadResponse(format!("bad handshake: {e}")))?;

            if handshake.api != API_VERSION {
                return Err(LibraryError::UnsupportedApi(handshake.api));
            }
            if handshake.library.is_empty()
                || !handshake
                    .library
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(LibraryError::BadResponse(
                    "the library id is not letters, digits, '-' or '_'".into(),
                ));
            }
            match version_at_least(app_version, &handshake.min_client) {
                None => {
                    return Err(LibraryError::BadResponse(
                        "the handshake's min_client is not a version".into(),
                    ));
                }
                Some(false) => {
                    return Err(LibraryError::NeedsNewerClient {
                        min_client: handshake.min_client.clone(),
                    });
                }
                Some(true) => {}
            }

            if let Some(base) = &handshake.base {
                let base = base.trim_end_matches('/');
                if base == root {
                    return Ok(Client {
                        transport,
                        root,
                        handshake,
                    });
                }
                check_url(base, true)?;
                if moves >= MAX_MOVES {
                    return Err(LibraryError::BadUrl("too many base moves".into()));
                }
                moves += 1;
                root = base.to_owned();
                continue;
            }

            return Ok(Client {
                transport,
                root,
                handshake,
            });
        }
    }

    /// A client from a handshake read earlier: it runs the checks `connect` does on a handshake
    /// it has just read, without a request, and does not follow `base`.
    pub fn resume(
        transport: Arc<dyn Transport>,
        root: &str,
        handshake: Handshake,
        app_version: &str,
    ) -> Result<Client, LibraryError> {
        check_url(root, false)?;
        let root = root.trim_end_matches('/').to_owned();

        if handshake.api != API_VERSION {
            return Err(LibraryError::UnsupportedApi(handshake.api));
        }
        match version_at_least(app_version, &handshake.min_client) {
            None => {
                return Err(LibraryError::BadResponse(
                    "the handshake's min_client is not a version".into(),
                ));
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
        let body = self
            .transport
            .get(&url, &json_headers(), MAX_JSON_BYTES)
            .map_err(LibraryError::from)?;
        let mut page: CatalogPage = serde_json::from_slice(&body)
            .map_err(|e| LibraryError::BadResponse(format!("bad catalog page: {e}")))?;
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
        let body = self
            .transport
            .get(&url, &json_headers(), MAX_JSON_BYTES)
            .map_err(LibraryError::from)?;
        serde_json::from_slice(&body)
            .map_err(|e| LibraryError::BadResponse(format!("bad category tree: {e}")))
    }

    /// `GET /v1/items/{id}`: the item and its latest version. An unknown kind is
    /// `UnknownKind`; an answer for another id, a version of another id or kind, or a latest
    /// version that is not the item's `latest`, is `BadResponse`.
    pub fn item(&self, id: &Id) -> Result<ItemResponse, LibraryError> {
        let url = format!("{}/v1/items/{}", self.root, id.as_str());
        let body = self
            .transport
            .get(&url, &json_headers(), MAX_ITEM_RESPONSE_BYTES)
            .map_err(LibraryError::from)?;
        let response: ItemResponse = serde_json::from_slice(&body)
            .map_err(|e| LibraryError::BadResponse(format!("bad item answer: {e}")))?;

        if !response.item.kind.is_known() {
            return Err(LibraryError::UnknownKind(
                response.item.kind.as_str().to_owned(),
            ));
        }
        if &response.item.id != id
            || &response.version.id != id
            || response.version.kind != response.item.kind
            || response.version.version != response.item.latest
        {
            return Err(LibraryError::BadResponse(
                "the item answer does not match the request".into(),
            ));
        }
        response.version.validate()?;
        Ok(response)
    }

    /// `GET /v1/items/{id}/versions/{n}`; the same checks, against the id and `n`.
    pub fn version(&self, id: &Id, number: VersionNumber) -> Result<Version, LibraryError> {
        let url = format!("{}/v1/items/{}/versions/{number}", self.root, id.as_str());
        let body = self
            .transport
            .get(&url, &json_headers(), MAX_MANIFEST_BYTES as u64)
            .map_err(LibraryError::from)?;
        let version = Version::from_json(&body)?;
        check_version_answer(&version, id, number)?;
        Ok(version)
    }

    /// The manifest and then its signature, checked against `keys` before the manifest is
    /// parsed. A library without a signature for the version is `NotSigned`.
    pub fn signed_version(
        &self,
        id: &Id,
        number: VersionNumber,
        keys: &[PublicKey],
    ) -> Result<SignedVersion, LibraryError> {
        let manifest_url = format!("{}/v1/items/{}/versions/{number}", self.root, id.as_str());
        let manifest = self
            .transport
            .get(&manifest_url, &json_headers(), MAX_MANIFEST_BYTES as u64)
            .map_err(LibraryError::from)?;
        let signature_url = format!("{manifest_url}/signature");
        let signed = self
            .transport
            .get(&signature_url, &json_headers(), MAX_SIGNATURE_BYTES)
            .map_err(|e| match LibraryError::from(e) {
                LibraryError::NotFound => LibraryError::NotSigned,
                other => other,
            })?;
        let signature = VersionSignature::from_json(&signed)?;
        let version = check_signed_version(id, number, &manifest, &signature, keys)?;
        Ok(SignedVersion {
            version,
            manifest,
            signature,
        })
    }

    /// `GET /v1/blobs/{hash}`: the bytes, checked against `hash` (`HashMismatch`) and, when
    /// `size` is given, against it (`SizeMismatch`). A `size` over the blob limit is `TooLarge`
    /// before any request.
    pub fn blob(&self, hash: &BlobHash, size: Option<u64>) -> Result<Vec<u8>, LibraryError> {
        if let Some(size) = size {
            check_blob_size(size)?;
        }
        let max_bytes = size.unwrap_or(MAX_BLOB_BYTES);
        let url = format!("{}/v1/blobs/{}", self.root, hash.as_str());
        let bytes = self
            .transport
            .get(&url, &[], max_bytes)
            .map_err(LibraryError::from)?;

        if let Some(expected) = size {
            let actual = bytes.len() as u64;
            if actual != expected {
                return Err(LibraryError::SizeMismatch { expected, actual });
            }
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
