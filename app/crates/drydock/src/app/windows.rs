// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The `App` glue for the tool windows and the windows and prompts drawn over the viewport
//! (`docs/specs/m17-split-app-windows.md`).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use drydock::background_ui;
use drydock::chrome;
use drydock::cutlist_ui::CutListEvent;
use drydock::dialog;
use drydock::file_dialogs::{DialogOutcome, SaveOutcome};
use drydock::files::{self, UnitsPurpose, file_name};
use drydock::freeform;
use drydock::library_panel::{self, LIBRARY_TITLE, LibraryPanel, LibraryTab};
use drydock::library_source::{LibrarySource, choose_library, library_client};
use drydock::look;
use drydock::mesh_export::ExportOutcome;
use drydock::mesh_import::UnitsOutcome;
use drydock::picker::{PickPurpose, enable_main_window};
use drydock::prompts::{self, UnsavedChoice};
use drydock::text_tool::TextOutcome;
use drydock::texture_fetch::missing_textures;
use drydock::tool_windows;
use drydock::toolbars;
use drydock::units_ui;
use drydock::update_ui::{
    self, Parts, ProcessLauncher, Step, UpdateEvent, UpdateSetting, UpdateUi,
};
use drydock_kernel::model::Model;
use drydock_library::cache::{Cache, CacheConfig, SystemClock};
use drydock_update::Version;
use eframe::egui;
use wgpu::{Backend, DeviceType};

use super::{App, AppConfirm};

