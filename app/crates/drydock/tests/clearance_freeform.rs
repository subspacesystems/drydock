// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m23-clearance-freeform: Grow and Shrink by Clearance ask before they change the shape of
//! a board or panel (`docs/specs/m23-clearance-freeform.md`).

use drydock::clearance_offset::{Direction, OffsetOutcome, UNEVEN_SCALE};
use drydock::editor::Editor;
use drydock::freeform::{FreeformQuestion, Several, freeform_dialog, freeform_message};
use drydock::input::EditKey;
use drydock_kernel::board::{BoardParams, PanelParams, PartParams};
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::solid::check_body;
use drydock_kernel::stock_items::*;
use eframe::egui::{self, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use glam::{DMat4, DVec3};

const D: f64 = 0.0002;
/// The 2x4 is 38 mm thick and the ply 18 mm, so this shrinks a board but not a panel away.
const DEEP: f64 = 0.012;

struct World {
    model: Model,
    editor: Editor,
    two_by_four: StockId,
    ply: StockId,
}

impl World {
    fn new() -> World {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        let two_by_four = model
            .add_stock_item(StockItem::board("2x4", 0.038, 0.089), &mut log)
            .unwrap();
        let ply = model
            .add_stock_item(StockItem::sheet("Birch ply", 0.018, 2.4, 1.2), &mut log)
            .unwrap();
        World {
            model,
            editor: Editor::new(),
            two_by_four,
            ply,
        }
    }

    fn add(&mut self, params: PartParams, at: f64) -> InstanceId {
        self.model
            .add_board(
                BodyId::Root,
                &params,
                DMat4::from_translation(DVec3::new(0.0, at, 0.0)),
                &mut ModelEdit::new(),
            )
            .unwrap()
    }

    fn board(&mut self, length: f64, at: f64) -> InstanceId {
        let params = PartParams::Board(BoardParams::new(self.two_by_four, length));
        self.add(params, at)
    }

    fn panel(&mut self, at: f64) -> InstanceId {
        let params = PartParams::Panel(PanelParams::new(self.ply, 1.0, 0.5));
        self.add(params, at)
    }

    /// A second placement of `of`'s definition.
    fn copy(&mut self, of: InstanceId, transform: DMat4) -> InstanceId {
        let definition = self.definition(of);
        self.model
            .add_instance(
                BodyId::Root,
                Instance {
                    definition,
                    transform,
                    name: String::new(),
                    material: None,
                },
                &mut ModelEdit::new(),
            )
            .unwrap()
    }

    /// An ordinary component: a board turned freeform before the test starts.
    fn plain(&mut self, at: f64) -> InstanceId {
        let id = self.board(0.5, at);
        let definition = self.definition(id);
        self.model
            .turn_freeform(definition, &mut ModelEdit::new())
            .unwrap();
        id
    }

    fn definition(&self, id: InstanceId) -> DefinitionId {
        self.model.root().instance(id).unwrap().definition
    }

    fn parametric(&self, id: InstanceId) -> bool {
        self.model.is_parametric(self.definition(id))
    }

    fn volume(&self, id: InstanceId) -> f64 {
        check_body(&self.model, BodyId::Definition(self.definition(id)))
            .unwrap()
            .volume
            .unwrap()
    }

    fn select(&mut self, ids: &[InstanceId]) {
        let entities: Vec<Entity> = ids.iter().map(|&id| Entity::Instance(id)).collect();
        self.editor.select(entities);
    }

    fn offset(&mut self, direction: Direction, clearance: f64) -> OffsetOutcome {
        self.editor
            .offset_instances(&mut self.model, direction, clearance)
            .unwrap()
    }

    fn answer(&mut self, yes: bool) -> bool {
        self.editor.answer_freeform(&mut self.model, yes)
    }

    fn steps(&self) -> usize {
        self.editor.undo_stack().undo_count()
    }

    fn question(&self) -> (bool, Option<Several>, DefinitionId) {
        let q = self.editor.freeform_question().expect("a question");
        (q.panel, q.several, q.definition)
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The volume of a 2x4 of `length` grown by `d` on every face (`d` negative shrinks).
fn board_volume(length: f64, d: f64) -> f64 {
    (length + 2.0 * d) * (0.089 + 2.0 * d) * (0.038 + 2.0 * d)
}

#[test]
fn growing_a_board_asks_and_changes_nothing_yet() {
    let mut w = World::new();
    let a = w.board(1.0, 0.0);
    w.select(&[a]);
    let outcome = w.offset(Direction::Grow, D);
    assert_eq!(outcome.changed, 0);
    assert!(outcome.refused.is_empty());
    assert_eq!(w.question(), (false, None, w.definition(a)));
    assert!(w.parametric(a));
    assert!(near(w.volume(a), board_volume(1.0, 0.0)));
    assert_eq!(w.steps(), 0);
    assert_eq!(w.editor.take_offset_outcome(), None);
}

#[test]
fn a_panel_is_asked_about_as_a_panel() {
    let mut w = World::new();
    let p = w.panel(0.0);
    w.select(&[p]);
    w.offset(Direction::Shrink, D);
    assert_eq!(w.question(), (true, None, w.definition(p)));
}

#[test]
fn confirming_turns_it_freeform_and_offsets_it_in_one_undo_step() {
    let mut w = World::new();
    let a = w.board(1.0, 0.0);
    w.select(&[a]);
    w.offset(Direction::Grow, D);
    assert!(w.answer(true));
    assert_eq!(w.editor.freeform_question(), None);
    assert!(!w.parametric(a));
    assert_eq!(
        w.model.made_from(w.definition(a)),
        Some(w.two_by_four),
        "it keeps its stock"
    );
    assert!(near(w.volume(a), board_volume(1.0, D)));
    assert_eq!(w.steps(), 1);
    assert_eq!(
        w.editor.undo_stack().undo_label(),
        Some("Grow by Clearance")
    );
    assert_eq!(w.editor.selection(), &[Entity::Instance(a)]);
    assert!(w.model.validate().is_empty());
    let outcome = w.editor.take_offset_outcome().expect("what it did");
    assert_eq!(outcome.message(), "Grew 1 part by 0.2 mm");
    assert_eq!(w.editor.take_offset_outcome(), None, "only once");

    w.editor.key(EditKey::Undo, &mut w.model);
    assert!(w.parametric(a));
    assert!(near(w.volume(a), board_volume(1.0, 0.0)));
    assert_eq!(w.steps(), 0);
    w.editor.key(EditKey::Redo, &mut w.model);
    assert!(!w.parametric(a));
    assert!(near(w.volume(a), board_volume(1.0, D)));
}

#[test]
fn cancel_changes_nothing_not_even_the_ordinary_parts() {
    let mut w = World::new();
    let plain = w.plain(0.5);
    let a = w.board(1.0, 0.0);
    w.select(&[plain, a]);
    w.offset(Direction::Grow, D);
    assert!(!w.answer(false));
    assert_eq!(w.editor.freeform_question(), None);
    assert!(w.parametric(a));
    assert!(near(w.volume(a), board_volume(1.0, 0.0)));
    assert!(near(w.volume(plain), board_volume(0.5, 0.0)));
    assert_eq!(w.steps(), 0);
    assert_eq!(w.editor.take_offset_outcome(), None);
    assert_eq!(w.editor.selection().len(), 2);
}

#[test]
fn a_mixed_selection_asks_once_and_changes_all_in_one_step() {
    let mut w = World::new();
    let plain = w.plain(0.5);
    let a = w.board(1.0, 0.0);
    w.select(&[plain, a]);
    w.offset(Direction::Grow, D);
    assert_eq!(w.question(), (false, None, w.definition(a)));
    assert!(near(w.volume(plain), board_volume(0.5, 0.0)), "held too");
    assert!(w.answer(true));
    assert!(near(w.volume(plain), board_volume(0.5, D)));
    assert!(near(w.volume(a), board_volume(1.0, D)));
    assert_eq!(w.steps(), 1);
    assert_eq!(
        w.editor.take_offset_outcome().unwrap().message(),
        "Grew 2 parts by 0.2 mm"
    );
    w.editor.key(EditKey::Undo, &mut w.model);
    assert!(near(w.volume(plain), board_volume(0.5, 0.0)));
    assert!(w.parametric(a));
}

#[test]
fn an_ordinary_component_is_not_asked_about() {
    let mut w = World::new();
    let plain = w.plain(0.0);
    w.select(&[plain]);
    let outcome = w.offset(Direction::Grow, D);
    assert_eq!(outcome.changed, 1);
    assert_eq!(w.editor.freeform_question(), None);
    assert_eq!(w.editor.take_offset_outcome(), None);
    assert_eq!(w.steps(), 1);
}

#[test]
fn several_parts_are_named_by_kind() {
    let mut w = World::new();
    let a = w.board(1.0, 0.0);
    let b = w.board(0.7, 0.2);
    let p = w.panel(0.4);
    let q = w.copy(p, DMat4::from_translation(DVec3::new(0.0, 1.2, 0.0)));
    for (ids, panel, several) in [
        (vec![a, b], false, Several::Boards),
        (vec![p, q], true, Several::Panels),
        (vec![a, p], false, Several::Parts),
        (vec![p, a], true, Several::Parts),
    ] {
        w.select(&ids);
        w.offset(Direction::Grow, D);
        assert_eq!(w.question(), (panel, Some(several), w.definition(ids[0])));
        w.answer(false);
    }
    w.select(&[a, b, p, q]);
    w.offset(Direction::Grow, D);
    assert!(w.answer(true));
    for id in [a, b, p, q] {
        assert!(!w.parametric(id));
    }
    assert_eq!(w.steps(), 1);
    assert_eq!(w.editor.take_offset_outcome().unwrap().changed, 3);
}

#[test]
fn a_part_that_cannot_be_offset_stays_a_board() {
    let mut w = World::new();
    let a = w.board(1.0, 0.0);
    let p = w.panel(0.4);
    w.select(&[a, p]);
    w.offset(Direction::Shrink, DEEP);
    assert!(w.answer(true));
    assert!(!w.parametric(a));
    assert!(w.parametric(p), "the refused panel keeps its parameters");
    let outcome = w.editor.take_offset_outcome().unwrap();
    assert_eq!(outcome.changed, 1);
    assert_eq!(outcome.refused.len(), 1);
    assert_eq!(w.steps(), 1);
}

#[test]
fn when_no_part_can_be_offset_there_is_no_step_and_it_stays_a_board() {
    let mut w = World::new();
    let p = w.panel(0.0);
    w.select(&[p]);
    w.offset(Direction::Shrink, DEEP);
    assert!(!w.answer(true));
    assert!(w.parametric(p));
    assert_eq!(w.steps(), 0);
    let outcome = w.editor.take_offset_outcome().unwrap();
    assert_eq!(outcome.changed, 0);
    assert_eq!(outcome.refused.len(), 1);
}

#[test]
fn an_unevenly_stretched_board_is_refused_without_asking() {
    let mut w = World::new();
    let a = w.board(1.0, 0.0);
    let stretched = w.copy(a, DMat4::from_scale(DVec3::new(1.2, 1.0, 1.0)));
    w.select(&[stretched]);
    let outcome = w.offset(Direction::Grow, D);
    assert_eq!(w.editor.freeform_question(), None);
    assert_eq!(outcome.refused[0].reason, UNEVEN_SCALE);
    assert!(w.parametric(a));
    assert_eq!(w.steps(), 0);
}

#[test]
fn the_dialog_asks_about_several_parts() {
    for (several, text) in [
        (
            Several::Boards,
            "Make these boards freeform? They keep their stock but lose their parameters.",
        ),
        (
            Several::Panels,
            "Make these panels freeform? They keep their stock but lose their parameters.",
        ),
        (
            Several::Parts,
            "Make these parts freeform? They keep their stock but lose their parameters.",
        ),
    ] {
        let question = FreeformQuestion {
            definition: DefinitionId(1),
            panel: false,
            several: Some(several),
        };
        assert_eq!(freeform_message(&question), text);
        let mut h = Harness::builder()
            .with_size(egui::vec2(600.0, 400.0))
            .build_ui(move |ui| {
                freeform_dialog(ui.ctx(), &question);
            });
        h.run();
        h.get_by_label(text);
        h.get_by_role_and_label(Role::Button, "Make Freeform");
        h.get_by_role_and_label(Role::Button, "Cancel");
    }
}

#[test]
fn the_guide_says_clearance_asks() {
    let guide = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/guide");
    let stock = std::fs::read_to_string(guide.join("stock.md")).unwrap();
    assert!(stock.contains("Grow by Clearance"));
    let printing = std::fs::read_to_string(guide.join("printing.md")).unwrap();
    assert!(printing.contains("freeform"));
}
