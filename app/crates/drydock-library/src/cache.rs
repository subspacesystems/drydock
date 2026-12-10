// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The library's on-disk cache and the client that uses it. Behaviour:
//! `docs/specs/m14-library-cache.md`. The directory layout inside a library's folder is this
//! file's own business (tests reach files only through [`Cache::blob_path`] and
//! [`Cache::entry_path`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use drydock_net::Transport;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{
    BlobHash, CatalogPage, CatalogQuery, CategoryTree, Client, Handshake, Id, ItemResponse, Kind,
    LibraryError, Version, VersionNumber,
};

/// How long a handshake, catalog page, category tree or item answer counts as fresh, in seconds.
pub const DEFAULT_FRESH_SECS: u64 = 300;
/// The default cap on the blobs of one library's cache: 512 MiB.
pub const DEFAULT_MAX_BLOB_BYTES: u64 = 512 * 1024 * 1024;
/// A leftover temporary file older than this (by the clock) is deleted when a cache is opened.
pub const TEMP_MAX_AGE_SECS: u64 = 3600;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Where the cache gets the time (Unix seconds). Tests use [`ManualClock`].
pub trait Clock: Send + Sync {
    fn now_secs(&self) -> u64;
}

/// The real clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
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
        self.secs.store(secs, Ordering::SeqCst);
    }

    pub fn advance(&self, secs: u64) {
        self.secs.fetch_add(secs, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_secs(&self) -> u64 {
        self.secs.load(Ordering::SeqCst)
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

/// One library's folder on disk: blobs by hash and small keyed entries. No network here.
/// Handles to the same folder (several in one process, or in two Drydock processes) may be used
/// at once.
pub struct Cache {
    dir: PathBuf,
    library: String,
    config: CacheConfig,
    clock: Arc<dyn Clock>,
}

fn library_is_good(library: &str) -> bool {
    !library.is_empty()
        && library.len() <= 64
        && library
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn modified_time(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(UNIX_EPOCH)
}

fn remove_ignoring_missing(path: &Path) {
    let _ = fs::remove_file(path);
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "the file has no parent folder")
    })?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".tmp-{}-{}",
        process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    fs::write(&temp, bytes)?;
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(first) => {
            // Windows refuses to rename over an existing file.
            if fs::remove_file(path).is_ok() && fs::rename(&temp, path).is_ok() {
                Ok(())
            } else {
                let _ = fs::remove_file(&temp);
                Err(first)
            }
        }
    }
}

