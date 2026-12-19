// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The screenshot set the macOS CI job uploads (`docs/specs/m15-mac-screenshots.md`): what each
//! picture shows, how it is drawn into an `egui::Ui`, and the index page that lists them.
//! The example `mac_shots` renders these with egui_kittest's wgpu renderer and writes the PNGs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;

use drydock_dae::{FlatScene, kernel_scene};
use drydock_kernel::board::{BoardParams, EndCut, PanelParams, PartParams};
use drydock_kernel::cutlist::Scope;
use drydock_kernel::model::{BodyId, InstanceId, Material, MaterialId, Model, ModelEdit};
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::{StockId, StockItem};
use drydock_kernel::units::{LengthFormat, Unit};
use drydock_render::{Style, render_headless};
use drydock_view::{Camera, Projection};
use eframe::egui::{self, Color32, ColorImage, Image, Rect, pos2, vec2};
use glam::{DMat4, DVec3};

use crate::chrome;
use crate::chrome::MenuState;
use crate::cutlist_ui::{CutListTable, cut_list_table, cut_list_ui};
use crate::dock::{self, PanelId};
use crate::entity_info::{EntityInfoPanel, entity_info_panel};
use crate::input::Tool;
use crate::look::{self, Theme};
use crate::materials_panel::{MaterialsPanel, materials_panel};
use crate::print_setup::{PrintSettings, PrintSetupTexts, PrintSetupView, print_setup_ui};
use crate::stock_ui::{StockDialog, stock_ui};
use crate::toolbars::{self, Edge, ToolbarLayout};

/// One screenshot: a file `NAME.png` of a window or dialog at a fixed size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    /// File stem: `NN-kebab-name`, two digits first so the files sort in this order.
    pub name: &'static str,
    /// What the picture shows, one line, for the index page.
    pub title: &'static str,
    /// Width and height in points; the PNG is rendered at 2 pixels per point (Retina).
    pub size: (u32, u32),
    /// Accessible labels clicked in order (menu titles, items) before the picture is taken.
    pub click: &'static [&'static str],
}

/// The set, in file order.
pub const SHOTS: &[Shot] = &[
    Shot {
        name: "01-main-window",
        title: "Main window with the sample model",
        size: (1280, 800),
        click: &[],
    },
    Shot {
        name: "02-file-menu",
        title: "File menu open",
        size: (1280, 800),
        click: &["File"],
    },
    Shot {
        name: "03-edit-menu",
        title: "Edit menu open",
        size: (1280, 800),
        click: &["Edit"],
    },
    Shot {
        name: "04-materials",
        title: "Materials panel",
        size: (420, 640),
        click: &[],
    },
    Shot {
        name: "05-entity-info",
        title: "Entity Info of a board",
        size: (360, 560),
        click: &[],
    },
    Shot {
        name: "06-cut-list",
        title: "Cut List dialog",
        size: (660, 500),
        click: &[],
    },
    Shot {
        name: "07-stock",
        title: "Stock dialog",
        size: (560, 440),
        click: &[],
    },
    Shot {
        name: "08-print-setup",
        title: "Print Setup dialog",
        size: (520, 520),
        click: &[],
    },
    Shot {
        name: "09-about",
        title: "About Drydock",
        size: (480, 420),
        click: &[],
    },
];

/// Draws the shot's contents into `ui` (which fills the shot's size): the window chrome and a
/// sample model for the main window, or the dialog's own `*_ui` function with sample data.
/// Deterministic: no clock, no files, no network.
pub fn shot_ui(shot: &Shot, ui: &mut eframe::egui::Ui) {
    install_look(ui);
    let background = ui.visuals().panel_fill;
    ui.painter().rect_filled(ui.max_rect(), 0.0, background);
    match shot.name {
        "01-main-window" | "02-file-menu" | "03-edit-menu" => draw_main_window(ui),
        "04-materials" => SAMPLE.with(|sample| {
            let mut panel = MaterialsPanel::default();
            let _ = materials_panel(ui, &mut panel, &sample.model, Some(sample.oak));
        }),
        "05-entity-info" => SAMPLE.with(|sample| {
            let mut panel = EntityInfoPanel::default();
            let selection = [Entity::Instance(sample.board)];
            let _ = entity_info_panel(ui, &mut panel, &sample.model, BodyId::Root, &selection);
        }),
        "06-cut-list" => SAMPLE.with(|sample| {
            let mut selection_only = false;
            let _ = cut_list_ui(ui, &mut selection_only, true, &sample.cut_list);
        }),
        "07-stock" => SAMPLE.with(|sample| {
            let mut dialog = StockDialog {
                open: true,
                selected: Some(sample.oak_stock),
                form: None,
            };
            let _ = stock_ui(ui, &mut dialog, &sample.model);
        }),
        "08-print-setup" => {
            let settings = PrintSettings::default();
            let mut texts = PrintSetupTexts::for_view(&settings.bed, settings.overhang_degrees);
            let view = PrintSetupView {
                bed: settings.bed,
                show_bed: settings.show_bed,
                overhang_degrees: settings.overhang_degrees,
                can_drop: false,
                report: None,
            };
            let _ = print_setup_ui(ui, &mut texts, &view);
        }
        "09-about" => draw_about(ui),
        _ => {}
    }
}

