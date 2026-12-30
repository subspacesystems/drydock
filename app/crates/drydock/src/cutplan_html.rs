// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The cut layout as one self-contained HTML page to print
//! (`docs/specs/m20-cutplan-export.md`). Skeleton: the constants and signature are part of the
//! spec.

use drydock_kernel::cutplan::Settings;
use drydock_kernel::units::LengthFormat;

use crate::cutplan_ui::LayoutView;

/// The widest a diagram is printed, in millimetres (a landscape page).
pub const PAGE_WIDTH_MM: f64 = 250.0;
/// The tallest a diagram is printed, in millimetres.
pub const PAGE_HEIGHT_MM: f64 = 150.0;
/// The height of the text in a diagram, in millimetres.
pub const FONT_MM: f64 = 3.0;

/// The page for `view`, titled after the model `name`, with the allowances it was laid out with.
pub fn cut_layout_html(
    view: &LayoutView,
    name: &str,
    settings: Settings,
    format: LengthFormat,
) -> String {
    let _ = (view, name, settings, format);
    String::new()
}
