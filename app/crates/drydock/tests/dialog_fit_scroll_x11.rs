// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-dialog-fit-scroll: in a real X11 window, a dialog whose content holds its own
//! `ScrollArea` (the Cut List, and two scroll areas side by side as in the library panel) opens
//! tall enough to show all of it instead of collapsing to the area above the scroll area.
//! Runs under Xvfb with DRYDOCK_GUI_TESTS=1 and skips itself otherwise.
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use drydock::cutlist_ui::{CutListDialog, CutListTable, MaterialsRow, cut_list_window};
use drydock::dialog::{DialogWindow, dialog_window};
use eframe::egui;

/// The probes share this display, so only one test may drive it at a time.
static DISPLAY_LOCK: Mutex<()> = Mutex::new(());

fn serialize() -> MutexGuard<'static, ()> {
    DISPLAY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone, Copy)]
enum Kind {
    CutList,
    Columns,
}

const PART_ROWS: usize = 16;
const COLUMN_ROWS: usize = 16;
/// An Ends cell long enough that the table is wider than the 640-point default window.
const LONG_ENDS: &str =
    "30\u{b0} miter one end; 45\u{b0} miter other end; 15\u{b0} bevel both ends";

fn table() -> CutListTable {
    let cells = |row: usize| -> Vec<String> {
        [
            "1",
            &format!("Part {row}"),
            "",
            "24",
            "3.5",
            "0.75",
            "Oak",
            LONG_ENDS,
        ]
        .map(String::from)
        .to_vec()
    };
    CutListTable {
        parts_header: [
            "Qty",
            "Name",
            "Stock",
            "Length (in)",
            "Width (in)",
            "Thickness (in)",
            "Material",
            "Ends",
        ]
        .map(String::from)
        .to_vec(),
        parts: (0..PART_ROWS).map(cells).collect(),
        parts_oversize: vec![false; PART_ROWS],
        parts_warning: None,
        materials_header: [
            "Material",
            "Stock",
            "Thickness (in)",
            "Sheet size (in)",
            "Amount",
            "Unit",
        ]
        .map(String::from)
        .to_vec(),
        materials: (0..3)
            .map(|i| MaterialsRow {
                cells: [
                    format!("Material {i}"),
                    String::new(),
                    String::new(),
                    String::new(),
                    "1.5".into(),
                    "board feet".into(),
                ],
                warning: false,
            })
            .collect(),
    }
}

struct Probe {
    kind: Kind,
    title: &'static str,
    open: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
    dialog: CutListDialog,
    table: CutListTable,
}

impl eframe::App for Probe {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.label("root");
        self.dialog.open = self.open.load(Ordering::SeqCst);
        match self.kind {
            Kind::CutList => {
                cut_list_window(&ctx, &mut self.dialog, false, &self.table);
            }
            Kind::Columns => {
                let mut open = self.dialog.open;
                let window = DialogWindow {
                    title: self.title,
                    size: egui::vec2(640.0, 480.0),
                };
                dialog_window(&ctx, &window, &mut open, |ui| {
                    ui.columns(2, |columns| {
                        for (n, ui) in columns.iter_mut().enumerate() {
                            egui::ScrollArea::vertical().id_salt(n).show(ui, |ui| {
                                for row in 0..COLUMN_ROWS {
                                    ui.label(format!("column {n} row {row}"));
                                }
                            });
                        }
                    });
                });
                self.dialog.open = open;
            }
        }
        if !self.dialog.open {
            let _ = self
                .open
                .compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst);
        }
        if self.quit.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn run_probe(probe: Probe, root_title: &'static str) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(root_title)
            .with_position([100.0, 100.0])
            .with_inner_size([480.0, 320.0]),
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11().with_any_thread(true);
        })),
        ..Default::default()
    };
    eframe::run_native(
        root_title,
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

fn wait_for(title: &str) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if let Some(id) = find_window(title) {
            return id;
        }
        thread::sleep(Duration::from_millis(200));
    }
    panic!("window {title:?} never became visible");
}

/// The window's (width, height) in pixels, from `xwininfo`.
fn size(id: u32) -> (i32, i32) {
    let out = Command::new("xwininfo")
        .args(["-id", &id.to_string()])
        .output()
        .expect("xwininfo runs");
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |name: &str| -> i32 {
        text.lines()
            .find_map(|line| line.trim().strip_prefix(name))
            .and_then(|rest| rest.trim().parse().ok())
            .unwrap_or_else(|| panic!("no {name} in xwininfo output: {text}"))
    };
    (field("Width:"), field("Height:"))
}

/// Opens the probe's dialog and returns the settled size of its window. The display resets
/// when its last client leaves, so an app that connects at that moment can exit before opening
/// a window; such a probe is started again.
fn dialog_size(kind: Kind, root_title: &'static str, dialog_title: &'static str) -> (i32, i32) {
    let open = Arc::new(AtomicBool::new(false));
    let quit = Arc::new(AtomicBool::new(false));
    let spawn = || {
        let probe = Probe {
            kind,
            title: dialog_title,
            open: Arc::clone(&open),
            quit: Arc::clone(&quit),
            dialog: CutListDialog::default(),
            table: table(),
        };
        thread::spawn(move || run_probe(probe, root_title))
    };
    let mut app = spawn();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if find_window(root_title).is_some() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "window {root_title:?} never became visible"
        );
        if app.is_finished() {
            let _ = app.join();
            app = spawn();
        }
        thread::sleep(Duration::from_millis(200));
    }
    thread::sleep(Duration::from_secs(1));
    open.store(true, Ordering::SeqCst);
    let dialog = wait_for(dialog_title);
    thread::sleep(Duration::from_secs(3));
    let got = size(dialog);

    quit.store(true, Ordering::SeqCst);
    let end = Instant::now() + Duration::from_secs(20);
    while !app.is_finished() && Instant::now() < end {
        thread::sleep(Duration::from_millis(100));
    }
    got
}

fn enabled() -> bool {
    if std::env::var_os("DRYDOCK_GUI_TESTS").is_none() || std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: needs DRYDOCK_GUI_TESTS=1 and an X display");
        return false;
    }
    true
}

#[test]
fn cut_list_window_is_tall_enough_for_every_row() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    // 16 part rows + 3 material rows + 2 headers + 2 headings + the top row: well over 20
    // lines of at least 16 px each. The bug left about 110.
    let (_, got) = dialog_size(Kind::CutList, "fit-scroll-root-cut", "Cut List");
    assert!(
        got >= 400,
        "the Cut List window collapsed to {got} px; it must fit its tables"
    );
}

#[test]
fn dialog_with_two_scroll_columns_is_tall_enough() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    let (_, got) = dialog_size(Kind::Columns, "fit-scroll-root-cols", "fit-scroll-columns");
    assert!(
        got >= COLUMN_ROWS as i32 * 16,
        "the two-column dialog collapsed to {got} px; it must fit {COLUMN_ROWS} rows"
    );
}

#[test]
fn cut_list_window_is_wide_enough_for_every_column() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    // Eight columns with the long Ends text above come to well over 800 points; the default
    // window is 640 wide. The window must grow, but never past the screen (Xvfb: at least 1024).
    let (width, _) = dialog_size(Kind::CutList, "fit-scroll-root-wide", "Cut List");
    assert!(
        width > 700,
        "the Cut List window stayed {width} px wide; it must fit its columns"
    );
    assert!(width <= 1920, "the Cut List window is {width} px wide");
}
