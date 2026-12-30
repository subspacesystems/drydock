// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-dialog-fit-scroll: in a real X11 window, a dialog whose content holds its own
//! `ScrollArea` (the Cut List, and two scroll areas side by side as in the library panel) opens
//! tall enough to show all of it instead of collapsing to the area above the scroll area.
//! m20-dialog-fit-tall: content taller than the screen gives a window of the full allowed
//! height, wholly on the screen, which fits again when reopened with little content.
//! Runs under Xvfb with DRYDOCK_GUI_TESTS=1 and skips itself otherwise.
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use drydock::cutlist_ui::{CutListDialog, CutListTable, MaterialsRow, cut_list_window};
use drydock::dialog::{DialogWindow, SCREEN_MARGIN, dialog_window, dialog_window_fit_width};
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
    /// Plain labels, no grid: one per row.
    Tall,
}

const PART_ROWS: usize = 16;
const COLUMN_ROWS: usize = 16;
/// An Ends cell long enough that the table is wider than the 640-point default window.
const LONG_ENDS: &str =
    "30\u{b0} miter one end; 45\u{b0} miter other end; 15\u{b0} bevel both ends";

fn table(rows: usize) -> CutListTable {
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
        parts: (0..rows).map(cells).collect(),
        parts_oversize: vec![false; rows],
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
    /// Part rows of the Cut List, or lines of the `Tall` dialog; a test changes it while
    /// the probe runs.
    rows: Arc<AtomicUsize>,
}

