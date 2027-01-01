// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The library's on-disk cache and the client that uses it. Behaviour:
//! `docs/specs/m14-library-cache.md`. The directory layout inside a library's folder is this
//! file's own business (tests reach files only through [`Cache::blob_path`] and
//! [`Cache::entry_path`]).

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use drydock_net::Transport;
use serde::{Deserialize, Serialize};

use crate::{
    BlobHash, CatalogPage, CatalogQuery, CategoryTree, Client, Handshake, Id, ItemResponse, Kind,
    LibraryError, Version, VersionNumber, VersionSignature, check_signed_version, percent_encode,
};

/// How long a handshake, catalog page, category tree or item answer counts as fresh, in seconds.
pub const DEFAULT_FRESH_SECS: u64 = 300;
/// The default cap on the blobs of one library's cache: 512 MiB.
pub const DEFAULT_MAX_BLOB_BYTES: u64 = 512 * 1024 * 1024;
/// A leftover temporary file older than this (by the clock) is deleted when a cache is opened.
pub const TEMP_MAX_AGE_SECS: u64 = 3600;

/// Where the cache gets the time (Unix seconds). Tests use [`ManualClock`].
pub trait Clock: Send + Sync {
    fn now_secs(&self) -> u64;
}

/// The real clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_secs(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// A clock a test moves by hand.
pub struct ManualClock {
    secs: AtomicU64,
}

impl ManualClock {
    pub fn new(start_secs: u64) -> ManualClock {
        ManualClock {
            secs: AtomicU64::new(start_secs),
        }
    }

    pub fn set(&self, secs: u64) {
        self.secs.store(secs, Ordering::Relaxed);
    }

    pub fn advance(&self, secs: u64) {
        self.secs.fetch_add(secs, Ordering::Relaxed);
    }
}

impl Clock for ManualClock {
    fn now_secs(&self) -> u64 {
        self.secs.load(Ordering::Relaxed)
    }
}

/// The cache's two knobs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheConfig {
    /// Freshness of the short-lived answers, in seconds. An answer fetched `age` seconds ago is
    /// fresh while `age < fresh_secs`.
    pub fresh_secs: u64,
    /// The most blob bytes kept for the library; the least recently used go first.
    pub max_blob_bytes: u64,
}

impl Default for CacheConfig {
    /// [`DEFAULT_FRESH_SECS`] and [`DEFAULT_MAX_BLOB_BYTES`].
    fn default() -> CacheConfig {
        CacheConfig {
            fresh_secs: DEFAULT_FRESH_SECS,
            max_blob_bytes: DEFAULT_MAX_BLOB_BYTES,
        }
    }
}

/// A stored short-lived answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub body: Vec<u8>,
    /// The clock's seconds when it was stored.
    pub fetched_at: u64,
}

#[derive(Serialize, Deserialize)]
struct StoredEntry {
    key: String,
    fetched_at: u64,
    body: Vec<u8>,
}

/// One library's folder on disk: blobs by hash and small keyed entries. No network here.
/// Handles to the same folder (several in one process, or in two Drydock processes) may be used
/// at once.
pub struct Cache {
    dir: PathBuf,
    library: String,
    config: CacheConfig,
    clock: Arc<dyn Clock>,
}

