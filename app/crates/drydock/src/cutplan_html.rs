// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The cut layout as one self-contained HTML page to print
//! (`docs/specs/m20-cutplan-export.md`). Skeleton: the constants and signature are part of the
//! spec.

use std::fmt::Write as _;

use drydock_kernel::cutplan::Settings;
use drydock_kernel::units::LengthFormat;

use crate::cutplan_ui::{GroupView, LayoutView, PieceView, field_text};

/// The widest a diagram is printed, in millimetres (a landscape page).
pub const PAGE_WIDTH_MM: f64 = 250.0;
/// The tallest a diagram is printed, in millimetres.
pub const PAGE_HEIGHT_MM: f64 = 150.0;
/// The height of the text in a diagram, in millimetres.
pub const FONT_MM: f64 = 3.0;
/// The least height a board's diagram is drawn: room for one line of a part's name.
pub const MIN_BOARD_HEIGHT_MM: f64 = 5.0;

/// The page for `view`, titled after the model `name`, with the allowances it was laid out with.
pub fn cut_layout_html(
    view: &LayoutView,
    name: &str,
    settings: Settings,
    format: LengthFormat,
) -> String {
    let name = escape(name);
    let mut html = String::new();
    let _ = writeln!(html, "<!DOCTYPE html>");
    let _ = writeln!(html, "<html>");
    let _ = writeln!(html, "<head>");
    let _ = writeln!(html, "<meta charset=\"utf-8\">");
    let _ = writeln!(html, "<title>Cut Layout: {name}</title>");
    let _ = writeln!(
        html,
        "<style>\n\
         @page {{ size: landscape; margin: 10mm; }}\n\
         body {{ color: #000000; background: #ffffff; margin: 0; }}\n\
         section.group + section.group {{ break-before: page; }}\n\
         figure {{ break-inside: avoid; margin: 1em 0; }}\n\
         </style>"
    );
    let _ = writeln!(html, "</head>");
    let _ = writeln!(html, "<body>");
    let _ = writeln!(html, "<h1>Cut Layout: {name}</h1>");
    let kerf = escape(&field_text(settings.kerf, format));
    let trim = escape(&field_text(settings.trim, format));
    let _ = writeln!(html, "<p>Saw kerf: {kerf}</p>");
    let _ = writeln!(html, "<p>Edge trim: {trim}</p>");
    if view.groups.is_empty() && view.unplaced.is_empty() {
        let _ = writeln!(html, "<p>No parts</p>");
    }
    for group in &view.groups {
        write_group(&mut html, group);
    }
    if !view.unplaced.is_empty() {
        let _ = writeln!(html, "<section class=\"unplaced\">");
        let _ = writeln!(html, "<h2>Not placed</h2>");
        let _ = writeln!(html, "<ul>");
        for line in &view.unplaced {
            let _ = writeln!(html, "<li>{}</li>", escape(line));
        }
        let _ = writeln!(html, "</ul>");
        let _ = writeln!(html, "</section>");
    }
    let _ = writeln!(html, "</body>");
    let _ = writeln!(html, "</html>");
    html
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

fn number(value: f64) -> String {
    format!("{value:.3}")
}

fn write_group(html: &mut String, group: &GroupView) {
    let _ = writeln!(html, "<section class=\"group\">");
    let _ = writeln!(html, "<h2>{}</h2>", escape(&group.name));
    for line in &group.buy {
        let _ = writeln!(html, "<p>{}</p>", escape(line));
    }
    let _ = writeln!(html, "<p>{}</p>", escape(&group.waste));
    let longest = group
        .pieces
        .iter()
        .map(|piece| piece.size.x)
        .fold(0.0_f64, f64::max);
    let widest = group
        .pieces
        .iter()
        .map(|piece| piece.size.y)
        .fold(0.0_f64, f64::max);
    let scale = if longest > 0.0 && widest > 0.0 {
        (PAGE_WIDTH_MM / longest).min(PAGE_HEIGHT_MM / widest)
    } else {
        0.0
    };
    for piece in &group.pieces {
        let across =
            if group.board && piece.size.y > 0.0 && piece.size.y * scale < MIN_BOARD_HEIGHT_MM {
                MIN_BOARD_HEIGHT_MM / piece.size.y
            } else {
                scale
            };
        write_figure(html, piece, scale, across);
    }
    let _ = writeln!(html, "</section>");
}

fn write_figure(html: &mut String, piece: &PieceView, scale: f64, across: f64) {
    let width = piece.size.x * scale;
    let height = piece.size.y * across;
    let _ = writeln!(html, "<figure>");
    let _ = writeln!(html, "<figcaption>{}</figcaption>", escape(&piece.title));
    let _ = write!(
        html,
        "<svg width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">",
        number(width),
        number(height),
        number(width),
        number(height)
    );
    let _ = write!(
        html,
        "<rect class=\"stock\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"0.2\"/>",
        number(width),
        number(height)
    );
    for (index, part) in piece.parts.iter().enumerate() {
        let x = part.at.x * scale;
        let y = part.at.y * across;
        let w = part.size.x * scale;
        let h = part.size.y * across;
        let _ = writeln!(html, "<g class=\"part\">");
        let label = escape(&part.label);
        let _ = write!(
            html,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#dce8f5\" stroke=\"#000000\" stroke-width=\"0.2\"><title>{label}</title></rect>",
            number(x),
            number(y),
            number(w),
            number(h)
        );
        if let Some(text) = fitted_text(index + 1, &part.label, w, h) {
            let _ = write!(
                html,
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"#000000\">{}</text>",
                number(x + 0.5),
                number(y + FONT_MM),
                number(FONT_MM),
                escape(&text)
            );
        }
        let _ = writeln!(html, "</g>");
    }
    let _ = write!(html, "</svg>");
    let _ = writeln!(html, "<ol class=\"parts\">");
    for part in &piece.parts {
        let _ = writeln!(html, "<li>{}</li>", escape(&part.label));
    }
    let _ = writeln!(html, "</ol>");
    let _ = writeln!(html, "</figure>");
}

fn fitted_text(number: usize, label: &str, width: f64, height: f64) -> Option<String> {
    if 1.2 * FONT_MM > height {
        return None;
    }
    let name = label.rsplit_once(": ").map_or(label, |(name, _)| name);
    let candidates = [
        format!("{number}: {label}"),
        format!("{number}: {name}"),
        format!("{number}"),
    ];
    candidates.into_iter().find(|text| {
        let chars = text.chars().count() as f64;
        0.6 * FONT_MM * chars + 1.0 <= width
    })
}
