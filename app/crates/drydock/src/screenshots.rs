// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The screenshot set the macOS CI job uploads (`docs/specs/m15-mac-screenshots.md`): what each
//! picture shows, how it is drawn into an `egui::Ui`, and the index page that lists them.
//! The example `mac_shots` renders these with egui_kittest's wgpu renderer and writes the PNGs.

/// One screenshot: a file `NAME.png` of a window or dialog at a fixed size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    /// File stem: `NN-kebab-name`, two digits first so the files sort in this order.
    pub name: &'static str,
    /// What the picture shows, one line, for the index page.
    pub title: &'static str,
    /// Width and height in points; the PNG is rendered at 2 pixels per point (Retina).
    pub size: (u32, u32),
    /// Accessible labels clicked in order (menu titles, items) before the picture is taken.
    pub click: &'static [&'static str],
}

/// The set, in file order.
pub const SHOTS: &[Shot] = &[
    Shot {
        name: "01-main-window",
        title: "Main window with the sample model",
        size: (1280, 800),
        click: &[],
    },
    Shot {
        name: "02-file-menu",
        title: "File menu open",
        size: (1280, 800),
        click: &["File"],
    },
    Shot {
        name: "03-edit-menu",
        title: "Edit menu open",
        size: (1280, 800),
        click: &["Edit"],
    },
    Shot {
        name: "04-materials",
        title: "Materials panel",
        size: (420, 640),
        click: &[],
    },
    Shot {
        name: "05-entity-info",
        title: "Entity Info of a board",
        size: (360, 560),
        click: &[],
    },
    Shot {
        name: "06-cut-list",
        title: "Cut List dialog",
        size: (660, 500),
        click: &[],
    },
    Shot {
        name: "07-stock",
        title: "Stock dialog",
        size: (560, 440),
        click: &[],
    },
    Shot {
        name: "08-print-setup",
        title: "Print Setup dialog",
        size: (520, 520),
        click: &[],
    },
    Shot {
        name: "09-about",
        title: "About Drydock",
        size: (480, 420),
        click: &[],
    },
];

/// Draws the shot's contents into `ui` (which fills the shot's size): the window chrome and a
/// sample model for the main window, or the dialog's own `*_ui` function with sample data.
/// Deterministic: no clock, no files, no network.
pub fn shot_ui(shot: &Shot, ui: &mut eframe::egui::Ui) {
    let _ = (shot, ui);
    unimplemented!("m15-mac-screenshots")
}

/// The `index.md` placed next to the PNGs and used as the job summary: a heading, then one line
/// `- NAME.png: TITLE` per shot in `SHOTS` order (see `tests/mac_screenshots.rs`).
pub fn index_markdown() -> String {
    unimplemented!("m15-mac-screenshots")
}
