// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-thumb-repaint: the Library is a dialog in its own OS window (its own viewport), so
//! a worker thread that finishes a thumbnail, a search or a fetch must ask for a repaint of the
//! main window and of the dialog's viewport by id; a plain `request_repaint()` from a worker
//! reaches only one viewport and the dialog stayed unpainted until the mouse moved over it.
//! egui reports each request (with its viewport) to `set_request_repaint_callback`.

mod library_common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use drydock::dialog::dialog_viewport_id;
use drydock::library_panel::{
    LIBRARY_TITLE, LibraryPanel, library_repaint_ids, request_library_repaint,
};
use drydock::library_thumbs::ThumbCache;
use eframe::egui;
use library_common::*;

type Seen = Arc<Mutex<Vec<egui::ViewportId>>>;

/// A context that records the viewport of every repaint request, wherever it is made from.
fn recording_context() -> (egui::Context, Seen) {
    let ctx = egui::Context::default();
    let seen: Seen = Arc::default();
    let sink = seen.clone();
    ctx.set_request_repaint_callback(move |info| sink.lock().unwrap().push(info.viewport_id));
    (ctx, seen)
}

/// Wait (at most 10 s) until both the main window and the Library dialog were asked to repaint.
fn wait_for_both(seen: &Seen, what: &str) {
    let want = library_repaint_ids();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        {
            let got = seen.lock().unwrap();
            if want.iter().all(|id| got.contains(id)) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{what}: repaints requested for {got:?}, wanted {want:?}"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_finished_job_repaints_the_main_window_and_the_dialog_viewport() {
    let ids = library_repaint_ids();
    assert_eq!(ids[0], egui::ViewportId::ROOT);
    assert_eq!(ids[1], dialog_viewport_id(LIBRARY_TITLE));
    assert_eq!(LIBRARY_TITLE, "Library");
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn request_library_repaint_reaches_both_viewports_from_a_worker_thread() {
    let (ctx, seen) = recording_context();
    let worker_ctx = ctx.clone();
    std::thread::spawn(move || request_library_repaint(&worker_ctx))
        .join()
        .unwrap();
    wait_for_both(&seen, "request_library_repaint");
}

#[test]
fn a_decoded_thumbnail_repaints_the_dialog_viewport() {
    let w = world();
    let source = Arc::new(w.fresh_source());
    let (ctx, seen) = recording_context();
    let hash = w.server.add_blob(&png(8, 6));
    let mut cache = ThumbCache::new();
    // Requested from the main window's pass (the default context is in the root viewport).
    cache.request(&ctx, &source, &hash);
    wait_for_both(&seen, "thumbnail");
}

#[test]
fn a_finished_search_repaints_the_dialog_viewport() {
    let w = world();
    let (ctx, seen) = recording_context();
    let mut panel = LibraryPanel::new(Some(Arc::new(w.fresh_source())));
    panel.search(&ctx);
    wait_for_both(&seen, "search");
}

#[test]
fn a_finished_fetch_repaints_the_dialog_viewport() {
    let w = world();
    let (ctx, seen) = recording_context();
    let mut panel = LibraryPanel::new(Some(Arc::new(w.fresh_source())));
    panel.search(&ctx);
    wait_for_both(&seen, "search");
    let deadline = Instant::now() + Duration::from_secs(10);
    while panel.busy() {
        panel.poll();
        assert!(Instant::now() < deadline, "the panel stayed busy");
        std::thread::sleep(Duration::from_millis(5));
    }
    seen.lock().unwrap().clear();
    panel.fetch(&ctx, 0, false);
    wait_for_both(&seen, "fetch");
}