impl App {
    fn print_setup_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let event = self
            .print_setup
            .window(ctx, &self.view, self.editor.as_ref());
        let effects = self.print_setup.apply(
            event,
            &mut self.view,
            self.editor.as_mut(),
            self.model
                .as_mut()
                .and_then(|document| document.kernel.as_mut()),
        );
        if effects.refresh {
            self.refresh_document(ctx, frame);
        }
        if effects.reupload {
            self.show_scene(frame);
        }
        if effects.dirty {
            self.dirty = true;
        }
    }

    fn cut_list_window(&mut self, ctx: &egui::Context) {
        let model = self
            .model
            .as_ref()
            .and_then(|document| document.kernel.as_ref());
        let event =
            tool_windows::cut_list_window(ctx, &mut self.cut_list, self.editor.as_ref(), model);
        match event {
            CutListEvent::None => {}
            CutListEvent::SaveCsv => self.open_csv_save_dialog(),
            CutListEvent::CutLayout => {
                if model.is_some() {
                    tool_windows::open_cut_layout(ctx, &mut self.cut_layout);
                }
            }
        }
    }

    fn cut_layout_window(&mut self, ctx: &egui::Context) {
        let model = self
            .model
            .as_ref()
            .and_then(|document| document.kernel.as_ref());
        let selection_only = self.cut_list.selection_only;
        tool_windows::cut_layout_follows_cut_list(&self.cut_list, &mut self.cut_layout);
        tool_windows::cut_layout_window(
            ctx,
            &mut self.cut_layout,
            selection_only,
            self.editor.as_ref(),
            model,
        );
    }

    /// The Stock window; the table is made again every frame it shows, so it follows edits.
    fn stock_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let App {
            stock,
            editor,
            model,
            ..
        } = self;
        let result = tool_windows::stock_window(
            ctx,
            stock,
            editor.as_mut(),
            model.as_mut().and_then(|document| document.kernel.as_mut()),
        );
        if result.changed {
            self.refresh_document(ctx, frame);
        }
        if result.browse_library {
            self.open_library(ctx, Some(LibraryTab::Stock));
        }
    }

    /// The Library window, its finished worker replies and the items they fetched.
    fn library_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.library.open && self.model.is_none() {
            self.library.open = false;
        }
        library_panel::library_window(ctx, &mut self.library);
        let fetched = self.library.poll();
        let batch = self.library.take_batch();
        let reached = self.library.take_reached();
        let changed = {
            let App {
                library,
                editor,
                model,
                ..
            } = self;
            if let (Some(editor), Some(document)) = (editor.as_mut(), model.as_mut())
                && let Some(model) = document.kernel.as_mut()
            {
                tool_windows::apply_library_replies(library, editor, model, fetched, batch)
            } else {
                false
            }
        };
        if changed {
            self.refresh_document(ctx, frame);
            self.start_texture_fetch(ctx);
        }
        if reached && let Some(source) = self.library.source() {
            let library_id = source.library().to_string();
            let has_missing = self
                .model
                .as_ref()
                .and_then(|document| document.kernel.as_ref())
                .is_some_and(|model| {
                    missing_textures(model)
                        .iter()
                        .any(|item| item.library == library_id)
                });
            if has_missing {
                self.start_texture_fetch(ctx);
            }
        }
    }

    /// Ask for a file name for the cut list's CSV, in the model's folder.
    fn open_csv_save_dialog(&mut self) {
        let Some(document) = &self.model else {
            return;
        };
        let request = files::csv_request(&document.path);
        self.picker.queue(request);
    }

    /// Ask for a file name for the cut layout's HTML, in the model's folder.
    fn open_cut_layout_save_dialog(&mut self) {
        let Some(document) = &self.model else {
            return;
        };
        let request = files::cut_layout_request(&document.path);
        self.picker.queue(request);
    }

    /// Write the cut layout as the window shows it (the same scope) to `path`.
    pub(super) fn write_cut_layout_html(&mut self, path: &Path) {
        let Some(document) = &self.model else {
            return;
        };
        let Some(model) = document.kernel.as_ref() else {
            return;
        };
        let name = document
            .path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "model".to_owned());
        let (scope, _) =
            tool_windows::cut_list_scope(self.editor.as_ref(), self.cut_list.selection_only);
        let format = model.length_format();
        let settings = self.cut_layout.settings;
        let view = drydock::cutplan_ui::layout_view(model, &scope, format, settings);
        let html = drydock::cutplan_html::cut_layout_html(&view, &name, settings, format);
        match files::write_csv(path, &html) {
            Ok(note) => {
                self.error = None;
                self.export_note = Some(note);
            }
            Err(message) => {
                self.export_note = None;
                self.error = Some(message);
            }
        }
    }

    /// Write the cut list as the window shows it (the same scope) to `path`.
    pub(super) fn write_cut_list_csv(&mut self, path: &Path) {
        let Some(model) = self
            .model
            .as_ref()
            .and_then(|document| document.kernel.as_ref())
        else {
            return;
        };
        let table =
            tool_windows::cut_list_table(model, self.editor.as_ref(), self.cut_list.selection_only);
        let csv = drydock::cutlist_ui::to_csv(&table);
        match files::write_csv(path, &csv) {
            Ok(note) => {
                self.error = None;
                self.export_note = Some(note);
            }
            Err(message) => {
                self.export_note = None;
                self.error = Some(message);
            }
        }
    }

    /// The Board tool's stock options, in a small window at the viewport's top right.
    fn board_options_window(&mut self, ctx: &egui::Context) {
        tool_windows::board_options_window(
            ctx,
            self.editor.as_mut(),
            self.model
                .as_ref()
                .and_then(|document| document.kernel.as_ref()),
        );
    }

    /// The Panel tool's sheet options, in a small window at the viewport's top right.
    fn panel_options_window(&mut self, ctx: &egui::Context) {
        tool_windows::panel_options_window(
            ctx,
            self.editor.as_mut(),
            self.model
                .as_ref()
                .and_then(|document| document.kernel.as_ref()),
        );
    }

    pub(super) fn library_sources(&mut self) -> Vec<Arc<LibrarySource>> {
        if let Some(source) = self.library.source() {
            return vec![source];
        }
        let Some(source) = make_library_source() else {
            return Vec::new();
        };
        let source = Arc::new(source);
        let open = self.library.open;
        self.library = LibraryPanel::new(Some(source.clone()));
        self.library.open = open;
        vec![source]
    }

    /// Open the Library window, optionally on a section, replacing a panel that has never
    /// loaded a listing. Focuses the window when it was already open.
    pub(super) fn open_library(&mut self, ctx: &egui::Context, tab: Option<LibraryTab>) {
        if self.model.is_none() {
            return;
        }
        self.library_hint.mark_seen();
        let was_open = self.library.open;
        if self.library.listing().is_none() && !self.library.busy() {
            self.library = LibraryPanel::new(make_library_source().map(Arc::new));
        }
        self.library.show_on(ctx, tab);
        if was_open {
            if ctx.embed_viewports() {
                ctx.move_to_top(egui::LayerId::new(
                    egui::Order::Middle,
                    egui::Id::new(LIBRARY_TITLE),
                ));
            } else {
                ctx.send_viewport_cmd_to(
                    dialog::dialog_viewport_id(LIBRARY_TITLE),
                    egui::ViewportCommand::Focus,
                );
            }
        }
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        chrome::about_window(ctx, &mut self.about_open);
    }

    fn customize_window(&mut self, ctx: &egui::Context) {
        if !self.customize_open {
            return;
        }
        let mut open = true;
        let changed =
            toolbars::customize_window(ctx, &mut open, &mut self.toolbars, &mut self.customize);
        self.customize_open = open;
        if changed {
            self.save_toolbars();
        }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(confirm) = self.app_confirm else {
            return;
        };
        let (title, message, action) = match confirm {
            AppConfirm::ResetToolbars => (
                "Reset Toolbars",
                "The toolbars go back to how they were installed and your own toolbars are deleted.",
                "Reset",
            ),
            AppConfirm::ResetPanels => (
                "Reset Panels",
                "Every panel goes back to its default place and size.",
                "Reset",
            ),
        };
        if let Some(ok) =
            dialog::confirm_dialog(ctx, egui::Id::new("app-confirm"), title, message, action)
        {
            self.app_confirm = None;
            if ok {
                match confirm {
                    AppConfirm::ResetToolbars => {
                        self.toolbars.reset();
                        self.save_toolbars();
                    }
                    AppConfirm::ResetPanels => {
                        self.dock.reset();
                        self.shadows_preview = None;
                        self.save_panels();
                    }
                }
            }
        }
    }

    fn freeform_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let mut freeform_changed = false;
        let mut note = None;
        if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model)
            && let Some(question) = editor.freeform_question()
            && let Some(make_freeform) = freeform::freeform_dialog(ctx, &question)
            && let Some(model) = document.kernel.as_mut()
        {
            freeform_changed = editor.answer_freeform(model, make_freeform);
            if let Some(outcome) = editor.take_offset_outcome() {
                note = Some((
                    outcome.message(),
                    editor.selection().to_vec(),
                    editor.undo_stack().state(),
                ));
            }
        }
        if let Some(note) = note {
            self.repair_note = Some(note);
        }
        if freeform_changed {
            self.refresh_document(ctx, frame);
        }
    }

    fn model_info_prompt_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let mut picked_unit = None;
        let mut picked_background = None;
        let mut geolocation = false;
        if let Some(model) = &self.model {
            let kernel = model.kernel.is_some();
            let format = model
                .kernel
                .as_ref()
                .map(Model::length_format)
                .unwrap_or_default();
            let background = model.kernel.as_ref().map(Model::background);
            let mut lines = chrome::model_info_lines(&model.stats, kernel, format);
            if let Some(state) = frame.wgpu_render_state() {
                let info = state.adapter.get_info();
                lines.push(chrome::adapter_line(
                    &info.name,
                    backend_label(info.backend),
                    device_type_label(info.device_type),
                ));
            }
            chrome::model_info_window_with(ctx, &mut self.model_info_open, &lines, |ui| {
                if kernel {
                    ui.separator();
                    picked_unit = units_ui::units_section(ui, format);
                    if let Some(background) = background {
                        ui.separator();
                        picked_background = background_ui::background_section(ui, &background);
                    }
                    ui.separator();
                }
                if look::sized_button(ui, "Geolocation...", drydock::dialog::BUTTON_MIN_SIZE)
                    .clicked()
                {
                    geolocation = true;
                }
            });
        } else {
            self.model_info_open = false;
            self.sun_windows.close();
        }
        if let Some(format) = picked_unit {
            let mut changed = false;
            if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model)
                && let Some(model) = document.kernel.as_mut()
            {
                changed = editor.set_length_format(model, format);
            }
            if changed {
                self.refresh_document(ctx, frame);
            }
        }
        if let Some(background) = picked_background {
            let mut changed = false;
            if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model)
                && let Some(model) = document.kernel.as_mut()
            {
                changed = editor.set_background(model, background);
            }
            if changed {
                self.refresh_document(ctx, frame);
            }
        }
        if geolocation {
            self.sun_windows.geo_open = true;
        }
    }

    fn name_prompt_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(prompt) = &mut self.name_prompt {
            match chrome::name_prompt(ctx, prompt) {
                Some(chrome::PromptOutcome::Ok(name)) => {
                    let group = prompt.group;
                    self.name_prompt = None;
                    let changed = if let (Some(editor), Some(document)) =
                        (&mut self.editor, &mut self.model)
                    {
                        match document.kernel.as_mut() {
                            Some(model) => editor.make_component(model, &name, group),
                            None => false,
                        }
                    } else {
                        false
                    };
                    if changed {
                        self.refresh_document(ctx, frame);
                    }
                    self.dirty = true;
                }
                Some(chrome::PromptOutcome::Cancel) => {
                    self.name_prompt = None;
                    self.dirty = true;
                }
                None => {}
            }
        }
    }

    fn picker_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame, modal_open: bool) {
        if let Some(picked) = self
            .picker
            .poll_releasing(modal_open, || enable_main_window(frame))
        {
            match picked.path {
                None => {
                    if matches!(picked.purpose, PickPurpose::Save(_)) {
                        self.cancel_after_save();
                    }
                }
                Some(path) => match picked.purpose {
                    PickPurpose::Open(mode) => self.finish_open(mode, path, ctx, frame),
                    PickPurpose::Save(mode) => self.finish_save(mode, path, ctx, frame),
                },
            }
        }
    }

    fn open_dialog_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(dialog) = &mut self.dialog {
            match dialog.show(ctx) {
                DialogOutcome::Open(path) => {
                    let mode = dialog.mode;
                    self.dialog = None;
                    self.finish_open(mode, path, ctx, frame);
                }
                DialogOutcome::Cancel => self.dialog = None,
                DialogOutcome::Pending => {}
            }
        }
    }

    fn units_prompt_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(prompt) = &mut self.units_prompt {
            let file = file_name(&prompt.path);
            let outcome = prompts::units_prompt(ctx, &file, &mut prompt.unit);
            match outcome {
                Some(UnitsOutcome::Ok) => {
                    let prompt = self.units_prompt.take().unwrap();
                    self.mesh_unit = prompt.unit;
                    match prompt.purpose {
                        UnitsPurpose::Open => {
                            self.start_loading_mesh(ctx, prompt.path, prompt.unit)
                        }
                        UnitsPurpose::Import => {
                            self.import_mesh_file(ctx, frame, &prompt.path, prompt.unit)
                        }
                    }
                }
                Some(UnitsOutcome::Cancel) => self.units_prompt = None,
                None => {}
            }
        }
    }

    fn text_prompt_window(&mut self, ctx: &egui::Context) {
        if let Some(prompt) = &mut self.text_dialog {
            let outcome = prompts::text_prompt(ctx, &mut prompt.dialog);
            match outcome {
                Some(TextOutcome::Ok) => {
                    let prompt = self.text_dialog.take().unwrap();
                    if let Some(options) = prompt.dialog.options() {
                        self.text_options = Some(options.clone());
                        if let (Some(editor), Some(document)) = (&mut self.editor, &self.model)
                            && let Some(model) = document.kernel.as_ref()
                        {
                            editor.begin_text(model, options);
                        }
                        self.dirty = true;
                    }
                }
                Some(TextOutcome::Cancel) => self.text_dialog = None,
                None => {}
            }
        }
    }

    fn export_prompt_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let has_selection = self.editor.as_ref().is_some_and(|editor| {
            editor
                .selection()
                .iter()
                .any(|entity| matches!(entity, drydock_kernel::select::Entity::Instance(_)))
        });
        if let Some(prompt) = &mut self.export_dialog {
            let outcome = prompts::export_prompt(ctx, &mut prompt.dialog, has_selection);
            match outcome {
                Some(ExportOutcome::Ok) => {
                    let prompt = self.export_dialog.take().unwrap();
                    let options = prompt.dialog.options;
                    if let Some(remembered) = self
                        .export_options
                        .iter_mut()
                        .find(|remembered| remembered.format == options.format)
                    {
                        *remembered = options;
                    } else {
                        self.export_options.push(options);
                    }
                    self.open_export_save_dialog(ctx, frame, options);
                }
                Some(ExportOutcome::Cancel) => self.export_dialog = None,
                None => {}
            }
        }
    }

    fn save_dialog_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(dialog) = &mut self.save_dialog {
            match dialog.show(ctx) {
                SaveOutcome::Save(path) => {
                    let mode = dialog.mode;
                    self.save_dialog = None;
                    self.finish_save(mode, path, ctx, frame);
                }
                SaveOutcome::Cancel => {
                    self.save_dialog = None;
                    self.cancel_after_save();
                }
                SaveOutcome::Pending => {}
            }
        }
    }

    fn unsaved_prompt_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(action) = self.confirm.clone() {
            let name = self
                .model
                .as_ref()
                .map(|model| file_name(&model.path))
                .unwrap_or_else(|| "this model".to_owned());
            match prompts::unsaved_prompt(ctx, &name) {
                Some(UnsavedChoice::Save) => {
                    self.save_before(ctx, frame);
                }
                Some(UnsavedChoice::Discard) => {
                    self.confirm = None;
                    self.perform(action, ctx, frame);
                }
                Some(UnsavedChoice::Cancel) => self.confirm = None,
                None => {}
            }
        }
    }

    fn update_windows(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let update_event = self.updates.as_mut().and_then(|updates| updates.show(ctx));
        if let Some(UpdateEvent::Restart) = update_event {
            let modified = self.model.as_ref().is_some_and(|model| model.modified);
            let step = self
                .updates
                .as_mut()
                .map(|updates| updates.begin_restart(modified))
                .unwrap_or(Step::Stay);
            self.update_step(step, ctx, frame);
        }
        if let Some(UpdateEvent::Quit) = update_event {
            self.update_step(Step::Quit, ctx, frame);
        }
        let restart_waiting = self
            .updates
            .as_ref()
            .is_some_and(|updates| updates.restart_pending() && !updates.installing());
        if restart_waiting && self.after_save.is_none() {
            let name = self
                .model
                .as_ref()
                .map(|model| file_name(&model.path))
                .unwrap_or_else(|| "this model".to_owned());
            if let Some(choice) = prompts::unsaved_prompt(ctx, &name) {
                let step = self
                    .updates
                    .as_mut()
                    .map(|updates| updates.answer_unsaved(choice))
                    .unwrap_or(Step::Stay);
                self.update_step(step, ctx, frame);
            }
        }
    }

    /// Draw every window and prompt over the viewport, in the order the app has always used.
    pub(super) fn show_windows(
        &mut self,
        ctx: &egui::Context,
        frame: &eframe::Frame,
        modal_open: bool,
    ) {
        self.print_setup_window(ctx, frame);
        self.cut_list_window(ctx);
        self.cut_layout_window(ctx);
        if std::mem::take(&mut self.cut_layout.save_clicked) {
            self.open_cut_layout_save_dialog();
        }
        self.stock_window(ctx, frame);
        self.library_window(ctx, frame);
        self.board_options_window(ctx);
        self.panel_options_window(ctx);
        self.about_window(ctx);
        self.customize_window(ctx);
        self.confirm_window(ctx);
        self.freeform_window(ctx, frame);
        self.model_info_prompt_window(ctx, frame);
        self.name_prompt_window(ctx, frame);
        self.picker_window(ctx, frame, modal_open);
        self.open_dialog_window(ctx, frame);
        self.units_prompt_window(ctx, frame);
        self.text_prompt_window(ctx);
        self.export_prompt_window(ctx, frame);
        self.save_dialog_window(ctx, frame);
        self.unsaved_prompt_window(ctx, frame);
        self.update_windows(ctx, frame);
    }
}

