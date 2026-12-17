// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Thumbnails in the Library window (`docs/specs/m14-library-thumbnails.md`): the decoder, the
//! texture cache against the fake library server, and the rows of the window (egui_kittest,
//! in-process; no real window is needed).

mod library_common;

use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

use drydock::library_panel::{LibraryPanel, LibraryTab, library_ui};
use drydock::library_source::LibrarySource;
use drydock::library_thumbs::{
    DEFAULT_THUMB_CAPACITY, THUMB_MAX_BYTES, THUMB_MAX_SIDE, ThumbCache, ThumbState,
    decode_thumbnail,
};
use drydock::look;
use drydock_library::{BlobHash, FileEntry, Item, Kind, Provenance, Version};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use library_common::*;

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb([30, 90, 150]));
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .expect("encode jpeg");
    out.into_inner()
}

/// Poll until nothing is loading (at most 10 s).
fn settle(cache: &mut ThumbCache, ctx: &egui::Context) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        cache.poll(ctx);
        if cache.pending() == 0 {
            return;
        }
        assert!(Instant::now() < deadline, "thumbnails stayed loading");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn blob_requests(w: &World) -> usize {
    w.server
        .urls()
        .iter()
        .filter(|u| u.contains("/v1/blobs/"))
        .count()
}

// -- decode_thumbnail -----------------------------------------------------------------------

#[test]
fn a_small_image_keeps_its_size_and_is_never_enlarged() {
    let t = decode_thumbnail(&png(8, 5)).unwrap();
    assert_eq!((t.width, t.height), (8, 5));
    assert_eq!(t.rgba.len(), 8 * 5 * 4);
    // The colour survives (the fixture is a flat 120, 80, 40, 255).
    assert_eq!(&t.rgba[..4], &[120, 80, 40, 255]);
    let t = decode_thumbnail(&png(64, 64)).unwrap();
    assert_eq!((t.width, t.height), (64, 64));
}

#[test]
fn a_larger_image_is_scaled_down_keeping_the_aspect_ratio() {
    let t = decode_thumbnail(&png(200, 100)).unwrap();
    assert_eq!((t.width, t.height), (64, 32));
    assert_eq!(t.rgba.len(), 64 * 32 * 4);
    let t = decode_thumbnail(&png(100, 400)).unwrap();
    assert_eq!((t.width, t.height), (16, 64));
    assert_eq!(THUMB_MAX_SIDE, 64);
    // A very thin image keeps at least one pixel on the short side.
    let t = decode_thumbnail(&png(1024, 1)).unwrap();
    assert_eq!((t.width, t.height), (64, 1));
}

#[test]
fn jpeg_thumbnails_decode_too() {
    let t = decode_thumbnail(&jpeg(128, 64)).unwrap();
    assert_eq!((t.width, t.height), (64, 32));
}

#[test]
fn garbage_empty_and_truncated_data_are_one_line_errors() {
    let good = png(16, 16);
    for bytes in [
        Vec::new(),
        b"not an image at all".to_vec(),
        good[..good.len() / 2].to_vec(),
        good[..10].to_vec(),
    ] {
        let err = decode_thumbnail(&bytes).unwrap_err();
        assert!(!err.is_empty() && !err.contains('\n'), "{err:?}");
    }
}

#[test]
fn input_over_the_byte_limit_is_refused() {
    let mut big = png(8, 8);
    big.resize(THUMB_MAX_BYTES + 1, 0);
    assert!(decode_thumbnail(&big).is_err());
}

#[test]
fn a_header_claiming_a_huge_side_is_refused_before_decoding() {
    assert!(decode_thumbnail(&png(1025, 1)).is_err());
    assert!(decode_thumbnail(&png(1, 1025)).is_err());
    assert!(decode_thumbnail(&png(1024, 2)).is_ok());
}

// -- ThumbCache -----------------------------------------------------------------------------

fn source_of(w: &World) -> Arc<LibrarySource> {
    Arc::new(w.fresh_source())
}

