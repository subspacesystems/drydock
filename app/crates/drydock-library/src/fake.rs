// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! An in-memory library server for tests: a [`drydock_net::Transport`] that answers the
//! protocol's requests from data the test adds. It is part of the crate (not test-only) so the
//! cache, the library source and the panel can test against it too. It never touches the network.
//! This file is finished: `tests/fake_server.rs` pins its behaviour.
//!
//! The catalog and category answers follow `docs/library-protocol.md`: `q` is a case-insensitive
//! match of every word against title, tags and category; `category` matches the path or anything
//! below it; items come in id order; a cursor is `c<offset>`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use drydock_net::{Transport, TransportError};
use ed25519_dalek::{Signer, SigningKey};

use crate::{
    BlobHash, CatalogPage, CategoryNode, CategoryTree, Handshake, Item, ItemResponse, ItemSummary,
    PublicKey, Version,
};

/// One request the fake saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Default)]
struct Inner {
    roots: BTreeMap<String, Handshake>,
    items: Vec<(Item, Vec<Version>)>,
    blobs: HashMap<String, Vec<u8>>,
    raw: HashMap<String, Vec<u8>>,
    status: HashMap<String, u16>,
    offline: bool,
    signing_key: Option<SigningKey>,
    page_size: usize,
    log: Vec<Request>,
}

/// The fake server. Several roots can answer at once (to test `base` moves); they share one
/// catalog and differ in their handshake.
pub struct FakeServer {
    inner: Mutex<Inner>,
}

