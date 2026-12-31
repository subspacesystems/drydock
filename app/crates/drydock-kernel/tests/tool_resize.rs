// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Scale tool on one board or panel: which ends it offers, dragging, clicking and typing
//! (`docs/specs/m21-stock-scale-tool.md`).

use drydock_kernel::board::*;
use drydock_kernel::board_ends::*;
use drydock_kernel::geom::LINEAR_TOL;
use drydock_kernel::model::*;
use drydock_kernel::select::{Entity, instance_segments};
use drydock_kernel::stock_items::*;
use drydock_kernel::tools::resize::*;
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::{ParseError, Unit};
use glam::{DMat4, DVec2, DVec3};
use proptest::prelude::*;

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

#[track_caller]
fn near_point(got: DVec3, want: DVec3) {
    assert!((got - want).length() <= 1e-9, "got {got}, want {want}");
}

/// One selected part in the root body, and the tool.
struct World {
    model: Model,
    undo: UndoStack,
    tool: ResizeTool,
    part: InstanceId,
}

impl World {
    fn place(params: impl Fn(StockId, StockId) -> PartParams, transform: DMat4) -> World {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        let board = model
            .add_stock_item(StockItem::board("2x4", T, W), &mut log)
            .unwrap();
        let sheet = model
            .add_stock_item(StockItem::sheet("Ply", 0.018, 2.4, 1.2), &mut log)
            .unwrap();
        let part = model
            .add_board(BodyId::Root, &params(board, sheet), transform, &mut log)
            .unwrap();
        World {
            model,
            undo: UndoStack::new(),
            tool: ResizeTool::new(),
            part,
        }
    }

    /// A 1 m 2x4 from the origin along +x.
    fn board() -> World {
        World::place(|b, _| BoardParams::new(b, 1.0).into(), DMat4::IDENTITY)
    }

    /// A panel, 2 m along +x and 1 m along +y, from the origin.
    fn panel() -> World {
        World::place(|_, s| PanelParams::new(s, 2.0, 1.0).into(), DMat4::IDENTITY)
    }

    fn selection(&self) -> [Entity; 1] {
        [Entity::Instance(self.part)]
    }

    fn grips(&self) -> Vec<AlignedEnds> {
        grips(&self.model, &self.selection())
    }

    /// Grab the end whose `out` is `out`.
    #[track_caller]
    fn grab(&mut self, out: DVec3) {
        let grip = self
            .grips()
            .into_iter()
            .find(|g| (g.out - out).length() < 1e-9)
            .expect("a grip that way");
        self.tool.grab(grip);
    }

    fn move_to(&mut self, p: DVec3) {
        self.tool.move_to(p, false, &self.model);
    }

    fn click_how(&mut self, p: DVec3, about_center: bool) -> Result<(), ResizeError> {
        let mut target = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut self.undo,
            unit: Unit::Inch,
        };
        let result = self.tool.click(p, about_center, &mut target);
        assert!(
            self.model.validate().is_empty(),
            "{:?}",
            self.model.validate()
        );
        result
    }

    fn click(&mut self, p: DVec3) -> Result<(), ResizeError> {
        self.click_how(p, false)
    }

    /// Typed in a model that uses inches.
    fn typed(&mut self, text: &str) -> Result<(), ResizeError> {
        let mut target = Target {
            model: &mut self.model,
            body: BodyId::Root,
            undo: &mut self.undo,
            unit: Unit::Inch,
        };
        let result = self.tool.typed(text, &mut target);
        assert!(
            self.model.validate().is_empty(),
            "{:?}",
            self.model.validate()
        );
        result
    }

    fn change(&self) -> f64 {
        self.tool.drag().expect("dragging").change
    }

    fn params(&self) -> &PartParams {
        let definition = self.model.root().instance(self.part).unwrap().definition;
        self.model.board_params(definition).expect("a part")
    }

    /// The stored length.
    fn length(&self) -> f64 {
        match self.params() {
            PartParams::Board(p) => p.length,
            PartParams::Panel(p) => p.length,
        }
    }

    /// The stored width of a panel.
    fn width(&self) -> f64 {
        match self.params() {
            PartParams::Board(_) => panic!("a board"),
            PartParams::Panel(p) => p.width,
        }
    }

    /// Smallest and largest of the part's corners along `direction`.
    fn span(&self, direction: DVec3) -> (f64, f64) {
        instance_segments(&self.model, BodyId::Root, self.part)
            .into_iter()
            .flat_map(|(a, b)| [a, b])
            .map(|p| p.dot(direction))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            })
    }
}