#[test]
fn a_request_returns_loading_and_a_poll_makes_a_texture() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let hash = w.server.add_blob(&png(8, 6));
    let mut cache = ThumbCache::new();
    assert_eq!(cache.state(&hash), ThumbState::Idle);
    cache.request(&ctx, &source, &hash);
    // Nothing is taken until `poll`, so the state is Loading however fast the thread is.
    assert_eq!(cache.state(&hash), ThumbState::Loading);
    assert_eq!(cache.pending(), 1);
    assert!(cache.texture(&hash).is_none());
    settle(&mut cache, &ctx);
    assert_eq!(cache.state(&hash), ThumbState::Ready);
    let tex = cache.texture(&hash).expect("a texture");
    assert_eq!((tex.size.x, tex.size.y), (8.0, 6.0));
    assert_eq!((cache.len(), cache.pending()), (1, 0));
    assert_eq!(DEFAULT_THUMB_CAPACITY, 128);
}

#[test]
fn one_hash_is_fetched_once() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let hash = w.server.add_blob(&png(8, 8));
    let mut cache = ThumbCache::new();
    for _ in 0..3 {
        cache.request(&ctx, &source, &hash);
    }
    assert_eq!(cache.pending(), 1);
    settle(&mut cache, &ctx);
    cache.request(&ctx, &source, &hash);
    settle(&mut cache, &ctx);
    assert_eq!(blob_requests(&w), 1);
}

#[test]
fn bad_image_data_fails_without_a_texture() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let hash = w.server.add_blob(b"this is not a picture");
    let mut cache = ThumbCache::new();
    cache.request(&ctx, &source, &hash);
    settle(&mut cache, &ctx);
    assert_eq!(cache.state(&hash), ThumbState::Failed);
    assert!(cache.texture(&hash).is_none());
    assert_eq!(cache.len(), 1);
}

#[test]
fn a_missing_or_tampered_blob_fails() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let missing = BlobHash::of(b"nobody uploaded this");
    let tampered = BlobHash::of(b"what the hash says");
    w.server.add_blob_as(&tampered, &png(8, 8));
    let mut cache = ThumbCache::new();
    cache.request(&ctx, &source, &missing);
    cache.request(&ctx, &source, &tampered);
    settle(&mut cache, &ctx);
    assert_eq!(cache.state(&missing), ThumbState::Failed);
    assert_eq!(cache.state(&tampered), ThumbState::Failed);
}

#[test]
fn the_least_recently_used_entry_is_evicted_beyond_the_capacity() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let a = w.server.add_blob(&png(5, 5));
    let b = w.server.add_blob(&png(6, 6));
    let c = w.server.add_blob(&png(7, 7));
    let mut cache = ThumbCache::with_capacity(2);
    for hash in [&a, &b] {
        cache.request(&ctx, &source, hash);
        settle(&mut cache, &ctx);
    }
    // Using `a` makes `b` the oldest.
    assert!(cache.texture(&a).is_some());
    cache.request(&ctx, &source, &c);
    settle(&mut cache, &ctx);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.state(&b), ThumbState::Idle);
    assert_eq!(cache.state(&a), ThumbState::Ready);
    assert_eq!(cache.state(&c), ThumbState::Ready);
    // A capacity of 0 still keeps one.
    let mut tiny = ThumbCache::with_capacity(0);
    tiny.request(&ctx, &source, &a);
    tiny.request(&ctx, &source, &b);
    settle(&mut tiny, &ctx);
    assert_eq!(tiny.len(), 1);
}

#[test]
fn many_requests_queue_and_all_finish() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let hashes: Vec<BlobHash> = (1..=9u32)
        .map(|n| w.server.add_blob(&png(n + 1, n + 2)))
        .collect();
    let mut cache = ThumbCache::new();
    for hash in &hashes {
        cache.request(&ctx, &source, hash);
    }
    assert_eq!(cache.pending(), 9);
    settle(&mut cache, &ctx);
    assert_eq!(cache.len(), 9);
    assert!(hashes.iter().all(|h| cache.state(h) == ThumbState::Ready));
}

