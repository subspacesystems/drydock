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
pub fn os(ctx: &egui::Context) -> Os {
    let id = egui::Id::new("drydock_shortcuts_os");
    ctx.data(|data| data.get_temp::<Os>(id))
        .unwrap_or_else(Os::current)
}

/// Store the OS for this context (tests call it with `Os::Mac` on Linux; the app never does).
pub fn set_os(ctx: &egui::Context, os: Os) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("drydock_shortcuts_os"), os));
}

/// The shortcut `text` (written the Linux way: `Ctrl+Shift+S`, `Alt+X`, `F1`, `Delete`) as `os`
/// shows it. Linux and Windows: `text` unchanged. Mac: modifiers become symbols in the Mac
/// order, Control, Option, Shift, Command, with no separators, then the key: `Ctrl+N` is `⌘N`,
/// `Ctrl+Shift+S` is `⇧⌘S`, `Shift+Z` is `⇧Z`, `Alt+X` is `⌥X`.
pub fn shortcut_text(os: Os, text: &str) -> String {
    if os != Os::Mac {
        return text.to_owned();
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let tokens: Vec<&str> = text.split('+').collect();
    let mut key = text;
    let mut consumed = 0usize;
    while consumed < tokens.len().saturating_sub(1) {
        match tokens[consumed] {
            "Ctrl" => ctrl = true,
            "Alt" => alt = true,
            "Shift" => shift = true,
            _ => break,
        }
        consumed += 1;
    }
    if consumed > 0 {
        key = &text[text
            .match_indices('+')
            .nth(consumed - 1)
            .map_or(text.len(), |(i, _)| i + 1)..];
    }
    let mut out = String::new();
    if alt {
        out.push('⌥');
    }
    if shift {
        out.push('⇧');
    }
    if ctrl {
        out.push('⌘');
    }
    out.push_str(key);
    out
}

/// The modifiers for keyboard shortcuts and the selection toggle: `ctrl` is egui's
/// `command` (Ctrl on Linux and Windows, ⌘ on Mac); `shift` and `alt` as they are.
pub fn shortcut_modifiers(_os: Os, modifiers: egui::Modifiers) -> Modifiers {
    Modifiers {
        shift: modifiers.shift,
        ctrl: modifiers.command,
        alt: modifiers.alt,
    }
}

/// The modifiers handed to `tool` for pointer input. Linux and Windows: `shortcut_modifiers`.
/// Mac, in a tool that `uses_option(tool)`: `ctrl` is the ⌥ key, `alt` is false, and ⌘ does
/// nothing. Mac, other tools: `shortcut_modifiers`.
pub fn tool_modifiers(os: Os, tool: Tool, modifiers: egui::Modifiers) -> Modifiers {
    if os == Os::Mac && uses_option(tool) {
        Modifiers {
            shift: modifiers.shift,
            ctrl: modifiers.alt,
            alt: false,
        }
    } else {
        shortcut_modifiers(os, modifiers)
    }
}

/// Tools whose own "Ctrl" modifier is ⌥ on Mac: Move (copy toggle), Scale (about the center)
/// and Tape Measure (point guides).
pub fn uses_option(tool: Tool) -> bool {
    matches!(tool, Tool::Move | Tool::Scale | Tool::Tape)
}

/// How hints name the tool modifier: `Ctrl` on Linux and Windows, `⌥` on Mac.
pub fn tool_modifier_name(os: Os) -> &'static str {
    if os == Os::Mac { "⌥" } else { "Ctrl" }
}

/// Tracks a lone tap of the tool modifier (pressed and released with no key or button between),
/// which toggles Move's copy mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoneModifier {
    down: bool,
    lone: bool,
}

impl LoneModifier {
    /// Feed one frame's `events` (with `tool` the active tool and `typing` true while a text
    /// field or the measurements box has the keyboard). Returns how many times copy mode
    /// should toggle: one per lone tap that ended in the Move tool.
    pub fn feed(&mut self, os: Os, events: &[egui::Event], typing: bool, tool: Tool) -> usize {
        let mut toggles = 0;
        for event in events {
            match event {
                egui::Event::ModifiersChanged(modifiers) => {
                    let down = if os == Os::Mac {
                        modifiers.alt
                    } else {
                        modifiers.command
                    };
                    if down && !self.down {
                        self.down = true;
                        self.lone = !typing && tool == Tool::Move;
                    } else if !down && self.down {
                        let toggle = self.lone && !typing && tool == Tool::Move;
                        self.down = false;
                        self.lone = false;
                        if toggle {
                            toggles += 1;
                        }
                    }
                }
                egui::Event::Key {
                    key, pressed: true, ..
                } => {
                    if !matches!(
                        key,
                        egui::Key::ControlLeft
                            | egui::Key::ControlRight
                            | egui::Key::AltLeft
                            | egui::Key::AltRight
                            | egui::Key::ShiftLeft
                            | egui::Key::ShiftRight
                            | egui::Key::SuperLeft
                            | egui::Key::SuperRight
                    ) {
                        self.lone = false;
                    }
                }
                egui::Event::PointerButton { pressed: true, .. } => self.lone = false,
                _ => {}
            }
        }
        toggles
    }
}