/// The display name of a wgpu backend (`docs/specs/m4-ui-gpu-info.md`).
fn backend_label(backend: Backend) -> &'static str {
    match backend {
        Backend::Vulkan => "Vulkan",
        Backend::Metal => "Metal",
        Backend::Dx12 => "DX12",
        Backend::Gl => "GL",
        Backend::BrowserWebGpu => "BrowserWebGpu",
        Backend::Noop => "Noop",
    }
}

/// The display name of a wgpu device type (`docs/specs/m4-ui-gpu-info.md`).
fn device_type_label(device_type: DeviceType) -> &'static str {
    match device_type {
        DeviceType::Other => "other",
        DeviceType::IntegratedGpu => "integrated GPU",
        DeviceType::DiscreteGpu => "discrete GPU",
        DeviceType::VirtualGpu => "virtual GPU",
        DeviceType::Cpu => "CPU",
    }
}

/// The updater for this run, or `None` where updating is not offered.
pub(super) fn update_ui_for_new() -> Option<UpdateUi> {
    if !update_ui::supported() {
        return None;
    }
    let var = |name: &str| std::env::var_os(name);
    let settings_file = update_ui::settings_file(var);
    let setting = settings_file
        .as_deref()
        .map(UpdateSetting::load)
        .unwrap_or_default();
    let key = match update_ui::BUILT_IN_KEY {
        Some(key) => key.to_owned(),
        None => update_ui::parse_key_file(include_str!("../../../../packaging/update-key.pub"))
            .map(|key| drydock_update::hex_encode(&key))
            .unwrap_or_default(),
    };
    let built_in = update_ui::built_in_channel(update_ui::BUILT_IN_URL, &key);
    let channel_bytes = update_ui::channel_file(var).and_then(|path| std::fs::read(path).ok());
    let channel = update_ui::resolve_channel(built_in, channel_bytes.as_deref());
    let download_dir = update_ui::download_dir(var)
        .unwrap_or_else(|| std::env::temp_dir().join("drydock-update-downloads"));
    let ui = UpdateUi::new(Parts {
        channel,
        transport: update_transport(),
        launcher: Box::new(ProcessLauncher),
        settings_file,
        download_dir,
        running: Version::parse(drydock::chrome::VERSION).unwrap_or(Version {
            major: 0,
            minor: 0,
            patch: 0,
        }),
        setting,
        startup_delay: Duration::from_secs(20),
        interval: Duration::from_secs(24 * 60 * 60),
    });
    #[cfg(target_os = "macos")]
    let ui = match drydock::update_mac::SystemBundle::current() {
        Ok(replacer) => ui.with_replacer(std::sync::Arc::new(replacer)),
        Err(_) => return None,
    };
    Some(ui)
}

