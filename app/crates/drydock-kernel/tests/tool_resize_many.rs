// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool's ends for several boards and panels
//! (`docs/specs/m21-stock-scale-many.md`). One part is in `tool_resize.rs`.

use drydock_kernel::board::*;
use drydock_kernel::board_ends::*;
use drydock_kernel::model::*;
use drydock_kernel::select::{Entity, instance_segments};
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::Target;
use drydock_kernel::tools::resize::*;
use drydock_kernel::units::Unit;
use glam::{DMat4, DVec3};

const T: f64 = 0.0381;
const W: f64 = 0.0889;
const INCH: f64 = 0.0254;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-9, "got {got}, want {want}");
}

/// Several parts in the root body, all selected, and the tool.
struct World {
    model: Model,
    undo: UndoStack,
    tool: ResizeTool,
    board: StockId,
    parts: Vec<InstanceId>,
}

impl World {
    fn new() -> World {
        let mut model = Model::new();
        let board = model
            .add_stock_item(StockItem::board("2x4", T, W), &mut ModelEdit::new())
            .unwrap();
        World {
            model,
            undo: UndoStack::new(),
            tool: ResizeTool::new(),
            board,
            parts: Vec::new(),
        }
    }

    /// A 2x4 along +x from `at`.
    fn add(&mut self, length: f64, at: DVec3) -> InstanceId {
        let part = self
            .model
            .add_board(
                BodyId::Root,
                &BoardParams::new(self.board, length).into(),
                DMat4::from_translation(at),
                &mut ModelEdit::new(),
            )
            .unwrap();
        self.parts.push(part);
        part
    }

    /// Both end at x = 1; the first is 1 m long, the second 0.5 m.
    fn pair() -> World {
        let mut w = World::new();
        w.add(1.0, DVec3::ZERO);
        w.add(0.5, v(0.5, 1.0, 0.0));
        w
    }

    fn selection(&self) -> Vec<Entity> {
        self.parts.iter().map(|&p| Entity::Instance(p)).collect()
    }

    fn grips(&self) -> Vec<AlignedEnds> {
        grips(&self.model, &self.selection())
    }

    #[track_caller]
    fn grab(&mut self, out: DVec3) {
        let grip = self
            .grips()
            .into_iter()
            .find(|g| (g.out - out).length() < 1e-9)
            .expect("a grip that way");
        self.tool.grab(grip);
    }

    fn click_how(&mut self, p: DVec3, about_center: bool) -> Result<(), ResizeError> {
        let mut target = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut self.undo,
            unit: Unit::Inch,
        };
        let result = self.tool.click(p, about_center, &mut target);
        assert!(self.model.validate().is_empty());
        result
    }

    fn click(&mut self, p: DVec3) -> Result<(), ResizeError> {
        self.click_how(p, false)
    }

    fn typed(&mut self, text: &str) -> Result<(), ResizeError> {
        let mut target = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut self.undo,
            unit: Unit::Inch,
        };
        let result = self.tool.typed(text, &mut target);
        assert!(self.model.validate().is_empty());
        result
    }

    /// Smallest and largest x of a part's corners.
    fn span(&self, part: InstanceId) -> (f64, f64) {
        instance_segments(&self.model, BodyId::Root, part)
            .into_iter()
            .flat_map(|(a, b)| [a.x, b.x])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            })
    }

    #[track_caller]
    fn spans(&self, want: &[(f64, f64)]) {
        assert_eq!(self.parts.len(), want.len());
        for (&part, &(lo, hi)) in self.parts.iter().zip(want) {
            let got = self.span(part);
            near(got.0, lo);
            near(got.1, hi);
        }
    }
}

#[test]
fn only_a_side_where_every_end_lines_up_has_a_grip() {
    let w = World::pair();
    let grips = w.grips();
    assert_eq!(grips.len(), 1);
    assert!((grips[0].out - DVec3::X).length() < 1e-9);
    assert_eq!(grips[0].ends.len(), 2);

    let mut w = World::new();
    w.add(1.0, DVec3::ZERO);
    w.add(1.0, v(0.0, 1.0, 0.0));
    w.add(1.0, v(0.0, 2.0, 0.0));
    let grips = w.grips();
    assert_eq!(grips.len(), 2);
    assert!(grips.iter().all(|g| g.ends.len() == 3));
    // One part that doesn't line up, and there are no ends at all.
    w.add(0.7, v(0.1, 3.0, 0.0));
    assert!(w.grips().is_empty());
}

#[test]
fn something_that_isnt_stock_among_the_parts_means_no_ends() {
    let mut w = World::new();
    w.add(1.0, DVec3::ZERO);
    let other = w.add(1.0, v(0.0, 1.0, 0.0));
    assert_eq!(w.grips().len(), 2);
    let definition = w.model.root().instance(other).unwrap().definition;
    w.model
        .turn_freeform(definition, &mut ModelEdit::new())
        .unwrap();
    assert!(w.grips().is_empty());
}

#[test]
fn every_part_changes_by_the_same_distance_in_one_step() {
    let mut w = World::pair();
    w.grab(DVec3::X);
    assert_eq!(w.click(v(1.25, 0.0, 0.0)), Ok(()));
    w.spans(&[(0.0, 1.25), (0.5, 1.25)]);
    assert_eq!(w.undo.undo_count(), 1);
    w.undo.undo(&mut w.model).unwrap();
    w.spans(&[(0.0, 1.0), (0.5, 1.0)]);
}

#[test]
fn about_the_centre_each_part_keeps_its_own_middle() {
    let mut w = World::pair();
    w.grab(DVec3::X);
    assert_eq!(w.click_how(v(1.1, 0.0, 0.0), true), Ok(()));
    w.spans(&[(-0.1, 1.1), (0.4, 1.1)]);
}

#[test]
fn a_typed_amount_is_added_to_each_part() {
    let mut w = World::pair();
    w.grab(DVec3::X);
    w.tool.move_to(v(0.9, 0.0, 0.0), false, &w.model);
    assert_eq!(w.typed("1.5"), Ok(()));
    w.spans(&[(0.0, 1.0 - 1.5 * INCH), (0.5, 1.0 - 1.5 * INCH)]);
    assert_eq!(w.typed("2"), Ok(()));
    w.spans(&[(0.0, 1.0 - 2.0 * INCH), (0.5, 1.0 - 2.0 * INCH)]);
    assert_eq!(w.undo.undo_count(), 1);
}

#[test]
fn a_part_that_refuses_holds_all_of_them() {
    let mut w = World::pair();
    w.grab(DVec3::X);
    w.tool.move_to(v(0.8, 0.0, 0.0), false, &w.model);
    // Too short for the 0.5 m board only.
    assert_eq!(w.click(v(0.3, 0.0, 0.0)), Err(ResizeError::TooShort));
    near(w.tool.drag().expect("dragging").change, -0.2);
    w.spans(&[(0.0, 1.0), (0.5, 1.0)]);
    assert_eq!(w.undo.undo_count(), 0);
}

#[test]
fn the_preview_has_every_part() {
    let mut w = World::pair();
    w.grab(DVec3::X);
    w.tool.move_to(v(1.25, 0.0, 0.0), false, &w.model);
    let lines = w.tool.drag().expect("dragging").preview(&w.model);
    assert_eq!(lines.len(), 24);
    w.spans(&[(0.0, 1.0), (0.5, 1.0)]);
}