/// The same lines, whatever their order and direction.
#[track_caller]
fn same_lines(got: &[(DVec3, DVec3)], want: &[(DVec3, DVec3)]) {
    let close = |a: &DVec3, b: &DVec3| a.distance(*b) < 1e-6;
    assert_eq!(got.len(), want.len(), "got {got:?}, want {want:?}");
    for (a, b) in want {
        assert!(
            got.iter()
                .any(|(c, d)| (close(a, c) && close(b, d)) || (close(a, d) && close(b, c))),
            "no line {a} to {b} in {got:?}"
        );
    }
}

// -- which ends ---------------------------------------------------------------------------

#[test]
fn a_board_offers_its_two_ends_only() {
    let w = World::board();
    let grips = w.grips();
    assert_eq!(grips.len(), 2);
    near_point(grips[0].out, DVec3::X);
    near_point(grips[0].center, v(1.0, W / 2.0, T / 2.0));
    near_point(grips[1].out, -DVec3::X);
    near_point(grips[1].center, v(0.0, W / 2.0, T / 2.0));
}

#[test]
fn a_panel_offers_both_ends_of_its_length_and_width() {
    let w = World::panel();
    let outs: Vec<DVec3> = w.grips().iter().map(|g| g.out).collect();
    assert_eq!(outs, [DVec3::X, -DVec3::X, DVec3::Y, -DVec3::Y]);
}

#[test]
fn anything_but_one_part_offers_no_ends() {
    let mut w = World::board();
    let stock = w.params().stock();
    let other = w
        .model
        .add_board(
            BodyId::Root,
            &BoardParams::new(stock, 1.0).into(),
            DMat4::from_translation(v(0.0, 1.0, 0.0)),
            &mut ModelEdit::new(),
        )
        .unwrap();
    let mut target = Target {
        model: &mut w.model,
        body: BodyId::Root,
        undo: &mut w.undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &[(v(5.0, 0.0, 0.0), v(6.0, 0.0, 0.0))], "Line").unwrap();
    let edge = w.model.root().geometry().edges().next().unwrap().0;
    assert!(grips(&w.model, &[]).is_empty());
    assert!(grips(&w.model, &[Entity::Edge(edge)]).is_empty());
    assert!(grips(&w.model, &[Entity::Instance(w.part), Entity::Edge(edge)]).is_empty());
    assert!(
        grips(
            &w.model,
            &[Entity::Instance(w.part), Entity::Instance(other)]
        )
        .is_empty()
    );
}

#[test]
fn a_freeform_board_offers_no_ends() {
    let mut w = World::board();
    let definition = w.model.root().instance(w.part).unwrap().definition;
    w.model
        .turn_freeform(definition, &mut ModelEdit::new())
        .unwrap();
    assert!(w.grips().is_empty());
}

// -- dragging -----------------------------------------------------------------------------

#[test]
fn nothing_is_dragged_at_first() {
    let mut w = World::board();
    assert!(w.tool.drag().is_none());
    assert!(w.tool.last(&w.undo).is_none());
    w.move_to(v(2.0, 0.0, 0.0));
    assert!(w.tool.drag().is_none());
    assert_eq!(w.click(v(2.0, 0.0, 0.0)), Ok(()));
    assert_eq!(w.undo.undo_count(), 0);
}