fn library_is_safe(library: &str) -> bool {
    !library.is_empty()
        && library.len() <= 64
        && library
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn now_from_metadata(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn remove_old_temps(dir: &Path, now: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            remove_old_temps(&path, now);
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(".tmp"))
        {
            let old = now_from_metadata(&path);
            if old.saturating_add(TEMP_MAX_AGE_SECS) < now {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

fn temp_path(parent: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".tmp-{}-{n}", std::process::id()))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temp = temp_path(parent);
    let result = fs::write(&temp, bytes).and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn touch(path: &Path, secs: u64) -> io::Result<()> {
    let file = fs::OpenOptions::new().write(true).open(path)?;
    file.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
}

struct BlobFile {
    path: PathBuf,
    name: String,
    len: u64,
    modified: u64,
}

fn collect_blobs(dir: &Path, out: &mut Vec<BlobFile>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_dir() {
            collect_blobs(&path, out);
        } else if !name.starts_with(".tmp") {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            out.push(BlobFile {
                name: name.to_owned(),
                len: metadata.len(),
                modified: now_from_metadata(&path),
                path,
            });
        }
    }
}

impl Cache {
    /// Opens (creating when needed) `root/<library>`. `library` is the library's id: 1 to 64
    /// characters of `a-z A-Z 0-9 - _`; anything else is `ErrorKind::InvalidInput`. Deletes
    /// leftover temporary files older than [`TEMP_MAX_AGE_SECS`].
    pub fn open(
        root: &Path,
        library: &str,
        config: CacheConfig,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Cache> {
        if !library_is_safe(library) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the library id is not a safe folder name",
            ));
        }
        let dir = root.join(library);
        fs::create_dir_all(&dir)?;
        let cache = Cache {
            dir,
            library: library.to_owned(),
            config,
            clock,
        };
        remove_old_temps(&cache.dir, cache.now());
        Ok(cache)
    }

    /// The library's folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn library(&self) -> &str {
        &self.library
    }

    pub fn config(&self) -> &CacheConfig {
        &self.config
    }

    /// The clock's seconds now.
    pub fn now(&self) -> u64 {
        self.clock.now_secs()
    }

    /// The file a blob is (or would be) kept in; its file name is the hash.
    pub fn blob_path(&self, hash: &BlobHash) -> PathBuf {
        let hash = hash.as_str();
        self.dir.join("blobs").join(&hash[..2]).join(hash)
    }

    /// The file an entry is (or would be) kept in.
    pub fn entry_path(&self, key: &str) -> PathBuf {
        self.dir
            .join("meta")
            .join(BlobHash::of(key.as_bytes()).as_str())
    }

    /// Stores `bytes` under their SHA-256, atomically, marks it used now, then evicts blobs
    /// (least recently used first, never this one) until the total is within the cap.
    pub fn put_blob(&self, bytes: &[u8]) -> io::Result<BlobHash> {
        let hash = BlobHash::of(bytes);
        let path = self.blob_path(&hash);
        write_atomic(&path, bytes)?;
        if let Err(error) = touch(&path, self.now())
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        self.evict(&path);
        Ok(hash)
    }

    fn evict(&self, keep: &Path) {
        loop {
            let mut files = Vec::new();
            collect_blobs(&self.dir.join("blobs"), &mut files);
            let total: u64 = files.iter().map(|f| f.len).sum();
            if total <= self.config.max_blob_bytes {
                break;
            }
            let victim = files.iter().filter(|f| f.path != keep).min_by(|a, b| {
                a.modified
                    .cmp(&b.modified)
                    .then_with(|| a.name.cmp(&b.name))
            });
            let Some(victim) = victim else {
                break;
            };
            if fs::remove_file(&victim.path).is_err() && victim.path.exists() {
                break;
            }
        }
    }

    /// The blob, after hashing the file again. A file whose hash is not its name is deleted and
    /// gives `None`. A hit is marked used now.
    pub fn get_blob(&self, hash: &BlobHash) -> Option<Vec<u8>> {
        let path = self.blob_path(hash);
        let bytes = fs::read(&path).ok()?;
        if BlobHash::of(&bytes) != *hash {
            let _ = fs::remove_file(&path);
            return None;
        }
        let _ = touch(&path, self.now());
        Some(bytes)
    }

    /// The total size of the stored blobs.
    pub fn blob_bytes(&self) -> u64 {
        let mut files = Vec::new();
        collect_blobs(&self.dir.join("blobs"), &mut files);
        files.iter().map(|f| f.len).sum()
    }

    /// Stores `body` under `key` atomically, with the time now.
    pub fn put_entry(&self, key: &str, body: &[u8]) -> io::Result<()> {
        let record = StoredEntry {
            key: key.to_owned(),
            fetched_at: self.now(),
            body: body.to_vec(),
        };
        let bytes = serde_json::to_vec(&record)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        write_atomic(&self.entry_path(key), &bytes)
    }

    /// The entry for `key`. A file that cannot be read back (damaged, or another key's) is
    /// deleted and gives `None`.
    pub fn get_entry(&self, key: &str) -> Option<Entry> {
        let path = self.entry_path(key);
        let bytes = fs::read(&path).ok()?;
        match serde_json::from_slice::<StoredEntry>(&bytes) {
            Ok(record) if record.key == key => Some(Entry {
                body: record.body,
                fetched_at: record.fetched_at,
            }),
            _ => {
                let _ = fs::remove_file(&path);
                None
            }
        }
    }
}