/// The `index.md` placed next to the PNGs and used as the job summary: a heading, then one line
/// `- NAME.png: TITLE` per shot in `SHOTS` order (see `tests/mac_screenshots.rs`).
pub fn index_markdown() -> String {
    let mut text = String::from("# Drydock screenshots\n\n");
    for shot in SHOTS {
        text.push_str(&format!("- {}.png: {}\n", shot.name, shot.title));
    }
    text
}

/// Makes `ctx` show Mac shortcut labels (⌘N, ⇧⌘S) whatever OS the screenshots are drawn on, so
/// the Linux example and the macOS job show the same text. `install_look` calls it.
/// Skeleton: the worker fills this in (docs/specs/m15-symbol-font.md).
pub fn apply_mac_style(ctx: &egui::Context) {
    let _ = ctx;
}

fn install_look(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    crate::icons::install(&ctx);
    chrome::install_lockups(&ctx);
    let fonts_ready = ctx.fonts(|fonts| fonts.families().contains(&look::medium()));
    if !fonts_ready {
        ctx.set_fonts(look::font_definitions());
        return;
    }
    let installed = egui::Id::new("drydock-screenshots-look");
    if !ctx.data(|data| data.get_temp::<bool>(installed).unwrap_or(false)) {
        let light = look::style(Theme::Light);
        let mut dark = look::style(Theme::Dark);
        dark.visuals.text_options = light.visuals.text_options;
        ctx.set_style_of(egui::Theme::Light, light);
        ctx.set_style_of(egui::Theme::Dark, dark);
        ctx.set_theme(egui::ThemePreference::Light);
        ctx.data_mut(|data| data.insert_temp(installed, true));
    }
    *ui.style_mut() = look::style(Theme::Light);
}

fn add_board(model: &mut Model, params: &PartParams, transform: DMat4) -> InstanceId {
    model
        .add_board(BodyId::Root, params, transform, &mut ModelEdit::new())
        .expect("sample part is valid")
}

struct Sample {
    model: Model,
    scene: FlatScene,
    oak: MaterialId,
    oak_stock: StockId,
    board: InstanceId,
    cut_list: CutListTable,
}

impl Sample {
    fn build() -> Sample {
        let mut model = Model::new();
        let mut log = ModelEdit::new();
        model
            .set_length_format(
                LengthFormat::Decimal {
                    unit: Unit::Millimeter,
                    decimals: 0,
                },
                &mut log,
            )
            .expect("millimeters are a valid format");
        let oak = model.add_material(
            Material::new("Rustic Oak", [0.62, 0.43, 0.24, 1.0]),
            &mut log,
        );
        let birch = model.add_material(
            Material::new("Birch Plywood", [0.86, 0.78, 0.62, 1.0]),
            &mut log,
        );

        let mut oak_item = StockItem::board("Oak 1x6", 0.019, 0.140);
        oak_item.nominal = "1x6".to_string();
        oak_item.material = Some(oak);
        let oak_stock = model
            .add_stock_item(oak_item, &mut log)
            .expect("sample stock is valid");
        let mut ply_item = StockItem::sheet("Birch ply 18mm", 0.018, 2.44, 1.22);
        ply_item.nominal = "18 mm".to_string();
        ply_item.material = Some(birch);
        let ply_stock = model
            .add_stock_item(ply_item, &mut log)
            .expect("sample stock is valid");

        let mut side = BoardParams::new(oak_stock, 0.72);
        side.rip = Some(0.120);
        side.planed = Some(0.018);
        side.ends = [EndCut::new(45.0, 0.0), EndCut::SQUARE];
        let side = PartParams::Board(side);
        let left = add_board(
            &mut model,
            &side,
            DMat4::from_translation(DVec3::new(0.018, 0.0, 0.0))
                * DMat4::from_rotation_y(-FRAC_PI_2),
        );
        add_board(
            &mut model,
            &side,
            DMat4::from_translation(DVec3::new(0.60, 0.0, 0.0))
                * DMat4::from_rotation_y(-FRAC_PI_2),
        );

        let mut top = BoardParams::new(oak_stock, 0.60);
        top.rip = Some(0.120);
        top.planed = Some(0.018);
        let top = PartParams::Board(top);
        add_board(
            &mut model,
            &top,
            DMat4::from_translation(DVec3::new(0.0, 0.0, 0.0)),
        );
        add_board(
            &mut model,
            &top,
            DMat4::from_translation(DVec3::new(0.0, 0.0, 0.701)),
        );

        let mut shelf = BoardParams::new(oak_stock, 0.56);
        shelf.rip = Some(0.120);
        shelf.planed = Some(0.018);
        add_board(
            &mut model,
            &PartParams::Board(shelf),
            DMat4::from_translation(DVec3::new(0.02, 0.0, 0.36)),
        );

        let panel = PartParams::Panel(PanelParams::new(ply_stock, 0.60, 0.70));
        add_board(
            &mut model,
            &panel,
            DMat4::from_translation(DVec3::new(0.0, 0.120, 0.0))
                * DMat4::from_rotation_x(FRAC_PI_2),
        );

        let format = model.length_format();
        let cut_list = cut_list_table(&model, &Scope::Model, format);
        let scene = kernel_scene(&model);
        Sample {
            model,
            scene,
            oak,
            oak_stock,
            board: left,
            cut_list,
        }
    }
}

