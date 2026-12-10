// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Keyboard shortcuts per operating system: what the menus show, and which physical key
//! plays the "Ctrl" role in shortcuts and in tools. Pure, so tests can pick the OS.
//!
//! Behaviour: `docs/specs/m15-mac-shortcuts.md`.

use crate::input::{Modifiers, Tool};
use crate::look::Os;
use eframe::egui;

/// The OS the menus and hints are written for in this egui context: what `set_os` stored,
/// else `Os::current()`.
pub fn os(_ctx: &egui::Context) -> Os {
    unimplemented!("m15-mac-shortcuts")
}

/// Store the OS for this context (tests call it with `Os::Mac` on Linux; the app never does).
pub fn set_os(_ctx: &egui::Context, _os: Os) {
    unimplemented!("m15-mac-shortcuts")
}

/// The shortcut `text` (written the Linux way: `Ctrl+Shift+S`, `Alt+X`, `F1`, `Delete`) as `os`
/// shows it. Linux and Windows: `text` unchanged. Mac: modifiers become symbols in the Mac
/// order, Control, Option, Shift, Command, with no separators, then the key: `Ctrl+N` is `⌘N`,
/// `Ctrl+Shift+S` is `⇧⌘S`, `Shift+Z` is `⇧Z`, `Alt+X` is `⌥X`.
pub fn shortcut_text(_os: Os, _text: &str) -> String {
    unimplemented!("m15-mac-shortcuts")
}

/// The modifiers for keyboard shortcuts and the selection toggle: `ctrl` is egui's
/// `command` (Ctrl on Linux and Windows, ⌘ on Mac); `shift` and `alt` as they are.
pub fn shortcut_modifiers(_os: Os, _modifiers: egui::Modifiers) -> Modifiers {
    unimplemented!("m15-mac-shortcuts")
}

/// The modifiers handed to `tool` for pointer input. Linux and Windows: `shortcut_modifiers`.
/// Mac, in a tool that `uses_option(tool)`: `ctrl` is the ⌥ key, `alt` is false, and ⌘ does
/// nothing. Mac, other tools: `shortcut_modifiers`.
pub fn tool_modifiers(_os: Os, _tool: Tool, _modifiers: egui::Modifiers) -> Modifiers {
    unimplemented!("m15-mac-shortcuts")
}

/// Tools whose own "Ctrl" modifier is ⌥ on Mac: Move (copy toggle), Scale (about the center)
/// and Tape Measure (point guides).
pub fn uses_option(_tool: Tool) -> bool {
    unimplemented!("m15-mac-shortcuts")
}

/// How hints name the tool modifier: `Ctrl` on Linux and Windows, `⌥` on Mac.
pub fn tool_modifier_name(_os: Os) -> &'static str {
    unimplemented!("m15-mac-shortcuts")
}

/// Tracks a lone tap of the tool modifier (pressed and released with no key or button between),
/// which toggles Move's copy mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoneModifier {
    #[allow(dead_code)] // skeleton: used once `feed` is written
    down: bool,
    #[allow(dead_code)]
    lone: bool,
}

impl LoneModifier {
    /// Feed one frame's `events` (with `tool` the active tool and `typing` true while a text
    /// field or the measurements box has the keyboard). Returns how many times copy mode
    /// should toggle: one per lone tap that ended in the Move tool.
    pub fn feed(&mut self, _os: Os, _events: &[egui::Event], _typing: bool, _tool: Tool) -> usize {
        unimplemented!("m15-mac-shortcuts")
    }
}