#[test]
fn the_dragged_end_follows_the_cursor_along_the_part_only() {
    let mut w = World::board();
    w.grab(DVec3::X);
    assert_eq!(w.change(), 0.0);
    near_point(w.tool.drag().unwrap().end(), v(1.0, W / 2.0, T / 2.0));
    w.move_to(v(1.4, 7.0, -3.0));
    near(w.change(), 0.4);
    near_point(w.tool.drag().unwrap().end(), v(1.4, W / 2.0, T / 2.0));
    w.move_to(v(0.7, 0.0, 0.0));
    near(w.change(), -0.3);
    assert_eq!(w.undo.undo_count(), 0);
    near(w.length(), 1.0);
}

#[test]
fn a_click_sets_the_stored_length_and_the_other_end_stays() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.click(v(1.4, 0.0, 0.0)).unwrap();
    near(w.length(), 1.4);
    let (lo, hi) = w.span(DVec3::X);
    near(lo, 0.0);
    near(hi, 1.4);
    assert!(w.tool.drag().is_none());
    assert_eq!(w.undo.undo_label(), Some(LABEL));
    assert_eq!((w.undo.undo_count(), LABEL), (1, "Resize"));
    w.undo.undo(&mut w.model).unwrap();
    near(w.length(), 1.0);
}

#[test]
fn the_end_at_zero_can_be_dragged_too() {
    let mut w = World::board();
    w.grab(-DVec3::X);
    w.click(v(-0.25, 0.0, 0.0)).unwrap();
    near(w.length(), 1.25);
    let (lo, hi) = w.span(DVec3::X);
    near(lo, -0.25);
    near(hi, 1.0);
}

#[test]
fn a_panels_width_is_dragged_by_its_sides() {
    let mut w = World::panel();
    w.grab(DVec3::Y);
    w.click(v(0.0, 0.8, 0.0)).unwrap();
    near(w.width(), 0.8);
    near(w.length(), 2.0);
    let (lo, hi) = w.span(DVec3::Y);
    near(lo, 0.0);
    near(hi, 0.8);
}

#[test]
fn about_the_centre_both_ends_move_and_the_change_is_the_total() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.tool.move_to(v(1.2, 0.0, 0.0), true, &w.model);
    near(w.change(), 0.4);
    near_point(w.tool.drag().unwrap().end(), v(1.2, W / 2.0, T / 2.0));
    // Ctrl may be let go and pressed again on the way.
    w.move_to(v(1.2, 0.0, 0.0));
    near(w.change(), 0.2);
    w.click_how(v(1.3, 0.0, 0.0), true).unwrap();
    near(w.length(), 1.6);
    let (lo, hi) = w.span(DVec3::X);
    near(lo, -0.3);
    near(hi, 1.3);
}

#[test]
fn a_click_without_a_change_goes_on_dragging() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.click(v(1.0, 0.3, 0.0)).unwrap();
    w.click(v(1.0 + LINEAR_TOL / 2.0, 0.0, 0.0)).unwrap();
    assert!(w.tool.drag().is_some());
    assert_eq!(w.undo.undo_count(), 0);
}

#[test]
fn a_panel_stops_growing_at_its_sheet() {
    let mut w = World::panel();
    w.grab(DVec3::X);
    w.move_to(v(2.3, 0.0, 0.0));
    w.move_to(v(2.5, 0.0, 0.0));
    near(w.change(), 0.3);
    assert_eq!(w.click(v(2.5, 0.0, 0.0)), Err(ResizeError::TooLong));
    near(w.change(), 0.3);
    assert_eq!(w.undo.undo_count(), 0);
    near(w.length(), 2.0);
    w.click(v(2.4, 0.0, 0.0)).unwrap();
    near(w.length(), 2.4);
}

