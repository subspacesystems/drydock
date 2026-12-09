// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The library's on-disk cache and the client that uses it. Behaviour:
//! `docs/specs/m14-library-cache.md`. The directory layout inside a library's folder is this
//! file's own business (tests reach files only through [`Cache::blob_path`] and
//! [`Cache::entry_path`]).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use drydock_net::Transport;

use crate::{
    BlobHash, CatalogPage, CatalogQuery, CategoryTree, Handshake, Id, ItemResponse, Kind,
    LibraryError, Version, VersionNumber,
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
        unimplemented!("m14-library-cache")
    }
}

/// A clock a test moves by hand.
pub struct ManualClock {
    #[allow(dead_code)] // read once the clock is written; remove this then
    secs: AtomicU64,
}

impl ManualClock {
    pub fn new(start_secs: u64) -> ManualClock {
        let _ = start_secs;
        unimplemented!("m14-library-cache")
    }

    pub fn set(&self, _secs: u64) {
        unimplemented!("m14-library-cache")
    }

    pub fn advance(&self, _secs: u64) {
        unimplemented!("m14-library-cache")
    }
}

impl Clock for ManualClock {
    fn now_secs(&self) -> u64 {
        unimplemented!("m14-library-cache")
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
        unimplemented!("m14-library-cache")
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
    #[allow(dead_code)] // read once the cache is written; remove this then
    dir: PathBuf,
}

impl Cache {
    /// Opens (creating when needed) `root/<library>`. `library` is the library's id: 1 to 64
    /// characters of `a-z A-Z 0-9 - _`; anything else is `ErrorKind::InvalidInput`. Deletes
    /// leftover temporary files older than [`TEMP_MAX_AGE_SECS`].
    pub fn open(
        _root: &Path,
        _library: &str,
        _config: CacheConfig,
        _clock: Arc<dyn Clock>,
    ) -> io::Result<Cache> {
        unimplemented!("m14-library-cache")
    }

    /// The library's folder.
    pub fn dir(&self) -> &Path {
        unimplemented!("m14-library-cache")
    }

    pub fn library(&self) -> &str {
        unimplemented!("m14-library-cache")
    }

    pub fn config(&self) -> &CacheConfig {
        unimplemented!("m14-library-cache")
    }

    /// The clock's seconds now.
    pub fn now(&self) -> u64 {
        unimplemented!("m14-library-cache")
    }

    /// The file a blob is (or would be) kept in; its file name is the hash.
    pub fn blob_path(&self, _hash: &BlobHash) -> PathBuf {
        unimplemented!("m14-library-cache")
    }

    /// The file an entry is (or would be) kept in.
    pub fn entry_path(&self, _key: &str) -> PathBuf {
        unimplemented!("m14-library-cache")
    }

    /// Stores `bytes` under their SHA-256, atomically, marks it used now, then evicts blobs
    /// (least recently used first, never this one) until the total is within the cap.
    pub fn put_blob(&self, _bytes: &[u8]) -> io::Result<BlobHash> {
        unimplemented!("m14-library-cache")
    }

    /// The blob, after hashing the file again. A file whose hash is not its name is deleted and
    /// gives `None`. A hit is marked used now.
    pub fn get_blob(&self, _hash: &BlobHash) -> Option<Vec<u8>> {
        unimplemented!("m14-library-cache")
    }

    /// The total size of the stored blobs.
    pub fn blob_bytes(&self) -> u64 {
        unimplemented!("m14-library-cache")
    }

    /// Stores `body` under `key` atomically, with the time now.
    pub fn put_entry(&self, _key: &str, _body: &[u8]) -> io::Result<()> {
        unimplemented!("m14-library-cache")
    }

    /// The entry for `key`. A file that cannot be read back (damaged, or another key's) is
    /// deleted and gives `None`.
    pub fn get_entry(&self, _key: &str) -> Option<Entry> {
        unimplemented!("m14-library-cache")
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

/// A [`crate::Client`] with a [`Cache`] behind it.
pub struct CachedClient {
    #[allow(dead_code)] // read once the client is written; remove this then
    cache: Cache,
}

impl CachedClient {
    /// No request is sent here. `root` is where to start; a stored handshake may name a moved
    /// root, which is used instead.
    pub fn new(
        _transport: Arc<dyn Transport>,
        _root: &str,
        _app_version: &str,
        _cache: Cache,
    ) -> CachedClient {
        unimplemented!("m14-library-cache")
    }

    pub fn cache(&self) -> &Cache {
        unimplemented!("m14-library-cache")
    }

    /// Offline mode: while on, no request is sent; see the spec.
    pub fn set_offline(&self, _offline: bool) {
        unimplemented!("m14-library-cache")
    }

    pub fn is_offline(&self) -> bool {
        unimplemented!("m14-library-cache")
    }

    /// The root URL in use now: the stored (moved) one if there is one, else the one given to
    /// [`CachedClient::new`]. The caller stores it so the next run starts there.
    pub fn root(&self) -> String {
        unimplemented!("m14-library-cache")
    }

    pub fn handshake(&self) -> Result<Answer<Handshake>, LibraryError> {
        unimplemented!("m14-library-cache")
    }

    pub fn catalog(&self, _query: &CatalogQuery) -> Result<Answer<CatalogPage>, LibraryError> {
        unimplemented!("m14-library-cache")
    }

    pub fn categories(&self, _kind: Option<&Kind>) -> Result<Answer<CategoryTree>, LibraryError> {
        unimplemented!("m14-library-cache")
    }

    /// The item and its latest version. The version is also stored as an immutable manifest.
    pub fn item(&self, _id: &Id) -> Result<Answer<ItemResponse>, LibraryError> {
        unimplemented!("m14-library-cache")
    }

    /// A version's manifest: immutable, so a stored one is always used.
    pub fn version(
        &self,
        _id: &Id,
        _number: VersionNumber,
    ) -> Result<Answer<Version>, LibraryError> {
        unimplemented!("m14-library-cache")
    }

    pub fn blob(
        &self,
        _hash: &BlobHash,
        _size: Option<u64>,
    ) -> Result<Answer<Vec<u8>>, LibraryError> {
        unimplemented!("m14-library-cache")
    }

    /// The blob of `path` in `version`, as [`crate::Client::file`] but through the cache.
    pub fn file(&self, _version: &Version, _path: &str) -> Result<Answer<Vec<u8>>, LibraryError> {
        unimplemented!("m14-library-cache")
    }
}