/// Every file under `dir`, recursively.
fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => all_files(&path, out),
            Ok(_) => out.push(path),
            Err(_) => {}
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
        if !library_is_good(library) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the library id is not a safe folder name",
            ));
        }
        let dir = root.join(library);
        fs::create_dir_all(&dir)?;
        let cache = Cache {
            dir,
            library: library.to_string(),
            config,
            clock,
        };
        cache.remove_old_temporaries();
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
        let name = hash.as_str();
        let prefix = &name[..name.len().min(2)];
        self.dir.join("blobs").join(prefix).join(name)
    }

    /// The file an entry is (or would be) kept in.
    pub fn entry_path(&self, key: &str) -> PathBuf {
        let name = BlobHash::of(key.as_bytes());
        self.dir.join("meta").join(name.as_str())
    }

    /// Stores `bytes` under their SHA-256, atomically, marks it used now, then evicts blobs
    /// (least recently used first, never this one) until the total is within the cap.
    pub fn put_blob(&self, bytes: &[u8]) -> io::Result<BlobHash> {
        let hash = BlobHash::of(bytes);
        let path = self.blob_path(&hash);
        atomic_write(&path, bytes)?;
        self.touch(&path);
        self.evict(&path);
        Ok(hash)
    }

    /// The blob, after hashing the file again. A file whose hash is not its name is deleted and
    /// gives `None`. A hit is marked used now.
    pub fn get_blob(&self, hash: &BlobHash) -> Option<Vec<u8>> {
        let path = self.blob_path(hash);
        let Ok(bytes) = fs::read(&path) else {
            return None;
        };
        if BlobHash::of(&bytes) != *hash {
            remove_ignoring_missing(&path);
            return None;
        }
        self.touch(&path);
        Some(bytes)
    }

    /// The total size of the stored blobs.
    pub fn blob_bytes(&self) -> u64 {
        let mut files = Vec::new();
        all_files(&self.dir.join("blobs"), &mut files);
        files
            .iter()
            .filter_map(|path| fs::metadata(path).ok())
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
            .sum()
    }

    /// Stores `body` under `key` atomically, with the time now.
    pub fn put_entry(&self, key: &str, body: &[u8]) -> io::Result<()> {
        let mut bytes = format!("{key}\n{}\n", self.now()).into_bytes();
        bytes.extend_from_slice(body);
        atomic_write(&self.entry_path(key), &bytes)
    }

    /// The entry for `key`. A file that cannot be read back (damaged, or another key's) is
    /// deleted and gives `None`.
    pub fn get_entry(&self, key: &str) -> Option<Entry> {
        let path = self.entry_path(key);
        let bytes = fs::read(&path).ok()?;
        let mut parts = bytes.splitn(3, |byte| *byte == b'\n');
        let Some(stored_key) = parts.next() else {
            remove_ignoring_missing(&path);
            return None;
        };
        let Some(fetched_at) = parts.next() else {
            remove_ignoring_missing(&path);
            return None;
        };
        let body = parts.next().unwrap_or(&[]).to_vec();
        if stored_key != key.as_bytes() {
            remove_ignoring_missing(&path);
            return None;
        }
        let Ok(fetched_at) = std::str::from_utf8(fetched_at) else {
            remove_ignoring_missing(&path);
            return None;
        };
        let Ok(fetched_at) = fetched_at.parse::<u64>() else {
            remove_ignoring_missing(&path);
            return None;
        };
        Some(Entry { body, fetched_at })
    }

    fn touch(&self, path: &Path) {
        let when = UNIX_EPOCH + Duration::from_secs(self.now());
        if let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
            let _ = file.set_modified(when);
        }
    }

    fn remove_old_temporaries(&self) {
        let now = self.now();
        let cutoff = UNIX_EPOCH + Duration::from_secs(now.saturating_sub(TEMP_MAX_AGE_SECS));
        let mut files = Vec::new();
        all_files(&self.dir, &mut files);
        for path in files {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.starts_with(".tmp") && modified_time(&path) < cutoff {
                remove_ignoring_missing(&path);
            }
        }
    }

    /// Blob files, sorted by use time (oldest first), then file name.
    fn blobs_by_use(&self) -> Vec<(PathBuf, u64, SystemTime)> {
        let mut files = Vec::new();
        all_files(&self.dir.join("blobs"), &mut files);
        let mut blobs: Vec<(PathBuf, u64, SystemTime)> = files
            .into_iter()
            .filter_map(|path| {
                let name = path.file_name()?.to_str()?;
                BlobHash::new(name).ok()?;
                let metadata = fs::metadata(&path).ok()?;
                if !metadata.is_file() {
                    return None;
                }
                Some((
                    path,
                    metadata.len(),
                    metadata.modified().unwrap_or(UNIX_EPOCH),
                ))
            })
            .collect();
        blobs.sort_by(|a, b| {
            a.2.cmp(&b.2).then_with(|| {
                let a = a.0.file_name().unwrap_or_default();
                let b = b.0.file_name().unwrap_or_default();
                a.cmp(b)
            })
        });
        blobs
    }

    fn evict(&self, keep: &Path) {
        let mut total: u64 = self.blobs_by_use().iter().map(|(_, size, _)| size).sum();
        if total <= self.config.max_blob_bytes {
            return;
        }
        for (path, size, _) in self.blobs_by_use() {
            if total <= self.config.max_blob_bytes {
                break;
            }
            if path == keep {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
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

#[derive(Serialize, Deserialize)]
struct StoredHandshake {
    root: String,
    handshake: Handshake,
}

fn answer_is_stale_material(error: &LibraryError) -> bool {
    matches!(
        error,
        LibraryError::Offline | LibraryError::Http(_) | LibraryError::Transport(_)
    )
}

fn catalog_key(query: &CatalogQuery) -> String {
    let kind = query
        .kind
        .as_ref()
        .map(|kind| crate::percent_encode(kind.as_str()))
        .unwrap_or_default();
    let cursor = match &query.cursor {
        Some(cursor) => format!("s:{}", crate::percent_encode(cursor)),
        None => "n".to_string(),
    };
    let limit = query
        .limit
        .map(|limit| limit.to_string())
        .unwrap_or_default();
    format!(
        "catalog|q={}|kind={}|category={}|tag={}|region={}|cursor={}|limit={}",
        crate::percent_encode(&query.q),
        kind,
        crate::percent_encode(&query.category),
        crate::percent_encode(&query.tag),
        crate::percent_encode(&query.region),
        cursor,
        limit
    )
}

fn categories_key(kind: Option<&Kind>) -> String {
    match kind {
        Some(kind) => format!("categories|kind={}", crate::percent_encode(kind.as_str())),
        None => "categories|kind".to_string(),
    }
}

fn item_key(id: &Id) -> String {
    format!("item|{}", id.as_str())
}

fn version_key(id: &Id, number: VersionNumber) -> String {
    format!("version|{}|{number}", id.as_str())
}

/// A [`crate::Client`] with a [`Cache`] behind it.
pub struct CachedClient {
    transport: Arc<dyn Transport>,
    start_root: String,
    app_version: String,
    cache: Cache,
    offline: AtomicBool,
    inner: Mutex<Option<(Client, u64)>>,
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
            start_root: root.trim_end_matches('/').to_string(),
            app_version: app_version.to_string(),
            cache,
            offline: AtomicBool::new(false),
            inner: Mutex::new(None),
        }
    }

    pub fn cache(&self) -> &Cache {
        &self.cache
    }

    /// Offline mode: while on, no request is sent; see the spec.
    pub fn set_offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::SeqCst);
    }

    pub fn is_offline(&self) -> bool {
        self.offline.load(Ordering::SeqCst)
    }

    /// The root URL in use now: the stored (moved) one if there is one, else the one given to
    /// [`CachedClient::new`]. The caller stores it so the next run starts there.
    pub fn root(&self) -> String {
        self.stored_handshake()
            .map(|(root, _, _)| root)
            .unwrap_or_else(|| self.start_root.clone())
    }

    pub fn handshake(&self) -> Result<Answer<Handshake>, LibraryError> {
        let now = self.cache.now();
        let fresh = self.cache.config().fresh_secs;
        let stored = self.stored_handshake();
        if let Some((_, handshake, age)) = &stored
            && *age < fresh
        {
            return Ok(Answer {
                value: handshake.clone(),
                origin: Origin::Cache,
                age_secs: *age,
                offline: self.is_offline(),
            });
        }
        if self.is_offline() {
            return match stored {
                Some((_, handshake, age)) => Ok(Answer {
                    value: handshake,
                    origin: Origin::Stale,
                    age_secs: age,
                    offline: true,
                }),
                None => Err(LibraryError::Offline),
            };
        }
        let _ = now;
        match self.network(|client| Ok(client.handshake().clone())) {
            Ok(value) => Ok(Answer {
                value,
                origin: Origin::Network,
                age_secs: 0,
                offline: false,
            }),
            Err(error) => {
                if answer_is_stale_material(&error) {
                    if let Some((_, handshake, age)) = stored {
                        Ok(Answer {
                            value: handshake,
                            origin: Origin::Stale,
                            age_secs: age,
                            offline: true,
                        })
                    } else {
                        Err(error)
                    }
                } else {
                    Err(error)
                }
            }
        }
    }

    pub fn catalog(&self, query: &CatalogQuery) -> Result<Answer<CatalogPage>, LibraryError> {
        let key = catalog_key(query);
        self.short_lived(&key, |client| Ok((client.catalog(query)?, Vec::new())))
    }

    pub fn categories(&self, kind: Option<&Kind>) -> Result<Answer<CategoryTree>, LibraryError> {
        let key = categories_key(kind);
        self.short_lived(&key, |client| Ok((client.categories(kind)?, Vec::new())))
    }

    /// The item and its latest version. The version is also stored as an immutable manifest.
    pub fn item(&self, id: &Id) -> Result<Answer<ItemResponse>, LibraryError> {
        let key = item_key(id);
        self.short_lived(&key, |client| {
            let response = client.item(id)?;
            let version_key = version_key(id, response.version.version);
            let bytes = serde_json::to_vec(&response.version).map_err(|error| {
                LibraryError::BadResponse(format!("cannot store version: {error}"))
            })?;
            Ok((response, vec![(version_key, bytes)]))
        })
    }

    /// A version's manifest: immutable, so a stored one is always used.
    pub fn version(&self, id: &Id, number: VersionNumber) -> Result<Answer<Version>, LibraryError> {
        let key = version_key(id, number);
        if let Some(entry) = self.cache.get_entry(&key)
            && let Ok(value) = serde_json::from_slice::<Version>(&entry.body)
        {
            return Ok(Answer {
                value,
                origin: Origin::Cache,
                age_secs: 0,
                offline: self.is_offline(),
            });
        }
        if self.is_offline() {
            return Err(LibraryError::Offline);
        }
        let value = self.network(|client| client.version(id, number))?;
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
            if let Some(expected) = size {
                let actual = bytes.len() as u64;
                if actual != expected {
                    return Err(LibraryError::SizeMismatch { expected, actual });
                }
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
        let value = self.network(|client| client.blob(hash, size))?;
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

    fn stored_handshake(&self) -> Option<(String, Handshake, u64)> {
        let entry = self.cache.get_entry("handshake")?;
        let stored: StoredHandshake = serde_json::from_slice(&entry.body).ok()?;
        let age = self.cache.now().saturating_sub(entry.fetched_at);
        Some((stored.root, stored.handshake, age))
    }

    fn store_handshake(&self, root: &str, handshake: &Handshake) {
        let stored = StoredHandshake {
            root: root.to_string(),
            handshake: handshake.clone(),
        };
        if let Ok(bytes) = serde_json::to_vec(&stored) {
            let _ = self.cache.put_entry("handshake", &bytes);
        }
    }

    fn network<T>(
        &self,
        fetch: impl FnOnce(&Client) -> Result<T, LibraryError>,
    ) -> Result<T, LibraryError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.ensure_connected(&mut inner)?;
        let client = inner
            .as_ref()
            .map(|(client, _)| client)
            .ok_or(LibraryError::Offline)?;
        fetch(client)
    }

    fn ensure_connected(&self, inner: &mut Option<(Client, u64)>) -> Result<(), LibraryError> {
        let now = self.cache.now();
        let fresh = self.cache.config().fresh_secs;
        if let Some((_, made_at)) = inner
            && now.saturating_sub(*made_at) < fresh
        {
            return Ok(());
        }
        if self.is_offline() {
            return Err(LibraryError::Offline);
        }
        if let Some((root, handshake, age)) = self.stored_handshake()
            && age < fresh
        {
            if handshake.library != self.cache.library() {
                return Err(LibraryError::BadResponse(
                    "the stored handshake is for another library".into(),
                ));
            }
            let client =
                Client::resume(self.transport.clone(), &root, handshake, &self.app_version)?;
            *inner = Some((client, now));
            return Ok(());
        }
        let root = self.root();
        let client = Client::connect(self.transport.clone(), &root, &self.app_version)?;
        if client.handshake().library != self.cache.library() {
            return Err(LibraryError::BadResponse(
                "the library's id does not match the cache".into(),
            ));
        }
        self.store_handshake(client.root(), client.handshake());
        *inner = Some((client, now));
        Ok(())
    }

    fn short_lived<T, F>(&self, key: &str, fetch: F) -> Result<Answer<T>, LibraryError>
    where
        T: Serialize + DeserializeOwned + Clone,
        F: FnOnce(&Client) -> Result<(T, Vec<(String, Vec<u8>)>), LibraryError>,
    {
        let now = self.cache.now();
        let fresh = self.cache.config().fresh_secs;
        let stored = self.cache.get_entry(key).and_then(|entry| {
            serde_json::from_slice::<T>(&entry.body)
                .ok()
                .map(|value| (value, now.saturating_sub(entry.fetched_at)))
        });
        if let Some((value, age)) = &stored
            && *age < fresh
        {
            return Ok(Answer {
                value: value.clone(),
                origin: Origin::Cache,
                age_secs: *age,
                offline: self.is_offline(),
            });
        }
        if self.is_offline() {
            return match stored {
                Some((value, age)) => Ok(Answer {
                    value,
                    origin: Origin::Stale,
                    age_secs: age,
                    offline: true,
                }),
                None => Err(LibraryError::Offline),
            };
        }
        match self.network(fetch) {
            Ok((value, extras)) => {
                if let Ok(bytes) = serde_json::to_vec(&value) {
                    let _ = self.cache.put_entry(key, &bytes);
                }
                for (extra_key, body) in extras {
                    let _ = self.cache.put_entry(&extra_key, &body);
                }
                Ok(Answer {
                    value,
                    origin: Origin::Network,
                    age_secs: 0,
                    offline: false,
                })
            }
            Err(error) => {
                if answer_is_stale_material(&error) {
                    if let Some((value, age)) = stored {
                        Ok(Answer {
                            value,
                            origin: Origin::Stale,
                            age_secs: age,
                            offline: true,
                        })
                    } else {
                        Err(error)
                    }
                } else {
                    Err(error)
                }
            }
        }
    }
}