#[test]
fn an_end_cant_be_dragged_past_the_other() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.move_to(v(0.2, 0.0, 0.0));
    w.move_to(v(-0.5, 0.0, 0.0));
    near(w.change(), -0.8);
    assert_eq!(w.click(v(-0.5, 0.0, 0.0)), Err(ResizeError::TooShort));
    assert_eq!(w.click(v(0.0, 0.0, 0.0)), Err(ResizeError::TooShort));
    near(w.change(), -0.8);
    near(w.length(), 1.0);
}

#[test]
fn points_that_are_not_finite_change_nothing() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.move_to(v(1.2, 0.0, 0.0));
    w.move_to(v(f64::NAN, 0.0, 0.0));
    w.move_to(v(f64::INFINITY, 0.0, 0.0));
    near(w.change(), 0.2);
    assert_eq!(w.click(v(f64::NAN, 0.0, 0.0)), Err(ResizeError::NotFinite));
    near(w.change(), 0.2);
}

#[test]
fn escape_drops_the_drag() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.move_to(v(1.2, 0.0, 0.0));
    w.tool.cancel();
    assert!(w.tool.drag().is_none());
    assert_eq!(w.typed("1"), Err(ResizeError::NotStarted));
    near(w.length(), 1.0);
}

#[test]
fn a_part_stretched_by_hand_changes_from_its_real_size() {
    let mut w = World::place(
        |b, _| BoardParams::new(b, 1.0).into(),
        DMat4::from_scale(v(2.0, 1.0, 1.0)),
    );
    w.grab(DVec3::X);
    w.click(v(2.5, 0.0, 0.0)).unwrap();
    near(w.length(), 2.5);
    near(w.span(DVec3::X).1, 2.5);
}

// -- typing -------------------------------------------------------------------------------

#[test]
fn a_typed_amount_is_added_when_dragging_longer() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.move_to(v(1.4, 0.0, 0.0));
    w.typed("1.5").unwrap();
    near(w.length(), 1.0 + 1.5 * INCH);
    near(w.span(DVec3::X).0, 0.0);
    assert!(w.tool.drag().is_none());
    assert_eq!(w.undo.undo_count(), 1);
}

#[test]
fn a_typed_amount_is_taken_off_when_dragging_shorter() {
    let mut w = World::board();
    w.grab(-DVec3::X);
    w.move_to(v(0.2, 0.0, 0.0));
    w.typed("1 1/2\"").unwrap();
    near(w.length(), 1.0 - 1.5 * INCH);
    near(w.span(DVec3::X).1, 1.0);
}

#[test]
fn a_minus_sign_goes_the_other_way() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.move_to(v(1.4, 0.0, 0.0));
    w.typed("-10mm").unwrap();
    near(w.length(), 0.99);
    let mut w = World::board();
    w.grab(DVec3::X);
    w.move_to(v(0.9, 0.0, 0.0));
    w.typed("-10mm").unwrap();
    near(w.length(), 1.01);
}

#[test]
fn before_the_cursor_moves_a_typed_amount_is_added() {
    let mut w = World::board();
    w.grab(-DVec3::X);
    w.typed("10mm").unwrap();
    near(w.length(), 1.01);
}

#[test]
fn a_cursor_past_the_limit_still_gives_the_direction() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.move_to(v(-3.0, 0.0, 0.0));
    assert_eq!(w.change(), 0.0);
    w.typed("10mm").unwrap();
    near(w.length(), 0.99);
}

#[test]
fn a_typed_amount_about_the_centre_is_the_total() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.tool.move_to(v(1.4, 0.0, 0.0), true, &w.model);
    w.typed("20mm").unwrap();
    near(w.length(), 1.02);
    let (lo, hi) = w.span(DVec3::X);
    near(lo, -0.01);
    near(hi, 1.01);
}

