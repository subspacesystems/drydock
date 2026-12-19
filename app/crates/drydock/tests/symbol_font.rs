// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `docs/specs/m15-symbol-font.md`: ShortcutSymbols.ttf has correct
//! outlines for ⌘ ⇧ ⌥, they draw inside the text row, and the screenshot harness shows Mac
//! labels.

use drydock::look::{self, Os};
use drydock::screenshots::{SHOTS, apply_mac_style, shot_ui};
use drydock::shortcuts;
use eframe::egui::{self, FontFamily, FontId, Rect, vec2};
use egui_kittest::Harness;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{FontRef, LocationRef, Size};
use skrifa::{GlyphId, MetadataProvider};

const SYMBOLS: [char; 3] = ['\u{2318}', '\u{21E7}', '\u{2325}'];

#[derive(Default)]
struct Recorder {
    points: Vec<(f32, f32)>,
    contours: usize,
}

impl OutlinePen for Recorder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours += 1;
        self.points.push((x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.points.push((x, y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.points.push((cx, cy));
        self.points.push((x, y));
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.points.push((ax, ay));
        self.points.push((bx, by));
        self.points.push((x, y));
    }
    fn close(&mut self) {}
}

fn units_per_em(font: &FontRef) -> f32 {
    font.metrics(Size::unscaled(), LocationRef::default())
        .units_per_em as f32
}

#[test]
fn every_symbol_has_sane_outlines() {
    let font = FontRef::new(look::SHORTCUT_SYMBOLS).expect("parses");
    assert_eq!(units_per_em(&font), 1000.0);
    let charmap = font.charmap();
    let glyph_metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let outlines = font.outline_glyphs();
    for c in SYMBOLS {
        let gid = charmap
            .map(c)
            .unwrap_or_else(|| panic!("{c} is not in the cmap"));
        assert_ne!(gid, GlyphId::new(0), "{c} maps to .notdef");
        let advance = glyph_metrics.advance_width(gid).expect("advance");
        assert!(
            (500.0..=1000.0).contains(&advance),
            "{c}: advance {advance} outside 500..=1000"
        );
        let glyph = outlines
            .get(gid)
            .unwrap_or_else(|| panic!("{c} has no outline"));
        let mut pen = Recorder::default();
        glyph
            .draw(
                DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                &mut pen,
            )
            .unwrap_or_else(|e| panic!("{c}: {e:?}"));
        assert!(pen.contours >= 1, "{c}: no contours");
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in &pen.points {
            assert!(
                (0.0..=advance).contains(&x) && (-200.0..=800.0).contains(&y),
                "{c}: point ({x}, {y}) outside x 0..={advance}, y -200..=800"
            );
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        assert!(
            x1 - x0 > 300.0 && y1 - y0 > 300.0,
            "{c}: bounding box {}x{} is too small",
            x1 - x0,
            y1 - y0
        );
        assert!(
            y1 <= 760.0 && y0 >= -20.0,
            "{c}: ink spans y {y0}..{y1}; keep it about 0..720 so it sits with the letters"
        );
    }
}

#[test]
fn symbols_draw_inside_their_text_row() {
    let ctx = egui::Context::default();
    ctx.set_fonts(look::font_definitions());
    for family in [FontFamily::Proportional, look::medium()] {
        let mut checked = 0;
        for _ in 0..3 {
            checked = 0;
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                let galley = ui.painter().layout_no_wrap(
                    "Save ⇧⌘S ⌥X".to_owned(),
                    FontId::new(14.0, family.clone()),
                    egui::Color32::WHITE,
                );
                assert_eq!(galley.rows.len(), 1);
                let row = &galley.rows[0];
                let row_rect = row.rect();
                for glyph in &row.glyphs {
                    if !SYMBOLS.contains(&glyph.chr) {
                        continue;
                    }
                    // The drawn rectangle of a glyph: its baseline position plus the offset and
                    // size of its atlas image, in the galley's coordinates.
                    let min = row.pos + glyph.pos.to_vec2() + glyph.uv_rect.offset;
                    let drawn = Rect::from_min_size(min, glyph.uv_rect.size);
                    let slack = 1.0;
                    assert!(
                        drawn.min.y >= row_rect.min.y - slack
                            && drawn.max.y <= row_rect.max.y + slack,
                        "{} in {family:?}: drawn {drawn:?} leaves the row {row_rect:?}",
                        glyph.chr
                    );
                    assert!(
                        drawn.height() >= row_rect.height() * 0.5,
                        "{} in {family:?}: ink {} high in a row {} high",
                        glyph.chr,
                        drawn.height(),
                        row_rect.height()
                    );
                    assert!(
                        drawn.width() > 3.0 && drawn.width() <= glyph.advance_width + 2.0,
                        "{} in {family:?}: drawn width {}, advance {}",
                        glyph.chr,
                        drawn.width(),
                        glyph.advance_width
                    );
                    checked += 1;
                }
            });
        }
        assert_eq!(checked, 4, "four symbols in the sample text ({family:?})");
    }
}

#[test]
fn readme_hash_matches_the_font() {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(look::SHORTCUT_SYMBOLS);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let readme = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/README.md"),
    )
    .unwrap();
    let row = readme
        .lines()
        .find(|l| l.contains("ShortcutSymbols.ttf"))
        .expect("README row");
    assert!(
        row.contains(&hex),
        "README row for ShortcutSymbols.ttf must name sha256 {hex}"
    );
    assert!(
        row.contains("make_shortcut_symbols.py"),
        "README row must name the generator"
    );
}

#[test]
fn the_generator_is_committed_next_to_the_font() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let script = std::fs::read_to_string(dir.join("make_shortcut_symbols.py")).expect("script");
    assert!(script.contains("SPDX-License-Identifier: GPL-3.0-or-later"));
    assert!(script.contains("Subspace Systems"));
    assert!(!script.contains("fontTools"), "stdlib only");
}

#[test]
fn the_screenshot_style_is_mac() {
    let ctx = egui::Context::default();
    apply_mac_style(&ctx);
    assert_eq!(shortcuts::os(&ctx), Os::Mac);

    let shot = SHOTS
        .iter()
        .find(|s| s.name.ends_with("file-menu"))
        .expect("a file-menu shot");
    let mut h = Harness::builder()
        .with_size(vec2(shot.size.0 as f32, shot.size.1 as f32))
        .build_ui(|ui| shot_ui(shot, ui));
    h.run();
    assert_eq!(shortcuts::os(&h.ctx), Os::Mac, "shot_ui sets Mac style");
}
