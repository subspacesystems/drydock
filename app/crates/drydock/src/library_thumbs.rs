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
    if bytes.len() > THUMB_MAX_BYTES {
        return Err(format!(
            "thumbnail: {} bytes is over the {} byte limit",
            bytes.len(),
            THUMB_MAX_BYTES
        ));
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| one_line(&error.to_string()))?;
    let Some(format) = reader.format() else {
        return Err("thumbnail: unknown image format".to_string());
    };
    if format != image::ImageFormat::Png && format != image::ImageFormat::Jpeg {
        return Err("thumbnail: not a PNG or JPEG image".to_string());
    }
    let (width, height) = reader
        .into_dimensions()
        .map_err(|error| one_line(&error.to_string()))?;
    if width > THUMB_MAX_SOURCE_SIDE || height > THUMB_MAX_SOURCE_SIDE {
        return Err(format!(
            "thumbnail: {width} by {height} is larger than {THUMB_MAX_SOURCE_SIDE}"
        ));
    }
    let image = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| one_line(&error.to_string()))?
        .decode()
        .map_err(|error| one_line(&error.to_string()))?;
    let image = if width > THUMB_MAX_SIDE || height > THUMB_MAX_SIDE {
        image.resize(
            THUMB_MAX_SIDE,
            THUMB_MAX_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(ThumbImage {
        width: width as usize,
        height: height as usize,
        rgba: rgba.into_raw(),
    })
}

fn one_line(text: &str) -> String {
    text.replace('\n', " ").trim().to_string()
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
        ThumbCache::with_capacity(DEFAULT_THUMB_CAPACITY)
    }

    /// At most `capacity` finished entries (0 counts as 1). Starts nothing.
    pub fn with_capacity(capacity: usize) -> ThumbCache {
        let (tx, rx) = std::sync::mpsc::channel();
        ThumbCache {
            capacity: capacity.max(1),
            slots: HashMap::new(),
            queue: Vec::new(),
            running: 0,
            tick: 0,
            tx,
            rx,
        }
    }

    /// Ask for the thumbnail `hash` of `source`'s library. Idle: becomes `Loading` and a job
    /// is started (or queued when [`MAX_THUMB_JOBS`] are running). Loading, Ready or Failed:
    /// only marked recently used. Returns at once.
    pub fn request(&mut self, ctx: &egui::Context, source: &Arc<LibrarySource>, hash: &BlobHash) {
        self.tick += 1;
        let tick = self.tick;
        if let Some((_, used)) = self.slots.get_mut(hash) {
            *used = tick;
            return;
        }
        self.slots.insert(hash.clone(), (Slot::Loading, tick));
        if self.running < MAX_THUMB_JOBS {
            self.spawn(ctx, hash.clone(), source.clone());
        } else {
            self.queue.push((hash.clone(), source.clone()));
        }
    }

    /// Take the finished jobs (never blocks): upload decoded images as textures, mark failures,
    /// evict the least recently used finished entries beyond the capacity, start queued jobs.
    /// True when some entry changed state.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;
        while let Ok(done) = self.rx.try_recv() {
            self.running = self.running.saturating_sub(1);
            let Some((slot, _)) = self.slots.get_mut(&done.hash) else {
                continue;
            };
            if !matches!(slot, Slot::Loading) {
                continue;
            }
            match done.result {
                Ok(image) => {
                    let size = [image.width, image.height];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba);
                    let name = format!("thumbnail-{}", done.hash.as_str());
                    let texture = ctx.load_texture(name, color, egui::TextureOptions::LINEAR);
                    *slot = Slot::Ready(texture, size);
                    changed = true;
                }
                Err(_) => {
                    *slot = Slot::Failed;
                    changed = true;
                }
            }
            self.evict();
        }
        while self.running < MAX_THUMB_JOBS {
            let Some((hash, source)) = self.queue.first().cloned() else {
                break;
            };
            self.queue.remove(0);
            if matches!(
                self.slots.get(&hash).map(|(slot, _)| slot),
                Some(Slot::Loading)
            ) {
                self.spawn(ctx, hash, source);
            }
        }
        changed
    }

    pub fn state(&self, hash: &BlobHash) -> ThumbState {
        match self.slots.get(hash).map(|(slot, _)| slot) {
            None => ThumbState::Idle,
            Some(Slot::Loading) => ThumbState::Loading,
            Some(Slot::Ready(..)) => ThumbState::Ready,
            Some(Slot::Failed) => ThumbState::Failed,
        }
    }

    /// The texture of a `Ready` hash (size in points = pixels); marks it recently used.
    pub fn texture(&mut self, hash: &BlobHash) -> Option<egui::load::SizedTexture> {
        let (slot, used) = self.slots.get_mut(hash)?;
        match slot {
            Slot::Ready(texture, [width, height]) => {
                self.tick += 1;
                *used = self.tick;
                Some(egui::load::SizedTexture::new(
                    texture.id(),
                    egui::vec2(*width as f32, *height as f32),
                ))
            }
            _ => None,
        }
    }

    /// Number of `Ready` and `Failed` entries.
    pub fn len(&self) -> usize {
        self.slots
            .values()
            .filter(|(slot, _)| !matches!(slot, Slot::Loading))
            .count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Number of `Loading` hashes (running and queued).
    pub fn pending(&self) -> usize {
        self.slots
            .values()
            .filter(|(slot, _)| matches!(slot, Slot::Loading))
            .count()
    }

    /// Forget every `Failed` entry so the next `request` tries again.
    pub fn retry_failed(&mut self) {
        self.slots
            .retain(|_, (slot, _)| !matches!(slot, Slot::Failed));
    }

    /// Forget everything and drop the queue; results of running jobs are dropped on arrival.
    pub fn clear(&mut self) {
        self.slots.clear();
        self.queue.clear();
    }

    fn spawn(&mut self, ctx: &egui::Context, hash: BlobHash, source: Arc<LibrarySource>) {
        self.running += 1;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = source
                .client()
                .blob(&hash, None)
                .map_err(|error| error.to_string())
                .and_then(|answer| decode_thumbnail(&answer.value));
            let _ = tx.send(Done { hash, result });
            crate::library_panel::request_library_repaint(&ctx);
        });
    }

    fn evict(&mut self) {
        while self.len() > self.capacity {
            let oldest = self
                .slots
                .iter()
                .filter(|(_, (slot, _))| !matches!(slot, Slot::Loading))
                .min_by_key(|(_, (_, tick))| *tick)
                .map(|(hash, _)| hash.clone());
            let Some(hash) = oldest else {
                break;
            };
            self.slots.remove(&hash);
        }
    }
}

impl Default for ThumbCache {
    fn default() -> Self {
        ThumbCache::new()
    }
}