impl eframe::App for Probe {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.label("root");
        self.dialog.open = self.open.load(Ordering::SeqCst);
        let rows = self.rows.load(Ordering::SeqCst);
        match self.kind {
            Kind::CutList => {
                // As the app does: a closed Cut List is not called at all.
                if self.dialog.open {
                    cut_list_window(&ctx, &mut self.dialog, false, &table(rows));
                }
            }
            Kind::Tall => {
                let mut open = self.dialog.open;
                let window = DialogWindow {
                    title: self.title,
                    size: egui::vec2(640.0, 480.0),
                };
                dialog_window_fit_width(&ctx, &window, &mut open, |ui| {
                    for row in 0..rows {
                        ui.label(format!("row {row}"));
                    }
                });
                self.dialog.open = open;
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

fn run_probe(
    probe: Probe,
    root_title: &'static str,
    position: [f32; 2],
    inner: [f32; 2],
) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(root_title)
            .with_position(position)
            .with_inner_size(inner),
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

/// A running probe application, its dialog closed at first.
struct Session {
    open: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
    rows: Arc<AtomicUsize>,
    dialog_title: &'static str,
    app: thread::JoinHandle<Result<(), String>>,
}

impl Session {
    /// The display resets when its last client leaves, so an app that connects at that moment
    /// can exit before opening a window; such a probe is started again.
    fn start(
        kind: Kind,
        rows: usize,
        root_title: &'static str,
        dialog_title: &'static str,
        position: [f32; 2],
        inner: [f32; 2],
    ) -> Self {
        let open = Arc::new(AtomicBool::new(false));
        let quit = Arc::new(AtomicBool::new(false));
        let rows = Arc::new(AtomicUsize::new(rows));
        let spawn = || {
            let probe = Probe {
                kind,
                title: dialog_title,
                open: Arc::clone(&open),
                quit: Arc::clone(&quit),
                dialog: CutListDialog::default(),
                rows: Arc::clone(&rows),
            };
            thread::spawn(move || run_probe(probe, root_title, position, inner))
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
        Session {
            open,
            quit,
            rows,
            dialog_title,
            app,
        }
    }

    /// Opens the dialog and returns its window once it has had time to settle.
    fn open(&self) -> u32 {
        self.open.store(true, Ordering::SeqCst);
        let dialog = wait_for(self.dialog_title);
        thread::sleep(Duration::from_secs(3));
        dialog
    }

    /// Closes the dialog and waits until its window is gone.
    fn close(&self) {
        self.open.store(false, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(20);
        while find_window(self.dialog_title).is_some() {
            assert!(Instant::now() < deadline, "the dialog did not close");
            thread::sleep(Duration::from_millis(200));
        }
        thread::sleep(Duration::from_secs(1));
    }

    fn set_rows(&self, rows: usize) {
        self.rows.store(rows, Ordering::SeqCst);
        thread::sleep(Duration::from_secs(3));
    }

    fn quit(self) {
        self.quit.store(true, Ordering::SeqCst);
        let end = Instant::now() + Duration::from_secs(20);
        while !self.app.is_finished() && Instant::now() < end {
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Opens the probe's dialog and returns the settled size of its window.
fn dialog_size(kind: Kind, root_title: &'static str, dialog_title: &'static str) -> (i32, i32) {
    let rows = match kind {
        Kind::CutList => PART_ROWS,
        Kind::Columns | Kind::Tall => COLUMN_ROWS,
    };
    let session = Session::start(
        kind,
        rows,
        root_title,
        dialog_title,
        [100.0, 100.0],
        [480.0, 320.0],
    );
    let got = size(session.open());
    session.quit();
    got
}

/// The display's (width, height) in pixels.
fn screen() -> (i32, i32) {
    let out = Command::new("xdotool")
        .arg("getdisplaygeometry")
        .output()
        .expect("xdotool runs");
    let text = String::from_utf8_lossy(&out.stdout);
    let mut numbers = text.split_whitespace().map(|n| n.parse::<i32>().unwrap());
    (numbers.next().unwrap(), numbers.next().unwrap())
}

/// The window's (x, y) on the screen, from `xwininfo`.
fn position(id: u32) -> (i32, i32) {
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
    (
        field("Absolute upper-left X:"),
        field("Absolute upper-left Y:"),
    )
}

/// The height a dialog with more content than the screen holds must have.
fn full_height() -> i32 {
    screen().1 - SCREEN_MARGIN as i32
}

fn assert_full_height(id: u32) {
    let (_, height) = size(id);
    assert!(
        (height - full_height()).abs() <= 4,
        "the dialog is {height} px tall, not {}",
        full_height()
    );
}

fn assert_on_screen(id: u32) {
    let (x, y) = position(id);
    let (width, height) = size(id);
    let (screen_width, screen_height) = screen();
    assert!(
        x >= 0 && y >= 0 && x + width <= screen_width && y + height <= screen_height,
        "the dialog {width}x{height} at ({x}, {y}) is not on the {screen_width}x{screen_height} screen"
    );
}

/// A probe whose main window covers the whole screen, as a maximised Drydock does.
fn maximised(
    kind: Kind,
    rows: usize,
    root_title: &'static str,
    dialog_title: &'static str,
) -> Session {
    let (width, height) = screen();
    Session::start(
        kind,
        rows,
        root_title,
        dialog_title,
        [0.0, 0.0],
        [width as f32, height as f32],
    )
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

#[test]
fn a_cut_list_taller_than_the_screen_opens_at_full_height_and_stays() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    let session = maximised(Kind::CutList, 80, "fit-tall-root-cut", "Cut List");
    let dialog = session.open();
    assert_full_height(dialog);
    assert_on_screen(dialog);
    thread::sleep(Duration::from_secs(1));
    assert_full_height(dialog);
    assert_on_screen(dialog);
    session.quit();
}

#[test]
fn a_tall_cut_list_reopened_with_two_rows_fits_them() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    let session = maximised(Kind::CutList, 80, "fit-tall-root-reopen", "Cut List");
    assert_full_height(session.open());
    session.close();
    session.set_rows(2);
    let dialog = session.open();
    let (_, height) = size(dialog);
    assert!(
        height >= 100 && height < full_height() - 100,
        "reopened with 2 rows, the Cut List is {height} px tall"
    );
    assert_on_screen(dialog);
    session.quit();
}

#[test]
fn a_tall_dialog_opens_wholly_on_the_screen() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    let session = maximised(Kind::Tall, 80, "fit-tall-root-open", "fit-tall-open");
    let dialog = session.open();
    assert_full_height(dialog);
    assert_on_screen(dialog);
    session.quit();
}

#[test]
fn a_dialog_that_grows_while_open_stays_on_the_screen() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    let session = maximised(Kind::Tall, 5, "fit-tall-root-grow", "fit-tall-grow");
    let dialog = session.open();
    session.set_rows(80);
    assert_full_height(dialog);
    assert_on_screen(dialog);
    session.quit();
}

#[test]
fn a_dialog_the_user_moved_is_not_moved_back_when_it_grows() {
    if !enabled() {
        return;
    }
    let _serial = serialize();
    let session = maximised(Kind::Tall, 5, "fit-tall-root-moved", "fit-tall-moved");
    let dialog = session.open();
    let status = Command::new("xdotool")
        .args(["windowmove", &dialog.to_string(), "30", "20"])
        .status()
        .expect("xdotool runs");
    assert!(status.success());
    thread::sleep(Duration::from_secs(1));
    session.set_rows(80);
    assert_full_height(dialog);
    let (x, y) = position(dialog);
    assert!(
        (x - 30).abs() <= 4 && (y - 20).abs() <= 4,
        "the moved dialog went to ({x}, {y})"
    );
    session.quit();
}
