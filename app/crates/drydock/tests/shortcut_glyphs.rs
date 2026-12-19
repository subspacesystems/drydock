// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `docs/specs/m15-shortcut-glyphs.md`: ⌘ ⇧ ⌥ come with
//! `look::font_definitions()` itself, so no caller can miss them.

use drydock::look;
use drydock::screenshots::{SHOTS, shot_ui};
use eframe::egui::{self, FontFamily, FontId};
use egui_kittest::Harness;

const SYMBOLS: [char; 3] = ['\u{2318}', '\u{21E7}', '\u{2325}'];

fn families() -> [FontFamily; 4] {
    [
        FontFamily::Proportional,
        FontFamily::Monospace,
        look::medium(),
        look::mono_medium(),
    ]
}

#[test]
fn font_definitions_alone_carry_the_symbols() {
    let ctx = egui::Context::default();
    ctx.set_fonts(look::font_definitions());
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
    }
    for family in families() {
        let id = FontId::new(14.0, family.clone());
        let ok = ctx.fonts_mut(|f| f.has_glyphs(&id, "⌘⇧⌥"));
        assert!(ok, "{family:?} lacks ⌘ ⇧ or ⌥");
    }
}

/// The font atlas (texture 0), rebuilt from the deltas of every frame.
struct Atlas {
    size: [usize; 2],
    pixels: Vec<egui::Color32>,
}

impl Atlas {
    fn apply(&mut self, delta: &egui::TexturesDelta) {
        for (id, deltas) in &delta.set {
            if *id != egui::TextureId::Managed(0) {
                continue;
            }
            for d in deltas {
                let egui::ImageData::Color(img) = &d.image;
                match d.pos {
                    None => {
                        self.size = img.size;
                        self.pixels = img.pixels.clone();
                    }
                    Some([x, y]) => {
                        for row in 0..img.size[1] {
                            for col in 0..img.size[0] {
                                self.pixels[(y + row) * self.size[0] + x + col] =
                                    img.pixels[row * img.size[0] + col];
                            }
                        }
                    }
                }
            }
        }
    }

    fn lit(&self, min: [u16; 2], max: [u16; 2]) -> usize {
        let mut n = 0;
        for y in min[1] as usize..max[1] as usize {
            for x in min[0] as usize..max[0] as usize {
                if self.pixels[y * self.size[0] + x].a() > 0 {
                    n += 1;
                }
            }
        }
        n
    }
}

#[test]
fn each_symbol_is_drawn_with_pixels() {
    let ctx = egui::Context::default();
    ctx.set_fonts(look::font_definitions());
    let mut atlas = Atlas {
        size: [0, 0],
        pixels: Vec::new(),
    };
    let mut rects = Vec::new();
    for family in families() {
        let mut found = Vec::new();
        for _ in 0..2 {
            found.clear();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                for c in SYMBOLS {
                    let galley = ui.painter().layout_no_wrap(
                        c.to_string(),
                        FontId::new(28.0, family.clone()),
                        egui::Color32::WHITE,
                    );
                    let glyph = &galley.rows[0].glyphs[0];
                    assert_eq!(glyph.chr, c);
                    assert!(glyph.advance_width > 0.0, "{c} in {family:?}: no advance");
                    found.push((glyph.uv_rect.min, glyph.uv_rect.max));
                }
            });
            atlas.apply(&output.textures_delta);
            output.textures_delta.clear();
        }
        for (c, uv) in SYMBOLS.iter().zip(&found) {
            assert!(
                uv.1[0] > uv.0[0] && uv.1[1] > uv.0[1],
                "{c} in {family:?} has an empty atlas rectangle"
            );
            assert!(
                atlas.lit(uv.0, uv.1) > 10,
                "{c} in {family:?} draws (almost) nothing"
            );
        }
        rects.push(found);
    }
    for found in &rects {
        let sizes: Vec<_> = found
            .iter()
            .map(|uv| (uv.1[0] - uv.0[0], uv.1[1] - uv.0[1]))
            .collect();
        assert!(
            sizes[0] != sizes[1] && sizes[1] != sizes[2] && sizes[0] != sizes[2],
            "the three symbols look alike: {sizes:?}"
        );
    }
}

#[test]
fn the_screenshot_harness_installs_the_symbols() {
    let shot = SHOTS
        .iter()
        .find(|s| s.name.ends_with("about"))
        .expect("an about shot");
    let mut h = Harness::builder()
        .with_size(egui::vec2(shot.size.0 as f32, shot.size.1 as f32))
        .build_ui(|ui| shot_ui(shot, ui));
    h.run();
    h.run();
    for family in families() {
        let id = FontId::new(14.0, family.clone());
        let ok = h.ctx.fonts_mut(|f| f.has_glyphs(&id, "⌘⇧⌥"));
        assert!(ok, "the screenshot harness lacks ⌘ ⇧ or ⌥ in {family:?}");
    }
}

#[test]
fn symbol_font_is_bundled_and_documented() {
    assert_eq!(
        &look::SHORTCUT_SYMBOLS[..4],
        &[0, 1, 0, 0],
        "a TrueType file"
    );
    let readme = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/README.md"),
    )
    .unwrap();
    assert!(readme.contains("ShortcutSymbols.ttf"), "README row missing");
    assert!(
        readme.to_lowercase().contains("original"),
        "README should say the font is our own work"
    );
}