#[test]
fn a_thumbnail_seen_before_loads_offline_from_the_cache() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let hash = w.server.add_blob(&png(9, 9));
    let mut first = ThumbCache::new();
    first.request(&ctx, &source, &hash);
    settle(&mut first, &ctx);
    assert_eq!(first.state(&hash), ThumbState::Ready);
    let before = blob_requests(&w);
    source.client().set_offline(true);
    // A new cache (nothing in memory) gets it from the disk cache.
    let mut second = ThumbCache::new();
    second.request(&ctx, &source, &hash);
    settle(&mut second, &ctx);
    assert_eq!(second.state(&hash), ThumbState::Ready);
    assert_eq!(blob_requests(&w), before);
    // One never seen fails while offline.
    let unseen = w.server.add_blob(&png(3, 3));
    second.request(&ctx, &source, &unseen);
    settle(&mut second, &ctx);
    assert_eq!(second.state(&unseen), ThumbState::Failed);
}

#[test]
fn failed_entries_stay_failed_until_retried() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let bytes = png(10, 10);
    let hash = BlobHash::of(&bytes);
    let mut cache = ThumbCache::new();
    cache.request(&ctx, &source, &hash);
    settle(&mut cache, &ctx);
    assert_eq!(cache.state(&hash), ThumbState::Failed);
    // The blob appears; asking again changes nothing...
    w.server.add_blob_as(&hash, &bytes);
    cache.request(&ctx, &source, &hash);
    assert_eq!(cache.state(&hash), ThumbState::Failed);
    // ...until failures are forgotten.
    cache.retry_failed();
    assert_eq!(cache.state(&hash), ThumbState::Idle);
    cache.request(&ctx, &source, &hash);
    settle(&mut cache, &ctx);
    assert_eq!(cache.state(&hash), ThumbState::Ready);
}

#[test]
fn clear_forgets_everything_and_drops_late_results() {
    let w = world();
    let source = source_of(&w);
    let ctx = egui::Context::default();
    let ready = w.server.add_blob(&png(4, 4));
    let late = w.server.add_blob(&png(5, 4));
    let mut cache = ThumbCache::new();
    cache.request(&ctx, &source, &ready);
    settle(&mut cache, &ctx);
    cache.request(&ctx, &source, &late);
    cache.clear();
    assert_eq!(cache.state(&ready), ThumbState::Idle);
    assert_eq!(cache.state(&late), ThumbState::Idle);
    assert_eq!((cache.len(), cache.pending()), (0, 0));
    std::thread::sleep(Duration::from_millis(100));
    cache.poll(&ctx);
    assert_eq!(cache.state(&late), ThumbState::Idle);
    assert_eq!(cache.len(), 0);
}

// -- the window -----------------------------------------------------------------------------

/// A window harness that has run no frame yet (the first frame must show placeholders).
fn fresh_harness(panel: LibraryPanel) -> Harness<'static, LibraryPanel> {
    let h = Harness::builder()
        .with_size(egui::vec2(1100.0, 700.0))
        .build_ui_state(
            |ui, panel: &mut LibraryPanel| {
                let _ = panel.poll();
                library_ui(ui, panel);
            },
            panel,
        );
    h.ctx.set_fonts(look::font_definitions());
    h
}

fn listed(source: &Arc<LibrarySource>, query: &str) -> LibraryPanel {
    let ctx = egui::Context::default();
    let mut panel = LibraryPanel::new(Some(source.clone()));
    panel.query = query.to_string();
    panel.set_tab(&ctx, LibraryTab::Components);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let _ = panel.poll();
        if !panel.busy() {
            break;
        }
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
    }
    panel
}

