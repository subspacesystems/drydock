// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-cutlist-width: `fit_width`, the width counterpart of `fit_height`.

use drydock::dialog::{SCREEN_MARGIN, fit_width};

#[test]
fn narrow_content_keeps_the_default_width() {
    assert_eq!(fit_width(400.0, 640.0, Some(1920.0)), 640.0);
}

#[test]
fn wide_content_widens_the_window() {
    assert_eq!(fit_width(900.0, 640.0, Some(1920.0)), 900.0);
}

#[test]
fn content_wider_than_the_screen_is_capped_at_the_screen_less_the_margin() {
    assert_eq!(
        fit_width(5000.0, 640.0, Some(1920.0)),
        1920.0 - SCREEN_MARGIN
    );
}

#[test]
fn content_exactly_at_the_limit_is_not_capped() {
    assert_eq!(
        fit_width(1920.0 - SCREEN_MARGIN, 640.0, Some(1920.0)),
        1920.0 - SCREEN_MARGIN
    );
}

#[test]
fn a_small_screen_caps_even_the_default_width() {
    assert_eq!(fit_width(300.0, 640.0, Some(600.0)), 600.0 - SCREEN_MARGIN);
}

#[test]
fn unknown_or_unusable_monitor_widths_do_not_cap() {
    assert_eq!(fit_width(3000.0, 640.0, None), 3000.0);
    assert_eq!(fit_width(3000.0, 640.0, Some(SCREEN_MARGIN)), 3000.0);
    assert_eq!(fit_width(3000.0, 640.0, Some(0.0)), 3000.0);
}

#[test]
fn negative_content_gives_the_default_width() {
    assert_eq!(fit_width(-5.0, 640.0, Some(1920.0)), 640.0);
}