thread_local! {
    static SAMPLE: Sample = Sample::build();
    static VIEWPORTS: RefCell<HashMap<(u32, u32), image::RgbaImage>> =
        RefCell::new(HashMap::new());
}

fn draw_main_window(ui: &mut egui::Ui) {
    let mut layout = ToolbarLayout::default();
    let state = MenuState {
        undo: Some("Add Board"),
        has_selection: true,
        has_clipboard: true,
        axes: true,
        can_text: true,
        can_export: true,
        entity_info: true,
        materials: true,
        tool: Tool::Select,
        ..Default::default()
    };
    egui::Panel::top("menu").show(ui, |ui| {
        let _ = chrome::menu_bar_with_toolbars(ui, &state, &mut layout);
    });
    let indices = layout.docked(Edge::Top);
    let style = ui.style().clone();
    toolbars::edge_panel(Edge::Top, &style).show(ui, |ui| {
        ui.horizontal(|ui| {
            for &index in &indices {
                let _ = toolbars::toolbar_strip(
                    ui,
                    &layout.toolbars()[index],
                    index,
                    Tool::Select,
                    false,
                );
            }
        });
    });
    SAMPLE.with(|sample| {
        egui::Panel::right("panels-right")
            .resizable(false)
            .exact_size(280.0)
            .show(ui, |ui| {
                let _ = dock::panel_header(ui, PanelId::Materials, false, true);
                let mut panel = MaterialsPanel::default();
                let _ = materials_panel(ui, &mut panel, &sample.model, Some(sample.oak));
            });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("cabinet.drydock");
                ui.separator();
                ui.label("2 materials");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Select");
                    ui.separator();
                    ui.label("Perspective");
                });
            });
        });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
            draw_viewport(ui, rect, sample);
        });
    });
}

fn draw_viewport(ui: &egui::Ui, rect: Rect, sample: &Sample) {
    let style = look::model_style(Some(&sample.model.background()));
    let pixels_per_point = ui.ctx().pixels_per_point();
    let width = ((rect.width() * pixels_per_point).round() as u32).max(1);
    let height = ((rect.height() * pixels_per_point).round() as u32).max(1);
    let camera = Camera {
        target: DVec3::new(0.30, 0.06, 0.36),
        distance: 1.85,
        yaw: -0.85,
        pitch: 0.35,
        fov_y: 35f64.to_radians(),
        projection: Projection::Perspective,
    };
    let image = viewport_image(&sample.scene, &camera, width, height, &style);
    let Some(image) = image else {
        let background = style.background;
        ui.painter().rect_filled(rect, 0.0, rgba_color(background));
        return;
    };
    let texture_id = egui::Id::new("drydock-screenshot-viewport");
    let cached = ui
        .ctx()
        .data(|data| data.get_temp::<egui::TextureHandle>(texture_id));
    let texture = cached.unwrap_or_else(|| {
        let color =
            ColorImage::from_rgba_unmultiplied([width as usize, height as usize], image.as_raw());
        let handle = ui.ctx().load_texture(
            format!("mac-shot-viewport-{width}x{height}"),
            color,
            egui::TextureOptions::LINEAR,
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(texture_id, handle.clone()));
        handle
    });
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn viewport_image(
    scene: &FlatScene,
    camera: &Camera,
    width: u32,
    height: u32,
    style: &Style,
) -> Option<image::RgbaImage> {
    VIEWPORTS.with(|cache| {
        if let Some(image) = cache.borrow().get(&(width, height)) {
            return Some(image.clone());
        }
        let (image, _) = render_headless(scene, camera, width, height, style).ok()?;
        cache.borrow_mut().insert((width, height), image.clone());
        Some(image)
    })
}

fn rgba_color(color: [f32; 4]) -> Color32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(color[0]),
        channel(color[1]),
        channel(color[2]),
        channel(color[3]),
    )
}

fn draw_about(ui: &mut egui::Ui) {
    let dark = ui.visuals().dark_mode;
    ui.add(
        Image::new(chrome::lockup_uri(dark))
            .fit_to_exact_size(vec2(
                chrome::LOCKUP_WIDTH,
                chrome::LOCKUP_WIDTH * 748.0 / 3410.0,
            ))
            .alt_text("Subspace Drydock"),
    );
    for line in chrome::about_lines() {
        ui.label(line);
    }
    ui.add_space(6.0);
    ui.hyperlink_to(chrome::SPONSOR_LABEL, chrome::SPONSOR_URL);
    ui.add_space(6.0);
    let _ = ui.button("Close");
}