/// Where an answer came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Just fetched from the library.
    Network,
    /// From the cache, fresh (or immutable), no request sent for it.
    Cache,
    /// From the cache, older than the freshness limit: the library could not be reached, or
    /// offline mode is on.
    Stale,
}

/// An answer and how it was obtained.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer<T> {
    pub value: T,
    pub origin: Origin,
    /// Seconds since the data was fetched (0 for `Network`).
    pub age_secs: u64,
    /// True when the library was not reached for this answer because offline mode is on or the
    /// library did not answer: a `Stale` answer, or any cached answer in offline mode. The panel
    /// shows its "offline" notice from this.
    pub offline: bool,
}

const HANDSHAKE_KEY: &str = "handshake";

#[derive(Serialize, Deserialize)]
struct StoredHandshake {
    handshake: Handshake,
    root: String,
}

fn version_key(id: &Id, number: VersionNumber) -> String {
    format!("version:{}@{number}", id.as_str())
}

fn signed_version_key(id: &Id, number: VersionNumber) -> String {
    format!("signed-version:{}@{number}", id.as_str())
}

#[derive(Serialize, Deserialize)]
struct StoredSignedVersion {
    key_id: String,
    signature: String,
    manifest: String,
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut hex, "{byte:02x}").expect("writing to a String cannot fail");
    }
    hex
}

fn item_key(id: &Id) -> String {
    format!("item:{}", id.as_str())
}

fn catalog_key(query: &CatalogQuery) -> String {
    let kind = query
        .kind
        .as_ref()
        .map(|k| format!("S{}", percent_encode(k.as_str())))
        .unwrap_or_else(|| "N".to_owned());
    let cursor = query
        .cursor
        .as_ref()
        .map(|c| format!("S{}", percent_encode(c)))
        .unwrap_or_else(|| "N".to_owned());
    let limit = query
        .limit
        .map(|l| format!("S{l}"))
        .unwrap_or_else(|| "N".to_owned());
    format!(
        "catalog:q=S{}&kind={kind}&category=S{}&tag=S{}&region=S{}&cursor={cursor}&limit={limit}",
        percent_encode(&query.q),
        percent_encode(&query.category),
        percent_encode(&query.tag),
        percent_encode(&query.region),
    )
}

fn categories_key(kind: Option<&Kind>) -> String {
    let kind = kind
        .map(|k| format!("S{}", percent_encode(k.as_str())))
        .unwrap_or_else(|| "N".to_owned());
    format!("categories:{kind}")
}

fn stale_fallback(error: &LibraryError) -> bool {
    matches!(
        error,
        LibraryError::Offline | LibraryError::Http(_) | LibraryError::Transport(_)
    )
}

/// A [`crate::Client`] with a [`Cache`] behind it.
pub struct CachedClient {
    transport: Arc<dyn Transport>,
    root: String,
    app_version: String,
    cache: Cache,
    trusted_keys: Vec<crate::PublicKey>,
    offline: AtomicBool,
    connection: Mutex<Option<(Arc<Client>, u64)>>,
}

impl CachedClient {
    /// No request is sent here. `root` is where to start; a stored handshake may name a moved
    /// root, which is used instead.
    pub fn new(
        transport: Arc<dyn Transport>,
        root: &str,
        app_version: &str,
        cache: Cache,
    ) -> CachedClient {
        CachedClient {
            transport,
            root: root.to_owned(),
            app_version: app_version.to_owned(),
            cache,
            trusted_keys: Vec::new(),
            offline: AtomicBool::new(false),
            connection: Mutex::new(None),
        }
    }

