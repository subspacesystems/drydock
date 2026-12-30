// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m20-dialog-fit-tall: what one pass of a dialog window asks for, and where a dialog that
//! changes size goes.

use drydock::dialog::{DialogFit, MOVE_SLACK, centered_position, pass_fit, refit_position};
use eframe::egui::{Rect, pos2, vec2};

fn fit(height: f32, scroll: bool) -> Option<DialogFit> {
    Some(DialogFit { height, scroll })
}

#[test]
fn a_pass_that_drew_nothing_asks_for_nothing() {
    for scrolling in [false, true] {
        assert_eq!(pass_fit(None, scrolling, Some(800.0)), None);
        assert_eq!(pass_fit(None, scrolling, None), None);
    }
}

#[test]
fn content_that_fits_gives_its_own_height() {
    assert_eq!(pass_fit(Some(300.0), false, Some(800.0)), fit(300.0, false));
    assert_eq!(pass_fit(Some(300.0), false, None), fit(300.0, false));
}

#[test]
fn content_taller_than_the_screen_starts_scrolling_at_the_full_height() {
    assert_eq!(pass_fit(Some(2000.0), false, Some(800.0)), fit(720.0, true));
}

#[test]
fn a_scrolling_dialog_has_the_full_height_whatever_it_measured() {
    for measured in [0.0, 16.0, 110.0, 720.0, 2000.0] {
        assert_eq!(
            pass_fit(Some(measured), true, Some(800.0)),
            fit(720.0, true)
        );
    }
}

#[test]
fn a_scrolling_dialog_on_an_unknown_screen_keeps_its_measurement() {
    assert_eq!(pass_fit(Some(500.0), true, None), fit(500.0, true));
}

fn root() -> Option<Rect> {
    Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)))
}

#[test]
fn an_unmoved_dialog_is_centred_again_for_its_new_size() {
    let placed = pos2(320.0, 160.0);
    let size = vec2(640.0, 720.0);
    let want = centered_position(root().unwrap(), size);
    assert_eq!(want, pos2(320.0, 40.0));
    assert_eq!(
        refit_position(root(), placed, Some(placed), size),
        Some(want)
    );
    // A title bar's worth of difference is not a move.
    let shifted = placed + vec2(0.0, MOVE_SLACK - 1.0);
    assert_eq!(
        refit_position(root(), placed, Some(shifted), size),
        Some(want)
    );
    // A platform that does not say where the window is.
    assert_eq!(refit_position(root(), placed, None, size), Some(want));
}

#[test]
fn a_moved_dialog_stays_where_the_user_put_it() {
    let placed = pos2(320.0, 160.0);
    for moved in [
        vec2(MOVE_SLACK + 1.0, 0.0),
        vec2(0.0, -(MOVE_SLACK + 1.0)),
        vec2(-290.0, -140.0),
    ] {
        assert_eq!(
            refit_position(root(), placed, Some(placed + moved), vec2(640.0, 720.0)),
            None
        );
    }
}

#[test]
fn an_unknown_main_window_leaves_the_dialog_alone() {
    let placed = pos2(320.0, 160.0);
    assert_eq!(
        refit_position(None, placed, Some(placed), vec2(640.0, 720.0)),
        None
    );
}