/// The transport for the library: the native one for the official library, or one that may use
/// plain `http://` when `DRYDOCK_LIBRARY_URL` names a test library.
fn library_transport(allow_http: bool) -> Arc<dyn drydock_net::Transport> {
    if allow_http {
        Arc::new(drydock_net::NativeTransport::new().allowing_http())
    } else {
        Arc::new(drydock_net::NativeTransport::new())
    }
}

/// The library over its on-disk cache, or `None` when there is no place to keep it.
fn make_library_source() -> Option<LibrarySource> {
    let root = library_panel::library_root(
        cfg!(windows),
        std::env::var("XDG_CACHE_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
        std::env::var("LOCALAPPDATA").ok().as_deref(),
    )?;
    std::fs::create_dir_all(root.join("cache")).ok()?;
    std::fs::create_dir_all(root.join("files")).ok()?;
    let env_url = std::env::var("DRYDOCK_LIBRARY_URL").ok();
    let choice = choose_library(env_url.as_deref());
    if let Some(env_url) = &env_url {
        eprintln!(
            "DRYDOCK_LIBRARY_URL={env_url:?}: using library {} at {}",
            choice.id, choice.url
        );
    }
    let cache = Cache::open(
        &root.join("cache"),
        &choice.id,
        CacheConfig::default(),
        Arc::new(SystemClock),
    )
    .ok()?;
    let client = library_client(
        &choice,
        library_transport(choice.allow_http),
        chrome::VERSION,
        cache,
    );
    Some(LibrarySource::new(
        Arc::new(client),
        &choice.id,
        chrome::VERSION,
        root.join("files"),
    ))
}

fn update_transport() -> std::sync::Arc<dyn drydock_update::Transport> {
    #[cfg(windows)]
    {
        std::sync::Arc::new(drydock_update::WinHttpTransport::new())
    }
    #[cfg(target_os = "macos")]
    {
        std::sync::Arc::new(drydock_net::NativeTransport::new())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        struct Offline;

        impl drydock_update::Transport for Offline {
            fn get(
                &self,
                _url: &str,
                _headers: &[(String, String)],
                _max_bytes: u64,
            ) -> Result<Vec<u8>, drydock_update::TransportError> {
                Err(drydock_update::TransportError::Offline)
            }

            fn download(
                &self,
                _url: &str,
                _headers: &[(String, String)],
                _max_bytes: u64,
                _dest: &Path,
                _cancel: &std::sync::atomic::AtomicBool,
                _progress: &mut dyn FnMut(u64),
            ) -> Result<(), drydock_update::TransportError> {
                Err(drydock_update::TransportError::Offline)
            }
        }

        std::sync::Arc::new(Offline)
    }
}