impl FakeServer {
    /// A server answering at `root` (such as `https://lib.test`, no trailing slash) with
    /// `handshake`. The catalog is empty and a page holds 2 items.
    pub fn new(root: &str, handshake: Handshake) -> FakeServer {
        let mut inner = Inner {
            page_size: 2,
            ..Inner::default()
        };
        inner.roots.insert(root.to_owned(), handshake);
        FakeServer {
            inner: Mutex::new(inner),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("fake server lock")
    }

    /// Also answer at `root`, with its own handshake (replaces an earlier one).
    pub fn set_root(&self, root: &str, handshake: Handshake) {
        self.lock().roots.insert(root.to_owned(), handshake);
    }

    /// Add an item with all its published versions (the item's `latest` must be one of them).
    pub fn add_item(&self, item: Item, versions: Vec<Version>) {
        let mut inner = self.lock();
        inner.items.push((item, versions));
        inner.items.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    }

    /// Serve `bytes` under their real hash, and return it.
    pub fn add_blob(&self, bytes: &[u8]) -> BlobHash {
        let hash = BlobHash::of(bytes);
        self.lock()
            .blobs
            .insert(hash.as_str().to_owned(), bytes.to_vec());
        hash
    }

    /// Serve `bytes` under `hash` whatever their real hash is (to test tampering).
    pub fn add_blob_as(&self, hash: &BlobHash, bytes: &[u8]) {
        self.lock()
            .blobs
            .insert(hash.as_str().to_owned(), bytes.to_vec());
    }

    /// Answer the request whose path and query (after the root) are exactly `path_and_query`,
    /// such as `/v1/catalog?q=oak`, with `body` instead of the normal answer.
    pub fn set_raw(&self, path_and_query: &str, body: &[u8]) {
        self.lock()
            .raw
            .insert(path_and_query.to_owned(), body.to_vec());
    }

    /// Answer that path and query with HTTP status `code`.
    pub fn set_status(&self, path_and_query: &str, code: u16) {
        self.lock().status.insert(path_and_query.to_owned(), code);
    }

    /// From now on answer `.../versions/{n}/signature` for every version, signing the manifest
    /// bytes this server generates for it with the Ed25519 key made from `seed`. Calling it
    /// again changes the key. Returns the public key. Without it those requests are 404.
    pub fn sign_with(&self, seed: [u8; 32]) -> PublicKey {
        let key = SigningKey::from_bytes(&seed);
        let public = PublicKey::new(key.verifying_key().to_bytes());
        self.lock().signing_key = Some(key);
        public
    }

    /// While true every request fails with `TransportError::Offline`.
    pub fn set_offline(&self, offline: bool) {
        self.lock().offline = offline;
    }

    /// Items per catalog page (at least 1).
    pub fn set_page_size(&self, n: usize) {
        self.lock().page_size = n.max(1);
    }

    /// Every request so far, oldest first.
    pub fn requests(&self) -> Vec<Request> {
        self.lock().log.clone()
    }

    /// Just the URLs of [`FakeServer::requests`].
    pub fn urls(&self) -> Vec<String> {
        self.lock().log.iter().map(|r| r.url.clone()).collect()
    }

    pub fn clear_requests(&self) {
        self.lock().log.clear();
    }

    fn respond(&self, url: &str, headers: &[(String, String)]) -> Result<Vec<u8>, TransportError> {
        let mut inner = self.lock();
        inner.log.push(Request {
            url: url.to_owned(),
            headers: headers.to_vec(),
        });
        if inner.offline {
            return Err(TransportError::Offline);
        }
        // The longest root that is a prefix of the URL at a path boundary.
        let root = inner
            .roots
            .keys()
            .filter(|r| {
                url.strip_prefix(r.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
            .max_by_key(|r| r.len())
            .cloned()
            .ok_or(TransportError::Offline)?;
        let rel = &url[root.len()..];
        if let Some(code) = inner.status.get(rel) {
            return Err(TransportError::Http(*code));
        }
        if let Some(body) = inner.raw.get(rel) {
            return Ok(body.clone());
        }
        let (path, query) = rel.split_once('?').unwrap_or((rel, ""));
        let json = |v: &dyn Fn() -> Result<Vec<u8>, serde_json::Error>| {
            v().map_err(|e| TransportError::Other(e.to_string()))
        };
        match path {
            "/v1" => json(&|| serde_json::to_vec(&inner.roots[&root])),
            "/v1/catalog" => {
                let page = catalog(&inner, query)?;
                json(&|| serde_json::to_vec(&page))
            }
            "/v1/categories" => {
                let tree = categories(&inner, query);
                json(&|| serde_json::to_vec(&tree))
            }
            _ => {
                if let Some(hash) = path.strip_prefix("/v1/blobs/") {
                    return inner
                        .blobs
                        .get(hash)
                        .cloned()
                        .ok_or(TransportError::Http(404));
                }
                let rest = path
                    .strip_prefix("/v1/items/")
                    .ok_or(TransportError::Http(404))?;
                let (rest, wants_signature) = match rest.strip_suffix("/signature") {
                    Some(rest) => (rest, true),
                    None => (rest, false),
                };
                let (id, number) = match rest.rsplit_once("/versions/") {
                    Some((id, n)) => (
                        id,
                        Some(n.parse::<u32>().map_err(|_| TransportError::Http(404))?),
                    ),
                    None => (rest, None),
                };
                if wants_signature && number.is_none() {
                    return Err(TransportError::Http(404));
                }
                let (item, versions) = inner
                    .items
                    .iter()
                    .find(|(item, _)| item.id.as_str() == id)
                    .ok_or(TransportError::Http(404))?;
                let wanted = number.unwrap_or(item.latest);
                let version = versions
                    .iter()
                    .find(|v| v.version == wanted)
                    .ok_or(TransportError::Http(404))?;
                if wants_signature {
                    let key = inner
                        .signing_key
                        .as_ref()
                        .ok_or(TransportError::Http(404))?;
                    let manifest = json(&|| serde_json::to_vec(version))?;
                    let sig = key.sign(&manifest).to_bytes();
                    let public = PublicKey::new(key.verifying_key().to_bytes());
                    let mut sig_hex = String::with_capacity(128);
                    for b in sig {
                        use std::fmt::Write as _;
                        write!(&mut sig_hex, "{b:02x}").expect("writing to a String cannot fail");
                    }
                    Ok(format!(
                        r#"{{"key_id":"{}","signature":"{sig_hex}"}}"#,
                        public.key_id()
                    )
                    .into_bytes())
                } else if number.is_some() {
                    json(&|| serde_json::to_vec(version))
                } else {
                    let answer = ItemResponse {
                        item: item.clone(),
                        version: version.clone(),
                    };
                    json(&|| serde_json::to_vec(&answer))
                }
            }
        }
    }
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = s.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn params(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), decode(v))
        })
        .collect()
}

fn in_category(item: &Item, wanted: &str) -> bool {
    item.category == wanted || item.category.starts_with(&format!("{wanted}/"))
}

fn catalog(inner: &Inner, query: &str) -> Result<CatalogPage, TransportError> {
    let p = params(query);
    let words: Vec<String> = p
        .get("q")
        .map(|q| q.split_whitespace().map(str::to_lowercase).collect())
        .unwrap_or_default();
    let matches: Vec<&(Item, Vec<Version>)> = inner
        .items
        .iter()
        .filter(|(item, _)| {
            let hay =
                format!("{} {} {}", item.title, item.tags.join(" "), item.category).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
                && p.get("kind").is_none_or(|k| item.kind.as_str() == k)
                && p.get("category").is_none_or(|c| in_category(item, c))
                && p.get("tag").is_none_or(|t| item.tags.contains(t))
                && p.get("region")
                    .is_none_or(|r| item.region.as_deref() == Some(r))
        })
        .collect();
    let offset = match p.get("cursor") {
        None => 0,
        Some(c) => c
            .strip_prefix('c')
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or(TransportError::Http(400))?,
    };
    let size = p
        .get("limit")
        .and_then(|l| l.parse::<usize>().ok())
        .map_or(inner.page_size, |l| l.clamp(1, inner.page_size));
    let end = (offset + size).min(matches.len());
    let items = matches
        .get(offset..end)
        .unwrap_or_default()
        .iter()
        .map(|(item, versions)| ItemSummary {
            id: item.id.clone(),
            kind: item.kind.clone(),
            title: item.title.clone(),
            tags: item.tags.clone(),
            latest: item.latest,
            thumb: versions
                .iter()
                .find(|v| v.version == item.latest)
                .and_then(|v| v.files.get("thumb.png"))
                .map(|f| f.sha256.clone()),
        })
        .collect();
    Ok(CatalogPage {
        items,
        next: (end < matches.len()).then(|| format!("c{end}")),
    })
}

#[derive(Default)]
struct Tree {
    count: u64,
    children: BTreeMap<String, Tree>,
}

fn categories(inner: &Inner, query: &str) -> CategoryTree {
    let p = params(query);
    let mut root = Tree::default();
    for (item, _) in &inner.items {
        if item.category.is_empty() || p.get("kind").is_some_and(|k| item.kind.as_str() != k) {
            continue;
        }
        let mut node = &mut root;
        for segment in item.category.split('/') {
            node = node.children.entry(segment.to_owned()).or_default();
            node.count += 1;
        }
    }
    fn convert(tree: &BTreeMap<String, Tree>) -> Vec<CategoryNode> {
        tree.iter()
            .map(|(name, t)| CategoryNode {
                name: name.clone(),
                count: t.count,
                children: convert(&t.children),
            })
            .collect()
    }
    CategoryTree {
        categories: convert(&root.children),
    }
}

impl Transport for FakeServer {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        max_bytes: u64,
    ) -> Result<Vec<u8>, TransportError> {
        let body = self.respond(url, headers)?;
        if body.len() as u64 > max_bytes {
            return Err(TransportError::TooLarge);
        }
        Ok(body)
    }

    fn download(
        &self,
        url: &str,
        headers: &[(String, String)],
        max_bytes: u64,
        dest: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), TransportError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(TransportError::Cancelled);
        }
        let body = self.get(url, headers, max_bytes)?;
        std::fs::write(dest, &body).map_err(|e| TransportError::Io(e.kind()))?;
        progress(body.len() as u64);
        Ok(())
    }
}