    /// Requires every version manifest to be signed by one of `keys`
    /// (`docs/specs/m21-library-signed-cache.md`). An empty list requires no signature.
    pub fn with_trusted_keys(mut self, keys: Vec<crate::PublicKey>) -> CachedClient {
        self.trusted_keys = keys;
        self
    }

    pub fn cache(&self) -> &Cache {
        &self.cache
    }

    /// Offline mode: while on, no request is sent; see the spec.
    pub fn set_offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::Relaxed);
    }

    pub fn is_offline(&self) -> bool {
        self.offline.load(Ordering::Relaxed)
    }

    /// The root URL in use now: the stored (moved) one if there is one, else the one given to
    /// [`CachedClient::new`]. The caller stores it so the next run starts there.
    pub fn root(&self) -> String {
        self.stored_handshake()
            .map(|stored| stored.root)
            .unwrap_or_else(|| self.root.clone())
    }

    fn age(&self, fetched_at: u64) -> u64 {
        self.cache.now().saturating_sub(fetched_at)
    }

    fn is_fresh(&self, age: u64) -> bool {
        age < self.cache.config().fresh_secs
    }

    fn stored_handshake(&self) -> Option<StoredHandshake> {
        let entry = self.cache.get_entry(HANDSHAKE_KEY)?;
        serde_json::from_slice(&entry.body).ok()
    }

    /// The library's title from the stored handshake, when there is one. Sends no request.
    pub fn library_title(&self) -> Option<String> {
        self.stored_handshake().map(|stored| stored.handshake.title)
    }

    fn stored_handshake_with_age(&self) -> Option<(StoredHandshake, u64)> {
        let entry = self.cache.get_entry(HANDSHAKE_KEY)?;
        let stored = serde_json::from_slice(&entry.body).ok()?;
        Some((stored, self.age(entry.fetched_at)))
    }

    fn check_library(&self, handshake: &Handshake) -> Result<(), LibraryError> {
        if handshake.library == self.cache.library() {
            Ok(())
        } else {
            Err(LibraryError::BadResponse(format!(
                "library {:?} cannot fill {:?}'s cache",
                handshake.library,
                self.cache.library()
            )))
        }
    }

    fn store_handshake(&self, handshake: &Handshake, root: &str) {
        let stored = StoredHandshake {
            handshake: handshake.clone(),
            root: root.to_owned(),
        };
        if let Ok(bytes) = serde_json::to_vec(&stored) {
            let _ = self.cache.put_entry(HANDSHAKE_KEY, &bytes);
        }
    }

    fn remember_connection(&self, client: Arc<Client>) {
        let now = self.cache.now();
        *self
            .connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((client, now));
    }

    fn connected_client(&self) -> Result<Arc<Client>, LibraryError> {
        if self.is_offline() {
            return Err(LibraryError::Offline);
        }
        let now = self.cache.now();
        if let Some((client, made_at)) = self
            .connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            && now.saturating_sub(*made_at) < self.cache.config().fresh_secs
        {
            return Ok(Arc::clone(client));
        }
        if let Some((stored, age)) = self.stored_handshake_with_age()
            && self.is_fresh(age)
        {
            self.check_library(&stored.handshake)?;
            let client = Arc::new(Client::resume(
                self.transport.clone(),
                &stored.root,
                stored.handshake,
                &self.app_version,
            )?);
            self.remember_connection(Arc::clone(&client));
            return Ok(client);
        }
        let client = Arc::new(Client::connect(
            self.transport.clone(),
            &self.root(),
            &self.app_version,
        )?);
        self.check_library(client.handshake())?;
        self.store_handshake(client.handshake(), client.root());
        self.remember_connection(Arc::clone(&client));
        Ok(client)
    }

    fn read_entry<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<(T, u64)> {
        let entry = self.cache.get_entry(key)?;
        let value = serde_json::from_slice(&entry.body).ok()?;
        Some((value, self.age(entry.fetched_at)))
    }

    fn short_lived<T>(
        &self,
        key: &str,
        fetch: impl FnOnce(&Client) -> Result<T, LibraryError>,
    ) -> Result<Answer<T>, LibraryError>
    where
        T: Serialize + serde::de::DeserializeOwned,
    {
        let mut old = self.read_entry::<T>(key);
        if let Some((value, age)) = old.take() {
            if self.is_fresh(age) {
                return Ok(Answer {
                    value,
                    origin: Origin::Cache,
                    age_secs: age,
                    offline: self.is_offline(),
                });
            }
            old = Some((value, age));
        }
        if self.is_offline() {
            if let Some((value, age)) = old {
                let origin = if self.is_fresh(age) {
                    Origin::Cache
                } else {
                    Origin::Stale
                };
                return Ok(Answer {
                    value,
                    origin,
                    age_secs: age,
                    offline: true,
                });
            }
            return Err(LibraryError::Offline);
        }
        let result = self.connected_client().and_then(|client| fetch(&client));
        match result {
            Ok(value) => {
                if let Ok(bytes) = serde_json::to_vec(&value) {
                    let _ = self.cache.put_entry(key, &bytes);
                }
                Ok(Answer {
                    value,
                    origin: Origin::Network,
                    age_secs: 0,
                    offline: false,
                })
            }
            Err(error) => {
                if stale_fallback(&error)
                    && let Some((value, age)) = old
                {
                    return Ok(Answer {
                        value,
                        origin: Origin::Stale,
                        age_secs: age,
                        offline: true,
                    });
                }
                Err(error)
            }
        }
    }

    pub fn handshake(&self) -> Result<Answer<Handshake>, LibraryError> {
        let mut old = self.stored_handshake_with_age();
        if let Some((stored, _)) = &old {
            self.check_library(&stored.handshake)?;
        }
        if let Some((stored, age)) = old.take() {
            if self.is_fresh(age) {
                return Ok(Answer {
                    value: stored.handshake,
                    origin: Origin::Cache,
                    age_secs: age,
                    offline: self.is_offline(),
                });
            }
            old = Some((stored, age));
        }
        if self.is_offline() {
            if let Some((stored, age)) = old {
                let origin = if self.is_fresh(age) {
                    Origin::Cache
                } else {
                    Origin::Stale
                };
                return Ok(Answer {
                    value: stored.handshake,
                    origin,
                    age_secs: age,
                    offline: true,
                });
            }
            return Err(LibraryError::Offline);
        }
        let result = Client::connect(self.transport.clone(), &self.root(), &self.app_version)
            .and_then(|client| {
                self.check_library(client.handshake())?;
                Ok(client)
            });
        match result {
            Ok(client) => {
                let client = Arc::new(client);
                self.store_handshake(client.handshake(), client.root());
                self.remember_connection(Arc::clone(&client));
                Ok(Answer {
                    value: client.handshake().clone(),
                    origin: Origin::Network,
                    age_secs: 0,
                    offline: false,
                })
            }
            Err(error) => {
                if stale_fallback(&error)
                    && let Some((stored, age)) = old
                {
                    return Ok(Answer {
                        value: stored.handshake,
                        origin: Origin::Stale,
                        age_secs: age,
                        offline: true,
                    });
                }
                Err(error)
            }
        }
    }

    pub fn catalog(&self, query: &CatalogQuery) -> Result<Answer<CatalogPage>, LibraryError> {
        let key = catalog_key(query);
        self.short_lived(&key, |client| client.catalog(query))
    }

    pub fn categories(&self, kind: Option<&Kind>) -> Result<Answer<CategoryTree>, LibraryError> {
        let key = categories_key(kind);
        let mut answer = self.short_lived(&key, |client| client.categories(kind))?;
        answer
            .value
            .categories
            .retain(|c| !(c.children.is_empty() && c.count < 2));
        Ok(answer)
    }

    /// The item and its latest version. Without trusted keys the version is also stored as an
    /// immutable manifest.
    pub fn item(&self, id: &Id) -> Result<Answer<ItemResponse>, LibraryError> {
        let key = item_key(id);
        let store_version = self.trusted_keys.is_empty();
        self.short_lived(&key, |client| {
            let answer = client.item(id)?;
            if store_version && let Ok(bytes) = serde_json::to_vec(&answer.version) {
                let _ = self
                    .cache
                    .put_entry(&version_key(id, answer.version.version), &bytes);
            }
            Ok(answer)
        })
    }

    fn read_signed_version(&self, id: &Id, number: VersionNumber) -> Option<(Version, u64)> {
        let key = signed_version_key(id, number);
        let entry = self.cache.get_entry(&key)?;
        let stored: StoredSignedVersion = serde_json::from_slice(&entry.body).ok()?;
        let signature = VersionSignature::from_json(&entry.body).ok()?;
        let value = check_signed_version(
            id,
            number,
            stored.manifest.as_bytes(),
            &signature,
            &self.trusted_keys,
        )
        .ok()?;
        Some((value, self.age(entry.fetched_at)))
    }

    /// A version's manifest: immutable, so a stored one is always used. With trusted keys only a
    /// signed manifest that checks out is used.
    pub fn version(&self, id: &Id, number: VersionNumber) -> Result<Answer<Version>, LibraryError> {
        if !self.trusted_keys.is_empty() {
            if let Some((value, age)) = self.read_signed_version(id, number) {
                return Ok(Answer {
                    value,
                    origin: Origin::Cache,
                    age_secs: age,
                    offline: self.is_offline(),
                });
            }
            if self.is_offline() {
                return Err(LibraryError::Offline);
            }
            let client = self.connected_client()?;
            let signed = client.signed_version(id, number, &self.trusted_keys)?;
            let key = signed_version_key(id, number);
            if let Ok(manifest) = String::from_utf8(signed.manifest.clone()) {
                let stored = StoredSignedVersion {
                    key_id: signed.signature.key_id.clone(),
                    signature: hex_lower(&signed.signature.signature),
                    manifest,
                };
                if let Ok(bytes) = serde_json::to_vec(&stored) {
                    let _ = self.cache.put_entry(&key, &bytes);
                }
            }
            return Ok(Answer {
                value: signed.version,
                origin: Origin::Network,
                age_secs: 0,
                offline: false,
            });
        }
        let key = version_key(id, number);
        if let Some((value, age)) = self.read_entry::<Version>(&key) {
            return Ok(Answer {
                value,
                origin: Origin::Cache,
                age_secs: age,
                offline: self.is_offline(),
            });
        }
        if self.is_offline() {
            return Err(LibraryError::Offline);
        }
        let client = self.connected_client()?;
        let value = client.version(id, number)?;
        if let Ok(bytes) = serde_json::to_vec(&value) {
            let _ = self.cache.put_entry(&key, &bytes);
        }
        Ok(Answer {
            value,
            origin: Origin::Network,
            age_secs: 0,
            offline: false,
        })
    }

    pub fn blob(
        &self,
        hash: &BlobHash,
        size: Option<u64>,
    ) -> Result<Answer<Vec<u8>>, LibraryError> {
        if let Some(bytes) = self.cache.get_blob(hash) {
            if let Some(expected) = size
                && bytes.len() as u64 != expected
            {
                return Err(LibraryError::SizeMismatch {
                    expected,
                    actual: bytes.len() as u64,
                });
            }
            return Ok(Answer {
                value: bytes,
                origin: Origin::Cache,
                age_secs: 0,
                offline: self.is_offline(),
            });
        }
        if self.is_offline() {
            return Err(LibraryError::Offline);
        }
        let client = self.connected_client()?;
        let value = client.blob(hash, size)?;
        let _ = self.cache.put_blob(&value);
        Ok(Answer {
            value,
            origin: Origin::Network,
            age_secs: 0,
            offline: false,
        })
    }

    /// The blob of `path` in `version`, as [`crate::Client::file`] but through the cache.
    pub fn file(&self, version: &Version, path: &str) -> Result<Answer<Vec<u8>>, LibraryError> {
        let entry = version
            .files
            .get(path)
            .ok_or_else(|| LibraryError::NoSuchFile(path.to_owned()))?;
        self.blob(&entry.sha256, Some(entry.size))
    }
}
