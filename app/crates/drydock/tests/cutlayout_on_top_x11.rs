// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m20-cutlayout-on-top: the Cut Layout window belongs to the Cut List window, is raised by
//! every press of `Cut layout...` and closes with the Cut List
//! (`docs/specs/m20-cutlayout-on-top.md`). The window-manager side can only be checked on X11:
//! that test runs under Xvfb with DRYDOCK_GUI_TESTS=1 and skips itself otherwise.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use drydock::cutlist_ui::{CutListDialog, CutListEvent};
use drydock::cutplan_ui::CutLayoutDialog;
use drydock::dialog::dialog_viewport_id;
use drydock::tool_windows::{
    cut_layout_follows_cut_list, cut_layout_window, cut_list_window, open_cut_layout,
};
use drydock_kernel::model::Model;
use eframe::egui::{self, ViewportCommand, ViewportId};

const LIST: &str = "Cut List";
const LAYOUT: &str = "Cut Layout";
const ROOT: &str = "cutlayout-probe-root";

/// The two windows' state, shown as the app shows them.
struct Windows {
    list: CutListDialog,
    layout: CutLayoutDialog,
    model: Model,
}

impl Windows {
    fn new() -> Self {
        Windows {
            list: CutListDialog {
                open: true,
                ..CutListDialog::default()
            },
            layout: CutLayoutDialog::new(None),
            model: Model::new(),
        }
    }

    /// One frame: the Cut List, then (`press`) its button, then the Cut Layout.
    fn show(&mut self, ctx: &egui::Context, press: bool) {
        let event = cut_list_window(ctx, &mut self.list, None, Some(&self.model));
        if press || event == CutListEvent::CutLayout {
            open_cut_layout(ctx, &mut self.layout);
        }
        cut_layout_follows_cut_list(&self.list, &mut self.layout);
        cut_layout_window(
            ctx,
            &mut self.layout,
            self.list.selection_only,
            None,
            Some(&self.model),
        );
    }
}

// -- without a display ----------------------------------------------------------------------

type Commands = Rc<RefCell<Vec<(ViewportId, ViewportCommand)>>>;

fn record(commands: &Commands, out: &egui::FullOutput) {
    for (id, viewport) in &out.viewport_output {
        for command in &viewport.commands {
            commands.borrow_mut().push((*id, command.clone()));
        }
    }
}

/// A context whose dialogs are viewports of their own, recording every viewport command.
struct Rig {
    ctx: egui::Context,
    windows: Windows,
    commands: Commands,
    time: f64,
}

impl Rig {
    fn new() -> Self {
        let commands: Commands = Rc::default();
        let log = Rc::clone(&commands);
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let mut raw = egui::RawInput {
                viewport_id: viewport.ids.this,
                ..Default::default()
            };
            raw.viewports
                .insert(viewport.ids.this, egui::ViewportInfo::default());
            let mut callback = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(raw, |ui| callback(ui));
            out.textures_delta.clear();
            record(&log, &out);
        });
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        ctx.set_fonts(drydock::look::font_definitions());
        Rig {
            ctx,
            windows: Windows::new(),
            commands,
            time: 0.0,
        }
    }

    fn step(&mut self, press: bool) {
        let raw = egui::RawInput {
            time: Some(self.time),
            ..Default::default()
        };
        self.time += 0.1;
        let windows = &mut self.windows;
        let mut out = self.ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            windows.show(&ctx, press);
        });
        out.textures_delta.clear();
        record(&self.commands, &out);
    }

    fn run(&mut self) {
        for _ in 0..4 {
            self.step(false);
        }
    }

    fn focused_layout(&self) -> bool {
        self.commands.borrow().iter().any(|(id, command)| {
            *id == dialog_viewport_id(LAYOUT) && matches!(command, ViewportCommand::Focus)
        })
    }
}

#[test]
fn pressing_the_button_opens_the_cut_layout() {
    let mut rig = Rig::new();
    rig.run();
    assert!(!rig.windows.layout.open);
    rig.step(true);
    rig.run();
    assert!(rig.windows.layout.open);
}

