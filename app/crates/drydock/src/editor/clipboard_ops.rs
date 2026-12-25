// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::copy;

impl Editor {
    /// The clipboard, if something was copied or cut. Behaviour:
    /// `docs/specs/m4-app-copy-paste.md`.
    pub fn clipboard(&self) -> Option<&Clipboard> {
        self.clipboard.as_ref()
    }

    /// Copy the selection of the open body to the clipboard. The model is untouched.
    /// True when the clipboard was set.
    pub fn copy(&mut self, model: &Model) -> bool {
        self.idle_edit();
        if self.selection.is_empty() {
            self.message = Some("Select something to copy".to_string());
            return false;
        }
        match copy::extract(model, self.body(model), &self.selection) {
            Ok(clipboard) => {
                self.clipboard = Some(clipboard);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't copy that".to_string());
                false
            }
        }
    }

    /// Copy the selection to the clipboard, then erase it (one undo step "Cut"). True when
    /// the model changed.
    pub fn cut(&mut self, model: &mut Model) -> bool {
        self.idle_edit();
        if self.selection.is_empty() {
            self.message = Some("Select something to cut".to_string());
            return false;
        }
        let body = self.body(model);
        let clipboard = match copy::extract(model, body, &self.selection) {
            Ok(clipboard) => clipboard,
            Err(_) => {
                self.message = Some("Can't cut that".to_string());
                return false;
            }
        };
        match erase(model, body, &self.selection, &mut self.undo, "Cut") {
            Ok(()) => {
                self.clipboard = Some(clipboard);
                self.message = None;
                self.prune(model);
                true
            }
            Err(_) => {
                self.message = Some("Can't cut that".to_string());
                false
            }
        }
    }

    /// Start pasting the clipboard: the Select tool is made current and the copy follows
    /// the cursor until a click places it. True when pasting started.
    pub fn paste(&mut self, model: &Model) -> bool {
        let _ = model;
        self.idle_edit();
        let available = self
            .clipboard
            .as_ref()
            .is_some_and(|clipboard| !clipboard.is_empty());
        if !available {
            self.message = Some("Nothing to paste".to_string());
            return false;
        }
        self.set_tool(Tool::Select);
        self.paste = Some(PasteState { point: None });
        self.message = None;
        true
    }

    /// Whether a paste is waiting for its click.
    pub fn pasting(&self) -> bool {
        self.paste.is_some()
    }

    /// The clipboard's x/y middle at its lowest z: where a paste is held by the cursor.
    fn paste_anchor(&self) -> Option<DVec3> {
        let (min, max) = self.clipboard.as_ref()?.bounds()?;
        Some(DVec3::new(
            (min.x + max.x) * 0.5,
            (min.y + max.y) * 0.5,
            min.z,
        ))
    }

    fn paste_offset(&self, point: DVec3) -> Option<DVec3> {
        Some(point - self.paste_anchor()?)
    }

    /// Edges of the paste as a click would place it now (world coordinates); empty when
    /// not pasting or the cursor has not been over the viewport yet.
    pub fn paste_preview(&self) -> Vec<(DVec3, DVec3)> {
        let Some(paste) = self.paste else {
            return Vec::new();
        };
        let Some(point) = paste.point else {
            return Vec::new();
        };
        let Some(offset) = self.paste_offset(point) else {
            return Vec::new();
        };
        let Some(clipboard) = &self.clipboard else {
            return Vec::new();
        };
        let root = clipboard.model().root();
        let edges: Vec<(DVec3, DVec3)> = if root.instances().next().is_some() {
            let Some((min, max)) = clipboard.bounds() else {
                return Vec::new();
            };
            box_edges(Bounds { min, max })
        } else {
            root.geometry()
                .edges()
                .filter_map(|(_, edge)| {
                    let a = root.geometry().vertex(edge.ends[0])?.position;
                    let b = root.geometry().vertex(edge.ends[1])?.position;
                    Some((a, b))
                })
                .collect()
        };
        edges
            .into_iter()
            .map(|(a, b)| (self.to_world(a + offset), self.to_world(b + offset)))
            .collect()
    }

    pub(super) fn click_paste(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> bool {
        let Some(inf) = self.infer_move_at(model, view, cursor) else {
            return false;
        };
        self.hint = Some(inf);
        if let Some(paste) = self.paste.as_mut() {
            paste.point = Some(inf.point);
        }
        let Some(offset) = self.paste_offset(inf.point) else {
            return false;
        };
        let body = self.body(model);
        let Some(clipboard) = self.clipboard.as_ref() else {
            return false;
        };
        let matrix = DMat4::from_translation(offset);
        match copy::insert(model, body, clipboard, matrix, &mut self.undo, "Paste") {
            Ok(entities) => {
                self.selection = entities;
                self.paste = None;
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't paste that".to_string());
                false
            }
        }
    }
}