/// Step frames until `label` is on screen (at most 10 s).
fn wait_for(h: &mut Harness<'static, LibraryPanel>, label: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        h.step();
        if h.query_by_label(label).is_some() {
            return;
        }
        assert!(Instant::now() < deadline, "{label:?} never appeared");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// `(with a thumbnail, without)` titles of the panel's components.
fn split_titles(panel: &LibraryPanel) -> (Vec<String>, Vec<String>) {
    let entries = &panel.listing().expect("a listing").entries;
    let with = entries.iter().filter(|e| e.thumb.is_some());
    let without = entries.iter().filter(|e| e.thumb.is_none());
    (
        with.map(|e| e.title.clone()).collect(),
        without.map(|e| e.title.clone()).collect(),
    )
}

#[test]
fn a_row_shows_a_placeholder_and_then_its_thumbnail() {
    let w = world();
    let source = source_of(&w);
    let panel = listed(&source, "");
    let (with, without) = split_titles(&panel);
    assert!(
        !with.is_empty() && !without.is_empty(),
        "the fixture changed"
    );
    let mut h = fresh_harness(panel);
    // A picture may arrive during the very first `step` (it repeats while a repaint is wanted),
    // so the placeholder is checked only for rows that never get one (below).
    for title in &with {
        wait_for(&mut h, &format!("Thumbnail: {title}"));
        assert!(
            h.query_by_label(&format!("No thumbnail: {title}"))
                .is_none(),
            "{title}"
        );
    }
    // The title is still its own label and the rows without a picture keep the placeholder.
    h.get_by_label(&with[0]);
    for title in &without {
        h.get_by_label(&format!("No thumbnail: {title}"));
        assert!(h.query_by_label(&format!("Thumbnail: {title}")).is_none());
    }
}

#[test]
fn rows_sharing_a_picture_fetch_it_once_and_rows_without_one_fetch_nothing() {
    let w = world();
    let source = source_of(&w);
    let panel = listed(&source, "");
    let (with, _) = split_titles(&panel);
    let mut distinct: Vec<&BlobHash> = panel
        .listing()
        .unwrap()
        .entries
        .iter()
        .filter_map(|e| e.thumb.as_ref())
        .collect();
    distinct.sort();
    distinct.dedup();
    let wanted = distinct.len();
    let mut h = fresh_harness(panel);
    for title in &with {
        wait_for(&mut h, &format!("Thumbnail: {title}"));
    }
    assert_eq!(blob_requests(&w), wanted);
    assert_eq!(h.state().thumbs().pending(), 0);
}

#[test]
fn a_picture_that_cannot_be_decoded_leaves_the_placeholder() {
    let w = world();
    let garbage = w.server.add_blob(b"definitely not a png");
    let item_id = "component/misc/garbled-picture";
    w.server.add_item(
        Item {
            id: drydock_library::Id::new(item_id).expect("valid id"),
            kind: Kind::Component,
            title: "Garbled picture".into(),
            description: "About it".into(),
            tags: vec![],
            category: "Misc".into(),
            region: None,
            license: "CC0-1.0".into(),
            provenance: Provenance {
                author: "Test".into(),
                source_url: None,
                method: None,
            },
            latest: 1,
        },
        vec![Version {
            id: drydock_library::Id::new(item_id).expect("valid id"),
            version: 1,
            kind: Kind::Component,
            schema: 1,
            files: [(
                "thumb.png".to_string(),
                FileEntry {
                    sha256: garbage.clone(),
                    size: 20,
                },
            )]
            .into_iter()
            .collect(),
            attributes: Default::default(),
            min_client: None,
        }],
    );
    let source = source_of(&w);
    let panel = listed(&source, "Garbled");
    assert_eq!(panel.listing().unwrap().entries.len(), 1);
    assert!(panel.listing().unwrap().entries[0].thumb.is_some());
    let mut h = fresh_harness(panel);
    let deadline = Instant::now() + Duration::from_secs(10);
    while h.state().thumbs().state(&garbage) != ThumbState::Failed {
        assert!(Instant::now() < deadline, "the fetch never finished");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.step();
    h.get_by_label("No thumbnail: Garbled picture");
    assert!(h.query_by_label("Thumbnail: Garbled picture").is_none());
    // The row itself is fine and no error is shown for the picture.
    h.get_by_label("Garbled picture");
    assert!(h.state().error().is_none());
}

#[test]
fn offline_the_rows_show_thumbnails_from_the_cache() {
    let w = world();
    let source = source_of(&w);
    // Visit once online: the listing and the picture are stored.
    let panel = listed(&source, "");
    let (with, _) = split_titles(&panel);
    let mut h = fresh_harness(panel);
    for title in &with {
        wait_for(&mut h, &format!("Thumbnail: {title}"));
    }
    drop(h);
    // Now without the network, in a new panel (nothing in memory).
    source.client().set_offline(true);
    let before = blob_requests(&w);
    let panel = listed(&source, "");
    assert!(panel.listing().unwrap().offline);
    let mut h = fresh_harness(panel);
    for title in &with {
        wait_for(&mut h, &format!("Thumbnail: {title}"));
    }
    assert_eq!(blob_requests(&w), before);
    h.get_by_label("Offline: showing what is stored on this computer.");
}
