// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Thumbnails for the Library window's rows: blobs fetched through the cached library client and
//! decoded on worker threads, uploaded as egui textures in a bounded, least-recently-used cache
//! (`docs/specs/m14-library-thumbnails.md`).
//!
//! Nothing here blocks the UI thread: [`ThumbCache::request`] and [`ThumbCache::poll`] return at
//! once; the fetch and the decode run on threads the cache starts.
//!
//! Not registered in `lib.rs` yet: the worker adds `pub mod library_thumbs;` after
//! `library_panel`.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use drydock_library::BlobHash;
use eframe::egui;

use crate::library_source::LibrarySource;

/// Longest side of a decoded thumbnail, in pixels.
pub const THUMB_MAX_SIDE: u32 = 64;
/// Larger blobs are refused without decoding.
pub const THUMB_MAX_BYTES: usize = 512 * 1024;
/// A thumbnail whose header says a side is longer than this is refused before decoding.
pub const THUMB_MAX_SOURCE_SIDE: u32 = 1024;
/// Entries a [`ThumbCache::new`] keeps.
pub const DEFAULT_THUMB_CAPACITY: usize = 128;
/// Most fetch-and-decode threads running at once.
pub const MAX_THUMB_JOBS: usize = 4;

/// A decoded thumbnail: RGBA8, not premultiplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbImage {
    pub width: usize,
    pub height: usize,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// Decode PNG or JPEG `bytes` into an image of at most [`THUMB_MAX_SIDE`] pixels on a side
/// (scaled down keeping the aspect ratio; never enlarged). `Err` is one line, for input over
/// [`THUMB_MAX_BYTES`], a header claiming a side over [`THUMB_MAX_SOURCE_SIDE`], an unknown
/// format, or truncated or corrupt data. Never panics.
pub fn decode_thumbnail(bytes: &[u8]) -> Result<ThumbImage, String> {
    let _ = bytes;
    unimplemented!("m14-library-thumbnails")
}

/// Where a thumbnail stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbState {
    /// Never requested, evicted or cleared.
    Idle,
    /// Queued or running.
    Loading,
    /// A texture is held.
    Ready,
    /// The fetch or the decode failed.
    Failed,
}

/// What a job sends back (private).
#[allow(dead_code)]
struct Done {
    hash: BlobHash,
    result: Result<ThumbImage, String>,
}

/// One kept entry (private).
#[allow(dead_code)]
enum Slot {
    Loading,
    Ready(egui::TextureHandle, [usize; 2]),
    Failed,
}

/// The thumbnails of the window: textures by blob hash, at most `capacity` finished entries.
#[allow(dead_code)]
pub struct ThumbCache {
    capacity: usize,
    slots: HashMap<BlobHash, (Slot, u64)>,
    /// Hashes waiting for a free job slot, oldest first, with the source each needs.
    queue: Vec<(BlobHash, Arc<LibrarySource>)>,
    running: usize,
    /// Counter for recency.
    tick: u64,
    tx: Sender<Done>,
    rx: Receiver<Done>,
}

impl ThumbCache {
    /// [`DEFAULT_THUMB_CAPACITY`] entries.
    pub fn new() -> ThumbCache {
        unimplemented!("m14-library-thumbnails")
    }

    /// At most `capacity` finished entries (0 counts as 1). Starts nothing.
    pub fn with_capacity(capacity: usize) -> ThumbCache {
        let _ = capacity;
        unimplemented!("m14-library-thumbnails")
    }

    /// Ask for the thumbnail `hash` of `source`'s library. Idle: becomes `Loading` and a job
    /// is started (or queued when [`MAX_THUMB_JOBS`] are running). Loading, Ready or Failed:
    /// only marked recently used. Returns at once.
    pub fn request(&mut self, ctx: &egui::Context, source: &Arc<LibrarySource>, hash: &BlobHash) {
        let _ = (ctx, source, hash);
        unimplemented!("m14-library-thumbnails")
    }

    /// Take the finished jobs (never blocks): upload decoded images as textures, mark failures,
    /// evict the least recently used finished entries beyond the capacity, start queued jobs.
    /// True when some entry changed state.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let _ = ctx;
        unimplemented!("m14-library-thumbnails")
    }

    pub fn state(&self, hash: &BlobHash) -> ThumbState {
        let _ = hash;
        unimplemented!("m14-library-thumbnails")
    }

    /// The texture of a `Ready` hash (size in points = pixels); marks it recently used.
    pub fn texture(&mut self, hash: &BlobHash) -> Option<egui::load::SizedTexture> {
        let _ = hash;
        unimplemented!("m14-library-thumbnails")
    }

    /// Number of `Ready` and `Failed` entries.
    pub fn len(&self) -> usize {
        unimplemented!("m14-library-thumbnails")
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Number of `Loading` hashes (running and queued).
    pub fn pending(&self) -> usize {
        unimplemented!("m14-library-thumbnails")
    }

    /// Forget every `Failed` entry so the next `request` tries again.
    pub fn retry_failed(&mut self) {
        unimplemented!("m14-library-thumbnails")
    }

    /// Forget everything and drop the queue; results of running jobs are dropped on arrival.
    pub fn clear(&mut self) {
        unimplemented!("m14-library-thumbnails")
    }
}

impl Default for ThumbCache {
    fn default() -> Self {
        ThumbCache::new()
    }
}
