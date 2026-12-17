// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-thumb-request: the Library's thumbnails must load with no input at all. These tests
//! drive frames the way the reactive app does: one frame, then another only while something has
//! asked for a repaint (the way a worker thread does when a job finishes), and never on a timer
//! or an injected event. A request made only after N frames, or a queued job that nothing
//! wakes up, leaves the boxes empty until the mouse moves.

mod library_common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use drydock::library_panel::{LibraryPanel, LibraryTab, library_ui};
use drydock::library_source::LibrarySource;
use drydock::library_thumbs::MAX_THUMB_JOBS;
use drydock::look;
use drydock_library::{FileEntry, Item, Kind, Provenance, Version};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use library_common::*;

/// A window harness that has run no frame yet, plus a flag that is set by every repaint request
/// (from the UI or from a worker thread, for any viewport) and cleared before each frame.
fn fresh_harness(panel: LibraryPanel) -> (Harness<'static, LibraryPanel>, Arc<AtomicBool>) {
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
    let wanted = Arc::new(AtomicBool::new(false));
    let flag = wanted.clone();
    h.ctx
        .set_request_repaint_callback(move |_| flag.store(true, Ordering::SeqCst));
    (h, wanted)
}

/// Step once, then step again only while a repaint was requested, until `done` holds or 10 s have
/// passed. Between checks it sleeps (workers run meanwhile) and never steps unasked.
fn run_like_the_app(
    h: &mut Harness<'static, LibraryPanel>,
    wanted: &AtomicBool,
    done: impl Fn(&Harness<'static, LibraryPanel>) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    wanted.store(false, Ordering::SeqCst);
    h.step();
    loop {
        if done(h) {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        if wanted.swap(false, Ordering::SeqCst) {
            h.step();
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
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

/// Titles of the listed components that have a picture.
fn titles_with_picture(panel: &LibraryPanel) -> Vec<String> {
    panel
        .listing()
        .expect("a listing")
        .entries
        .iter()
        .filter(|e| e.thumb.is_some())
        .map(|e| e.title.clone())
        .collect()
}

fn all_pictures_shown(h: &Harness<'static, LibraryPanel>, titles: &[String]) -> bool {
    titles
        .iter()
        .all(|t| h.query_by_label(&format!("Thumbnail: {t}")).is_some())
}

#[test]
fn thumbnails_load_with_no_input_when_frames_come_only_from_repaint_requests() {
    let w = world();
    let source = Arc::new(w.fresh_source());
    let panel = listed(&source, "");
    let titles = titles_with_picture(&panel);
    assert!(!titles.is_empty(), "the fixture changed");
    let (mut h, wanted) = fresh_harness(panel);
    let ok = run_like_the_app(&mut h, &wanted, |h| all_pictures_shown(h, &titles));
    assert!(
        ok,
        "no thumbnail appeared without input; still empty: {:?}",
        titles
            .iter()
            .filter(|t| h.query_by_label(&format!("Thumbnail: {t}")).is_none())
            .collect::<Vec<_>>()
    );
    assert_eq!(h.state().thumbs().pending(), 0);
}

#[test]
fn more_rows_than_job_slots_all_finish_without_input() {
    let w = world();
    let count = MAX_THUMB_JOBS + 3;
    for n in 0..count {
        let blob = w.server.add_blob(&png(n as u32 + 3, n as u32 + 4));
        let item_id = format!("component/misc/queued-piece-{n}");
        let id = || drydock_library::Id::new(&item_id).expect("valid id");
        w.server.add_item(
            Item {
                id: id(),
                kind: Kind::Component,
                title: format!("Queued piece {n}"),
                description: "Many rows".into(),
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
                id: id(),
                version: 1,
                kind: Kind::Component,
                schema: 1,
                files: [(
                    "thumb.png".to_string(),
                    FileEntry {
                        sha256: blob,
                        size: 20,
                    },
                )]
                .into_iter()
                .collect(),
                attributes: Default::default(),
                min_client: None,
            }],
        );
    }
    let source = Arc::new(w.fresh_source());
    let panel = listed(&source, "Queued piece");
    let titles = titles_with_picture(&panel);
    assert_eq!(titles.len(), count);
    let (mut h, wanted) = fresh_harness(panel);
    let ok = run_like_the_app(&mut h, &wanted, |h| all_pictures_shown(h, &titles));
    assert!(
        ok,
        "queued thumbnails never finished; still loading: {}",
        h.state().thumbs().pending()
    );
    assert_eq!(h.state().thumbs().pending(), 0);
}