#[test]
fn a_typed_amount_that_is_refused_goes_on_dragging() {
    let mut w = World::panel();
    w.grab(DVec3::Y);
    w.move_to(v(0.0, 1.1, 0.0));
    assert_eq!(w.typed("1m"), Err(ResizeError::TooLong));
    assert_eq!(w.typed("-1m"), Err(ResizeError::TooShort));
    assert_eq!(w.typed("abc"), Err(ResizeError::Parse(ParseError::Invalid)));
    assert_eq!(w.typed("0"), Ok(()));
    near(w.change(), 0.1);
    assert_eq!(w.undo.undo_count(), 0);
    w.typed("200mm").unwrap();
    near(w.width(), 1.2);
}

#[test]
fn typing_right_after_changes_the_last_amount() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.click(v(0.8, 0.0, 0.0)).unwrap();
    near(w.tool.last(&w.undo).unwrap().change, -0.2);
    w.typed("100mm").unwrap();
    near(w.length(), 0.9);
    assert_eq!(w.undo.undo_count(), 1);
    // A minus sign turns it round, and then that is the direction.
    w.typed("-50mm").unwrap();
    near(w.length(), 1.05);
    near(w.tool.last(&w.undo).unwrap().change, 0.05);
    w.typed("70mm").unwrap();
    near(w.length(), 1.07);
    near(w.span(DVec3::X).0, 0.0);
    assert_eq!(w.undo.undo_count(), 1);
    w.undo.undo(&mut w.model).unwrap();
    near(w.length(), 1.0);
}

#[test]
fn a_refused_amount_right_after_keeps_the_last_one() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.click_how(v(0.9, 0.0, 0.0), true).unwrap();
    assert_eq!(w.typed("2m"), Err(ResizeError::TooShort));
    assert_eq!(w.typed("x"), Err(ResizeError::Parse(ParseError::Invalid)));
    assert_eq!(w.typed("0"), Ok(()));
    near(w.length(), 0.8);
    assert_eq!((w.undo.undo_count(), w.undo.redo_count()), (1, 0));
    // Still about the centre.
    w.typed("100mm").unwrap();
    near(w.length(), 0.9);
    near(w.span(DVec3::X).0, 0.05);
}

#[test]
fn only_the_newest_step_can_be_retyped() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.click(v(1.2, 0.0, 0.0)).unwrap();
    w.undo.undo(&mut w.model).unwrap();
    assert!(w.tool.last(&w.undo).is_none());
    assert_eq!(w.typed("1"), Err(ResizeError::NotStarted));
    // Another step in its place, so the count is the same again.
    let mut target = Target {
        model: &mut w.model,
        body: BodyId::Root,
        undo: &mut w.undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &[(v(5.0, 0.0, 0.0), v(6.0, 0.0, 0.0))], "Line").unwrap();
    assert_eq!(w.undo.undo_count(), 1);
    assert!(w.tool.last(&w.undo).is_none());
    assert_eq!(w.typed("1"), Err(ResizeError::NotStarted));
    assert_eq!(w.undo.undo_label(), Some("Line"));
}

#[test]
fn grabbing_again_forgets_the_last_resize() {
    let mut w = World::board();
    w.grab(DVec3::X);
    w.click(v(1.2, 0.0, 0.0)).unwrap();
    w.grab(DVec3::X);
    assert!(w.tool.last(&w.undo).is_none());
    w.tool.cancel();
    assert_eq!(w.typed("1"), Err(ResizeError::NotStarted));
    near(w.length(), 1.2);
}

// -- the preview --------------------------------------------------------------------------

/// Drag by `change` and check that the preview is what the click then makes.
#[track_caller]
fn preview_is_the_result(w: &mut World, out: DVec3, change: f64) {
    w.grab(out);
    let to = w.tool.drag().unwrap().grip.center + out * change;
    w.move_to(to);
    let preview = w.tool.drag().unwrap().preview(&w.model);
    w.click(to).unwrap();
    same_lines(&preview, &instance_segments(&w.model, BodyId::Root, w.part));
}