#[test]
fn pressing_the_button_again_focuses_the_open_cut_layout() {
    let mut rig = Rig::new();
    rig.run();
    rig.step(true);
    rig.run();
    rig.commands.borrow_mut().clear();
    rig.run();
    assert!(!rig.focused_layout(), "no focus is taken without a press");
    rig.step(true);
    rig.run();
    assert!(rig.focused_layout(), "{:?}", rig.commands.borrow());
    assert!(rig.windows.layout.open);
}

#[test]
fn closing_the_cut_list_closes_the_cut_layout_for_good() {
    let mut rig = Rig::new();
    rig.run();
    rig.step(true);
    rig.run();
    rig.windows.list.open = false;
    rig.step(false);
    assert!(!rig.windows.layout.open);
    rig.windows.list.open = true;
    rig.run();
    assert!(!rig.windows.layout.open, "it does not come back by itself");
    rig.step(true);
    rig.run();
    assert!(rig.windows.layout.open);
}

// -- on X11 ---------------------------------------------------------------------------------

const PRESS: usize = 1;
const CLOSE_LIST: usize = 2;
const OPEN_LIST: usize = 3;
const QUIT: usize = 4;

struct Probe {
    windows: Windows,
    command: Arc<AtomicUsize>,
}

impl eframe::App for Probe {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.label("root");
        let command = self.command.swap(0, Ordering::SeqCst);
        match command {
            CLOSE_LIST => self.windows.list.open = false,
            OPEN_LIST => self.windows.list.open = true,
            QUIT => ctx.send_viewport_cmd(ViewportCommand::Close),
            _ => {}
        }
        self.windows.show(&ctx, command == PRESS);
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

/// Runs the probe app on X11 in this (non-main) thread until told to quit.
fn run_probe(command: Arc<AtomicUsize>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(ROOT)
            .with_inner_size([320.0, 240.0]),
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11().with_any_thread(true);
        })),
        ..Default::default()
    };
    eframe::run_native(
        ROOT,
        options,
        Box::new(move |_cc| {
            Ok(Box::new(Probe {
                windows: Windows::new(),
                command,
            }))
        }),
    )
    .map_err(|err| err.to_string())
}

/// The id of the visible window titled exactly `title`, if there is one.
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

fn transient_for(id: u32) -> Option<u32> {
    let out = Command::new("xprop")
        .args(["-id", &id.to_string(), "WM_TRANSIENT_FOR"])
        .output()
        .expect("xprop runs");
    let line = String::from_utf8_lossy(&out.stdout);
    let hex = line.split("# 0x").nth(1)?;
    u32::from_str_radix(hex.trim(), 16).ok()
}

fn wait_for<T>(what: &str, mut get: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(value) = get() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn the_cut_layout_window_is_transient_for_the_cut_list() {
    if std::env::var_os("DRYDOCK_GUI_TESTS").is_none() || std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: needs DRYDOCK_GUI_TESTS=1 and an X display");
        return;
    }
    let command = Arc::new(AtomicUsize::new(0));
    let app = {
        let command = Arc::clone(&command);
        thread::spawn(move || run_probe(command))
    };
    let settle = || thread::sleep(Duration::from_secs(1));

    let root = wait_for("the main window", || find_window(ROOT));
    let list = wait_for("the Cut List", || find_window(LIST));
    command.store(PRESS, Ordering::SeqCst);
    let layout = wait_for("the Cut Layout", || find_window(LAYOUT));
    settle();
    assert_eq!(transient_for(list), Some(root));
    assert_eq!(transient_for(layout), Some(list), "owned by the Cut List");

    command.store(CLOSE_LIST, Ordering::SeqCst);
    wait_for("both windows to close", || {
        (find_window(LIST).is_none() && find_window(LAYOUT).is_none()).then_some(())
    });

    command.store(OPEN_LIST, Ordering::SeqCst);
    let list = wait_for("the Cut List again", || find_window(LIST));
    settle();
    assert_eq!(find_window(LAYOUT), None);
    command.store(PRESS, Ordering::SeqCst);
    let layout = wait_for("the Cut Layout again", || find_window(LAYOUT));
    settle();
    assert_eq!(
        transient_for(layout),
        Some(list),
        "owned by the new Cut List window"
    );

    command.store(QUIT, Ordering::SeqCst);
    let end = Instant::now() + Duration::from_secs(20);
    while !app.is_finished() && Instant::now() < end {
        thread::sleep(Duration::from_millis(100));
    }
}
