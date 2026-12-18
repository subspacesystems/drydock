// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-thumb-repaint: in a real X11 window, a dialog titled like the Library whose
//! content changes on a worker thread is drawn again after `request_library_repaint`, with no
//! input and no keep-alive repaint in the app. (egui_kittest has one viewport and cannot show
//! this.) Runs under Xvfb with DRYDOCK_GUI_TESTS=1 and skips itself otherwise.
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use drydock::dialog::{DialogWindow, dialog_window};
use drydock::library_panel::{LIBRARY_TITLE, request_library_repaint};
use eframe::egui;

struct Probe {
    open: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
    /// Times the dialog's content ran.
    drawn: Arc<AtomicUsize>,
    /// What the worker changes; the dialog shows it.
    value: Arc<AtomicUsize>,
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl eframe::App for Probe {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        *self.ctx.lock().unwrap() = Some(ctx.clone());
        ui.label("root");
        let mut open = self.open.load(Ordering::SeqCst);
        let drawn = self.drawn.clone();
        let value = self.value.load(Ordering::SeqCst);
        dialog_window(
            &ctx,
            &DialogWindow {
                title: LIBRARY_TITLE,
                size: egui::vec2(240.0, 140.0),
            },
            &mut open,
            |ui| {
                drawn.fetch_add(1, Ordering::SeqCst);
                ui.label(format!("value {value}"));
            },
        );
        if self.quit.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // Deliberately no request_repaint_after: only the worker's request may redraw.
    }
}

fn run_probe(probe: Probe) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("library-repaint-root")
            .with_position([100.0, 100.0])
            .with_inner_size([480.0, 320.0]),
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11().with_any_thread(true);
        })),
        ..Default::default()
    };
    eframe::run_native(
        "library-repaint-root",
        options,
        Box::new(move |_cc| Ok(Box::new(probe))),
    )
    .map_err(|err| err.to_string())
}

fn find_window(title: &str) -> Option<u32> {
    let out = Command::new("xdotool")
        .args(["search", "--onlyvisible", "--name", &format!("^{title}$")])
        .output()
        .expect("xdotool runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .and_then(|line| line.trim().parse().ok())
}

fn wait_until(what: &str, seconds: u64, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_worker_update_is_drawn_in_the_dialog_window_without_input() {
    if std::env::var_os("DRYDOCK_GUI_TESTS").is_none() || std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: needs DRYDOCK_GUI_TESTS=1 and an X display");
        return;
    }
    let open = Arc::new(AtomicBool::new(false));
    let quit = Arc::new(AtomicBool::new(false));
    let drawn = Arc::new(AtomicUsize::new(0));
    let value = Arc::new(AtomicUsize::new(0));
    let ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::default();
    let probe = Probe {
        open: open.clone(),
        quit: quit.clone(),
        drawn: drawn.clone(),
        value: value.clone(),
        ctx: ctx_slot.clone(),
    };
    let app = thread::spawn(move || run_probe(probe));

    wait_until("root window never became visible", 60, || {
        find_window("library-repaint-root").is_some()
    });
    open.store(true, Ordering::SeqCst);
    // The probe does not repaint on its own: wake it once so it sees the flag.
    ctx_slot.lock().unwrap().as_ref().unwrap().request_repaint();
    wait_until("dialog never became visible", 60, || {
        find_window(LIBRARY_TITLE).is_some()
    });
    // Let it go quiet: no more frames without a reason.
    thread::sleep(Duration::from_secs(3));
    let before = drawn.load(Ordering::SeqCst);
    thread::sleep(Duration::from_secs(1));
    assert_eq!(
        drawn.load(Ordering::SeqCst),
        before,
        "the probe keeps repainting by itself, so the test would prove nothing"
    );

    // A worker finishes and asks for the Library's repaint.
    let ctx = ctx_slot.lock().unwrap().clone().unwrap();
    value.store(7, Ordering::SeqCst);
    thread::spawn(move || request_library_repaint(&ctx))
        .join()
        .unwrap();
    wait_until(
        "the dialog was not drawn again after the worker's repaint request",
        5,
        || drawn.load(Ordering::SeqCst) > before,
    );

    quit.store(true, Ordering::SeqCst);
    ctx_slot.lock().unwrap().as_ref().unwrap().request_repaint();
    let end = Instant::now() + Duration::from_secs(20);
    while !app.is_finished() && Instant::now() < end {
        thread::sleep(Duration::from_millis(100));
    }
}