#[test]
fn the_preview_is_the_resized_board() {
    let mut w = World::board();
    preview_is_the_result(&mut w, DVec3::X, 0.3);
}

#[test]
fn the_preview_keeps_the_end_cuts() {
    let mut w = World::place(
        |b, _| {
            let mut p = BoardParams::new(b, 1.0);
            p.ends = [EndCut::new(45.0, 0.0), EndCut::new(-30.0, 15.0)];
            p.into()
        },
        DMat4::from_translation(v(1.0, 2.0, 3.0)) * DMat4::from_rotation_y(-0.5),
    );
    let out = DMat4::from_rotation_y(-0.5).transform_vector3(DVec3::X);
    preview_is_the_result(&mut w, out, -0.3);
}

#[test]
fn the_preview_draws_a_trim_profile() {
    let mut w = World::board();
    let mut item = StockItem::board("Cove", 0.02, 0.05);
    item.profile = Some(vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.05, 0.0),
        DVec2::new(0.05, 0.01),
        DVec2::new(0.02, 0.02),
        DVec2::new(0.0, 0.02),
    ]);
    let cove = w.model.add_stock_item(item, &mut ModelEdit::new()).unwrap();
    w.part = w
        .model
        .add_board(
            BodyId::Root,
            &BoardParams::new(cove, 1.0).into(),
            DMat4::IDENTITY,
            &mut ModelEdit::new(),
        )
        .unwrap();
    preview_is_the_result(&mut w, DVec3::X, 0.5);
}

#[test]
fn a_resize_the_part_refuses_has_no_preview() {
    let w = World::board();
    let resize = Resize {
        grip: w.grips().remove(0),
        about_center: false,
        change: -1.0,
    };
    assert!(resize.preview(&w.model).is_empty());
}

#[test]
fn the_outline_has_every_edge_once() {
    let w = World::panel();
    let lines = outline(&w.model, w.params(), DMat4::IDENTITY);
    assert_eq!(lines.len(), 12);
    same_lines(&lines, &instance_segments(&w.model, BodyId::Root, w.part));
}

// -- any placement ------------------------------------------------------------------------

proptest! {
    #[test]
    fn the_dragged_end_ends_up_at_the_cursor(
        side in 0usize..4,
        turn in (-3.0f64..3.0, -1.5f64..1.5, -3.0f64..3.0),
        at in (-5.0f64..5.0, -5.0f64..5.0, -5.0f64..5.0),
        change in prop_oneof![-0.4f64..-0.001, 0.001f64..0.09],
        off in (-2.0f64..2.0, -2.0f64..2.0),
        about_center in any::<bool>(),
    ) {
        let place = DMat4::from_translation(v(at.0, at.1, at.2))
            * DMat4::from_euler(glam::EulerRot::ZYX, turn.0, turn.1, turn.2);
        let mut w = World::place(|_, s| PanelParams::new(s, 2.0, 1.0).into(), place);
        let grip = w.grips().remove(side);
        let (out, center) = (grip.out, grip.center);
        let old = w.model.part_size(w.part).unwrap();
        let other = -w.span(-out).1;
        w.tool.grab(grip);
        let aside = out.any_orthonormal_pair();
        let to = center + out * change + aside.0 * off.0 + aside.1 * off.1;
        prop_assert!(w.click_how(to, about_center).is_ok());
        let total = if about_center { 2.0 * change } else { change };
        let mut want = old;
        want[side / 2] += total;
        let new = w.model.part_size(w.part).unwrap();
        prop_assert!((new - want).length() < 1e-9, "{new} instead of {want}");
        let far = w.span(out).1;
        prop_assert!((far - (center.dot(out) + change)).abs() < 1e-9);
        let stays = if about_center { other - change } else { other };
        prop_assert!((-w.span(-out).1 - stays).abs() < 1e-9);
        w.undo.undo(&mut w.model).unwrap();
        prop_assert!((w.model.part_size(w.part).unwrap() - old).length() < 1e-12);
    }
}
