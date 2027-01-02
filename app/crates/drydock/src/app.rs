// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The viewer window: an egui status bar around a viewport that shows the
//! offscreen-rendered scene. Behaviour: `docs/specs/m0-app.md`.

mod overlays;
mod panels;
mod status_bar;
mod windows;

use std::path::{Path, PathBuf};

use drydock::chrome::{self, MenuState};
use drydock::clearance_offset::selected_instances;
use drydock::components_panel::ComponentsPanel;
use drydock::cursor_set;
use drydock::cutlist_ui::CutListDialog;
use drydock::cutplan_ui::{self, CutLayoutDialog};
use drydock::dock::{self, DockLayout, PanelId, StackRow};
use drydock::document::{Document, resolve_texture_path};
use drydock::editor::{Editor, Viewport as EditorViewport};
use drydock::entity_info::EntityInfoPanel;
use drydock::file_dialogs::{OpenDialog, SaveDialog, SaveMode};
use drydock::files::{self, Loading, Saved, UnitsPrompt, UnitsPurpose, file_name};
use drydock::fit_check::{self, FitCheck, selected_pair};
use drydock::guide_help::{self, SystemBrowser};
use drydock::icons;
use drydock::input::{self, Button, Modifiers, Tool};
use drydock::library_hint::{self, HintChoice, LibraryHint};
use drydock::library_panel::{LibraryPanel, LibraryTab};
use drydock::look::{self, Os};
use drydock::materials_panel::{MaterialAction, MaterialsPanel};
use drydock::mesh_export::{self, ExportDialog, ExportOptions};
use drydock::mesh_import::MeshUnit;
use drydock::open_buttons::OpenMode;
use drydock::open_files::{OpenFiles, Step as OpenFilesStep};
use drydock::picker::{
    ModalGate, PickPurpose, PickRequest, Picker, Started, choose_backend, system_picker_available,
};
use drydock::portal;
use drydock::print_setup::{self, PrintSettings};
use drydock::recent::{RecentFiles, recent_file};
use drydock::shading;
use drydock::shortcuts;
use drydock::solid_ui::{MarkTracker, marked_scene};
use drydock::start::Fresh;
use drydock::stock_ui::StockDialog;
use drydock::sun_windows::SunWindows;
use drydock::tags_panel::TagsPanel;
use drydock::text_tool::{TextDialog, TextOptions};
use drydock::texture_fetch::{TextureJob, missing_textures, set_texture_files};
use drydock::texture_panel::TextureForm;
use drydock::tool_windows::PrintSetup;
use drydock::toolbars::{self, CustomizeState, ToolbarEvent, ToolbarLayout};
use drydock::update_ui::{Step, UpdateUi};
use drydock::viewstate::{Effect, ViewState, scene_bounds, zoom_pivot_at};
use drydock_dae::{FlatScene, RestView};
use drydock_kernel::editpath::EditPath;
use drydock_kernel::model::{Material, Model};
use drydock_kernel::paint::Side;
use drydock_kernel::select::Entity;
use drydock_kernel::sun::ShadowSettings;
use drydock_kernel::topology::FaceId;
use drydock_render::{GpuScene, Renderer, Style, Viewport};
use drydock_view::Projection;
use eframe::egui;
use egui::{Event, MouseWheelUnit, PointerButton, Pos2, Rect, Sense};
use glam::DVec2;

/// Scroll distance in points that counts as one wheel notch (touchpads report points).
const POINTS_PER_SCROLL_LINE: f64 = 50.0;

/// GPU state that lives as long as the window.
struct Gpu {
    renderer: Renderer,
    scene: GpuScene,
    viewport: Option<Viewport>,
    texture: Option<egui::TextureId>,
}

pub struct App {
    view: ViewState,
    /// The Help > About window is showing.
    about_open: bool,
    /// The View > Model Info window is showing.
    model_info_open: bool,
    /// The Make > Cut List window.
    cut_list: CutListDialog,
    /// The Cut Layout window.
    cut_layout: CutLayoutDialog,
    stock: StockDialog,
    /// The File > Library window.
    library: LibraryPanel,
    /// The one-time notice that the Library exists.
    library_hint: LibraryHint,
    /// The Print Setup window: whether it shows, its settings and the last fit result.
    print_setup: PrintSetup,
    /// The Shadows and Geolocation windows.
    sun_windows: SunWindows,
    /// The Make Component / Make Group name prompt is showing.
    name_prompt: Option<chrome::NamePrompt>,
    /// The Materials panel and its open form.
    materials: MaterialsPanel,
    /// The docked and floating panel layout.
    dock: DockLayout,
    /// Where `dock` is kept between runs.
    dock_file: Option<PathBuf>,
    /// Each column's panel rows, for the height each panel gets.
    stacks: [Vec<StackRow>; 2],
    /// The Entity Info panel's state.
    entity_info: EntityInfoPanel,
    /// The Components panel's state.
    components: ComponentsPanel,
    /// The Tags panel's state.
    tags: TagsPanel,
    /// The sun settings being dragged in the Shadows panel, not yet recorded.
    shadows_preview: Option<ShadowSettings>,
    /// The Texture Position panel's typed values.
    texture: TextureForm,
    style: Style,
    gpu: Option<Gpu>,
    model: Option<Document>,
    /// One editor per open document; `None` before a document exists.
    editor: Option<Editor>,
    /// The fit check showing, if any.
    fit: Option<FitCheck>,
    /// Why the last Fit Check request was refused, and the selection it was made with.
    fit_note: Option<(String, Vec<Entity>)>,
    /// The clearance field's text, in millimeters.
    clearance_text: String,
    loading: Option<Loading>,
    /// The running library-texture fetch, if any.
    texture_job: Option<TextureJob>,
    /// A fetch was asked for while one ran; start it when that finishes.
    texture_fetch_pending: bool,
    /// The library-textures status-bar note, `None` when there is nothing to say.
    texture_note: Option<String>,
    /// A paste placed geometry; the next document refresh starts a texture fetch.
    paste_textures: bool,
    error: Option<String>,
    /// "Saved <file name>" until the next open or save.
    saved: Option<String>,
    warnings: Vec<String>,
    picker: Picker,
    /// Counts frames without a modal prompt so a queued picker starts after it is gone.
    modal_gate: ModalGate,
    dialog: Option<OpenDialog>,
    /// The units choice shown before opening or importing an STL.
    units_prompt: Option<UnitsPrompt>,
    /// The unit last picked for a mesh file this session.
    mesh_unit: MeshUnit,
    /// The export dialog showing, if any.
    export_dialog: Option<ExportPrompt>,
    /// The 3D Text dialog showing, if any.
    text_dialog: Option<TextPrompt>,
    /// The 3D Text options last used this session.
    text_options: Option<TextOptions>,
    /// The options last used for each export format this session.
    export_options: Vec<ExportOptions>,
    /// The last export's status line, until the next action.
    export_note: Option<String>,
    /// The updater and its windows; `None` where updating is not supported.
    updates: Option<UpdateUi>,
    /// The native macOS application menu, once installed.
    #[cfg(target_os = "macos")]
    native_menu: Option<drydock::app_menu_mac::NativeAppMenu>,
    /// Files the system asks the app to open.
    open_files: OpenFiles,
    save_dialog: Option<SaveDialog>,
    /// A destructive action waiting for the Save/Discard/Cancel question.
    confirm: Option<PendingAction>,
    /// An app-level destructive action waiting for confirmation (`docs/specs/m6-confirm.md`).
    app_confirm: Option<AppConfirm>,
    /// What to do after a save that was started from the unsaved-changes question.
    after_save: Option<PendingAction>,
    /// Let the close request through after the question has been answered.
    allow_close: bool,
    /// Viewport size in points, for camera input.
    viewport_pt: (f64, f64),
    drag_start_ndc: DVec2,
    drag_start_px: Option<DVec2>,
    /// The rendered image is out of date.
    dirty: bool,
    /// The window title still needs sending on the first frame.
    title_pending: bool,
    /// The editor path the uploaded scene was built for.
    shown_path: EditPath,
    /// The problem marks of the selected group or component.
    solid_marks: MarkTracker,
    /// The last repair's note, with the selection and undo state it belongs to.
    repair_note: Option<(String, Vec<Entity>, u64)>,
    /// The File menu's recent files (`docs/specs/m4-ui-menus.md`).
    recent: RecentFiles,
    /// Where `recent` is kept between runs.
    recent_file: Option<PathBuf>,
    /// The toolbars' buttons, order and placement.
    toolbars: ToolbarLayout,
    /// Where `toolbars` is kept between runs.
    toolbars_file: Option<PathBuf>,
    /// The screen rectangles of the toolbars drawn this frame, by layout index.
    toolbar_rects: Vec<(usize, Rect)>,
    /// The Customize Toolbars window is showing.
    customize_open: bool,
    /// The Customize window's selected toolbar and typed name.
    customize: CustomizeState,
    /// Tracks a lone tap of the tool modifier to toggle Move's copy mode.
    move_copy_modifier: shortcuts::LoneModifier,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, file: Option<PathBuf>) -> App {
        look::apply(&cc.egui_ctx);
        portal::watch(cc.egui_ctx.clone());
        icons::install(&cc.egui_ctx);
        let gpu = cc.wgpu_render_state.as_ref().map(|state| {
            let renderer = Renderer::new(&state.device);
            let scene = renderer.upload(&state.device, &state.queue, &FlatScene::default());
            Gpu {
                renderer,
                scene,
                viewport: None,
                texture: None,
            }
        });
        let recent_file = recent_file(|name| std::env::var_os(name));
        let recent = recent_file
            .as_deref()
            .map(RecentFiles::load)
            .unwrap_or_default();
        let library_hint =
            LibraryHint::load(library_hint::hint_file(|name| std::env::var_os(name)));
        let toolbars_file = toolbars::toolbars_file(|name| std::env::var_os(name));
        let toolbars = toolbars_file
            .as_deref()
            .map(ToolbarLayout::load)
            .unwrap_or_default();
        let dock_file = dock::panels_file(|name| std::env::var_os(name));
        let dock = dock_file
            .as_deref()
            .map(DockLayout::load)
            .unwrap_or_default();
        let print_setup_file = print_setup::settings_file(|name| std::env::var_os(name));
        let print_settings = print_setup_file
            .as_deref()
            .map(PrintSettings::load)
            .unwrap_or_default();
        let print_setup = PrintSetup::new(print_settings, print_setup_file);
        let updates = windows::update_ui_for_new();
        #[cfg(target_os = "macos")]
        let native_menu = {
            let menu =
                drydock::app_menu_mac::install(&cc.egui_ctx, drydock::update_ui::supported());
            if menu.is_some() {
                drydock::app_menu::set_installed(&cc.egui_ctx, true);
            }
            menu
        };
        let dialog_hook = std::env::var("DRYDOCK_OPEN_DIALOG").unwrap_or_default();
        let about_open = dialog_hook == "about";
        let group_open = dialog_hook == "group";
        let mut app = App {
            view: ViewState::new(),
            about_open,
            model_info_open: false,
            cut_list: CutListDialog::default(),
            cut_layout: CutLayoutDialog::new(cutplan_ui::settings_file(|name| {
                std::env::var_os(name)
            })),
            stock: StockDialog::default(),
            library: LibraryPanel::new(None),
            library_hint,
            print_setup,
            sun_windows: SunWindows::new(),
            name_prompt: group_open.then(|| chrome::NamePrompt::new(true)),
            materials: MaterialsPanel::default(),
            dock,
            dock_file,
            stacks: [Vec::new(), Vec::new()],
            entity_info: EntityInfoPanel::default(),
            components: ComponentsPanel::default(),
            tags: TagsPanel::default(),
            shadows_preview: None,
            texture: TextureForm::default(),
            style: look::model_style(None),
            gpu,
            model: None,
            editor: None,
            fit: None,
            fit_note: None,
            clearance_text: fit_check::format_mm(drydock_dae::DEFAULT_CLEARANCE_M),
            loading: None,
            texture_job: None,
            texture_fetch_pending: false,
            texture_note: None,
            paste_textures: false,
            error: None,
            saved: None,
            warnings: Vec::new(),
            picker: Picker::new(choose_backend(
                std::env::var("DRYDOCK_FILE_PICKER").ok().as_deref(),
                system_picker_available(),
            )),
            modal_gate: ModalGate::new(),
            dialog: None,
            units_prompt: None,
            mesh_unit: MeshUnit::default(),
            export_dialog: None,
            text_dialog: None,
            text_options: None,
            export_options: Vec::new(),
            export_note: None,
            updates,
            #[cfg(target_os = "macos")]
            native_menu,
            open_files: OpenFiles::default(),
            save_dialog: None,
            confirm: None,
            app_confirm: None,
            after_save: None,
            allow_close: false,
            viewport_pt: (1.0, 1.0),
            drag_start_ndc: DVec2::ZERO,
            drag_start_px: None,
            dirty: true,
            title_pending: false,
            shown_path: EditPath::root(),
            solid_marks: MarkTracker::default(),
            repair_note: None,
            recent,
            recent_file,
            toolbars,
            toolbars_file,
            toolbar_rects: Vec::new(),
            customize_open: false,
            customize: CustomizeState::default(),
            move_copy_modifier: shortcuts::LoneModifier::default(),
        };
        app.view.bed = app.print_setup.settings.bed;
        app.view.bed_visible = app.print_setup.settings.show_bed;
        app.view.overhang_degrees = app.print_setup.settings.overhang_degrees;
        app.sun_windows.shadows_open = dialog_hook == "shadows";
        app.sun_windows.geo_open = dialog_hook == "geolocation";
        app.model_info_open = dialog_hook == "model-info";
        app.customize_open = dialog_hook == "customize";
        #[cfg(target_os = "macos")]
        {
            let open_files = app.open_files.clone();
            let ctx = cc.egui_ctx.clone();
            egui_winit::winit::platform::macos::set_open_files_handler(move |paths| {
                open_files.add(paths);
                ctx.request_repaint();
            });
        }
        if app.gpu.is_none() {
            app.error = Some("No wgpu render state: cannot draw the viewport".to_owned());
        }
        if let Some(path) = file {
            app.start_loading(&cc.egui_ctx, path);
        } else {
            let fresh = Fresh::new(&app.print_setup.settings);
            app.view = fresh.view;
            app.editor = Some(fresh.editor);
            app.model = Some(fresh.document);
            // The test hook leaves the main window titled "Drydock" (as main.rs makes it),
            // so the real-window test can find it next to the dialog or prompt.
            app.title_pending = startup_title_pending(!dialog_hook.is_empty());
        }
        app
    }

    /// Open `path` on a background thread; `poll_loading` picks up the result.
    fn start_loading(&mut self, ctx: &egui::Context, path: PathBuf) {
        let ctx = ctx.clone();
        self.error = None;
        self.saved = None;
        self.texture_note = None;
        self.loading = Some(Loading::start(path, None, move || ctx.request_repaint()));
    }

    /// Open the STL file at `path` with `unit` on a background thread, as `start_loading`.
    fn start_loading_mesh(&mut self, ctx: &egui::Context, path: PathBuf, unit: MeshUnit) {
        let ctx = ctx.clone();
        self.error = None;
        self.saved = None;
        self.texture_note = None;
        self.loading = Some(Loading::start(path, Some(unit), move || {
            ctx.request_repaint()
        }));
    }

    fn poll_loading(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(loading) = &self.loading else {
            return;
        };
        let Some(result) = loading.poll() else {
            return;
        };
        self.loading = None;
        match result {
            Ok(document) => self.show_document(ctx, frame, document),
            Err(message) => self.error = Some(message),
        }
    }

    /// Start fetching the model's missing library textures, or wait for the running job.
    fn start_texture_fetch(&mut self, ctx: &egui::Context) {
        if self.texture_job.is_some() {
            self.texture_fetch_pending = true;
            return;
        }
        self.texture_fetch_pending = false;
        let missing = self
            .model
            .as_ref()
            .and_then(|document| document.kernel.as_ref())
            .map(missing_textures)
            .unwrap_or_default();
        if missing.is_empty() {
            return;
        }
        let libraries = self.library_sources();
        self.texture_job = Some(TextureJob::start(ctx, libraries, missing));
    }

    /// Take a finished texture job's result and re-upload the scene when files arrived.
    fn poll_texture_job(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let fetched = self.texture_job.as_mut().and_then(TextureJob::poll);
        let Some(fetched) = fetched else {
            return;
        };
        self.texture_job = None;
        self.texture_note = fetched.note.clone();
        let changed = self
            .model
            .as_mut()
            .and_then(|document| document.kernel.as_mut())
            .is_some_and(|model| set_texture_files(model, &fetched.found) > 0);
        if changed {
            self.refresh_document(ctx, frame);
        }
        if self.texture_fetch_pending {
            self.start_texture_fetch(ctx);
        }
    }

    fn show_document(&mut self, ctx: &egui::Context, frame: &eframe::Frame, document: Document) {
        let loaded_path = (!document.untitled).then(|| document.path.clone());
        self.fit = None;
        self.fit_note = None;
        self.print_setup.clear_report();
        self.view
            .set_bounds(scene_bounds(&document.scene), self.viewport_pt);
        self.editor = Some(Editor::new());
        self.materials = MaterialsPanel::default();
        self.texture = TextureForm::default();
        self.shadows_preview = None;
        self.shown_path = EditPath::root();
        if let Some(editor) = &mut self.editor {
            editor.set_tool(self.view.tool);
        }
        let title = document.title();
        self.model = Some(document);
        self.solid_marks.clear();
        self.texture_note = None;
        self.show_scene(frame);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        if let Some(path) = loaded_path {
            self.remember_recent(&path);
        }
        self.dirty = true;
        self.start_texture_fetch(ctx);
    }

    /// Add `path` to the recent files and store the list; a failed save is ignored.
    fn remember_recent(&mut self, path: &Path) {
        files::remember_recent(&mut self.recent, self.recent_file.as_deref(), path);
    }

    /// Bring the problem marks up to date with the open model, edit path, selection and
    /// undo state; true when the marks changed and the scene must be uploaded again.
    fn sync_solid_marks(&mut self) -> bool {
        let undo_state = self.undo_state();
        let Some(editor) = self.editor.as_ref() else {
            return false;
        };
        let Some(model) = self
            .model
            .as_ref()
            .and_then(|document| document.kernel.as_ref())
        else {
            return false;
        };
        self.solid_marks
            .update(model, editor.path(), editor.selection(), undo_state)
    }

    /// Upload the current model's scene with the overhang, fit and problem tints, and keep
    /// its texture warnings.
    fn show_scene(&mut self, frame: &eframe::Frame) {
        self.sync_solid_marks();
        let stale = self.fit.as_ref().is_some_and(|fit| {
            let Some(editor) = &self.editor else {
                return true;
            };
            !fit.is_current(editor.path(), editor.selection(), self.undo_state())
        });
        if stale {
            self.fit = None;
        }
        let Some(scene) = self.model.as_ref().map(|document| &document.scene) else {
            self.dirty = true;
            return;
        };
        let overhang = self.view.overhangs.then_some(self.view.overhang_degrees);
        let display = fit_check::display_scene(scene, overhang, self.fit.as_ref());
        let scene = marked_scene(&display, self.solid_marks.marks());
        if let (Some(gpu), Some(state)) = (&mut self.gpu, frame.wgpu_render_state()) {
            gpu.scene = gpu.renderer.upload(&state.device, &state.queue, &scene);
            self.warnings = gpu.scene.warnings.clone();
        }
        self.dirty = true;
    }

    fn undo_state(&self) -> u64 {
        self.editor
            .as_ref()
            .map_or(0, |editor| editor.undo_stack().state())
    }

    /// Rebuild the scene after an editor change and upload it.
    fn refresh_document(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let state = self.undo_state();
        let (path, rest) = self.editor.as_ref().map_or_else(
            || (EditPath::root(), RestView::Faded),
            |editor| {
                let rest = if editor.hide_rest() {
                    RestView::Hidden
                } else {
                    RestView::Faded
                };
                (editor.path().clone(), rest)
            },
        );
        let title = {
            let Some(document) = &mut self.model else {
                return;
            };
            document.refresh_editing(&path, rest);
            document.sync_modified(state);
            self.shown_path = path;
            // Zoom Extents frames what is drawn, not the whole model.
            self.view.bounds = scene_bounds(&document.scene);
            document.title()
        };
        self.show_scene(frame);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        self.dirty = true;
        if std::mem::take(&mut self.paste_textures) {
            self.start_texture_fetch(ctx);
        }
    }

    /// Rebuild the scene when the editor's open path changed without a model edit.
    fn sync_editor_path(&mut self, _ctx: &egui::Context, frame: &eframe::Frame) {
        let Some((path, selection)) = self
            .editor
            .as_ref()
            .map(|editor| (editor.path().clone(), editor.selection().to_vec()))
        else {
            return;
        };
        let stale = self
            .fit
            .as_ref()
            .is_some_and(|fit| !fit.is_current(&path, &selection, self.undo_state()));
        if stale {
            self.fit = None;
        }
        if stale || path != self.shown_path {
            self.show_editor_path(frame);
        }
    }

    /// Redraw for the current open path without rebuilding stats, the title or the
    /// modified flag.
    fn show_editor_path(&mut self, frame: &eframe::Frame) {
        let Some((path, rest)) = self.editor.as_ref().map(|editor| {
            let rest = if editor.hide_rest() {
                RestView::Hidden
            } else {
                RestView::Faded
            };
            (editor.path().clone(), rest)
        }) else {
            return;
        };
        let Some(document) = &mut self.model else {
            return;
        };
        document.show_path(&path, rest);
        self.shown_path = path;
        // Zoom Extents frames what is drawn, not the whole model.
        self.view.bounds = scene_bounds(&document.scene);
        self.show_scene(frame);
        self.dirty = true;
    }

    /// Replace the document with a new, empty one and a default view.
    fn new_document(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let fresh = Fresh::new(&self.print_setup.settings);
        self.fit = None;
        self.fit_note = None;
        self.print_setup.clear_report();
        self.view = fresh.view;
        self.editor = Some(fresh.editor);
        self.materials = MaterialsPanel::default();
        self.texture = TextureForm::default();
        self.shadows_preview = None;
        self.shown_path = EditPath::root();
        self.loading = None;
        self.error = None;
        self.saved = None;
        self.texture_note = None;
        self.confirm = None;
        self.after_save = None;
        self.model = Some(fresh.document);
        self.solid_marks.clear();
        self.show_scene(frame);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(fresh.title));
        self.title_pending = false;
        self.dirty = true;
    }

    fn open_dialog(&mut self, _ctx: &egui::Context, _frame: &eframe::Frame) {
        let dir = files::start_folder(self.model.as_ref().map(|model| model.path.as_path()));
        self.picker.queue(PickRequest::open(OpenMode::Open, dir));
    }

    fn open_import_dialog(&mut self, _ctx: &egui::Context, _frame: &eframe::Frame) {
        let dir = files::start_folder(self.model.as_ref().map(|model| model.path.as_path()));
        self.picker
            .queue(PickRequest::open(OpenMode::Component, dir));
    }

    fn open_models_dialog(&mut self, _ctx: &egui::Context, _frame: &eframe::Frame) {
        let dir = files::start_folder(self.model.as_ref().map(|model| model.path.as_path()));
        self.picker.queue(PickRequest::open(OpenMode::Models, dir));
    }

    /// Open our own dialog for a request the builtin backend could not show.
    fn open_builtin_dialog(&mut self, request: PickRequest) {
        match request.purpose {
            PickPurpose::Open(mode) => {
                self.dialog = Some(OpenDialog::with_mode(request.dir, mode));
            }
            PickPurpose::Save(mode) => {
                self.save_dialog = Some(SaveDialog::with_mode(request.dir, request.name, mode));
            }
        }
    }

    fn open_user_guide(&mut self) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        let message = guide_help::open_guide(
            &guide_help::guide_candidates(exe_dir.as_deref()),
            |path| path.is_file(),
            &SystemBrowser,
        );
        self.export_note = Some(message);
    }

    /// Read `path` as a component source, add it to the open model and start placing it.
    fn import_component_file(&mut self, ctx: &egui::Context, frame: &eframe::Frame, path: &Path) {
        match files::import_component(self.editor.as_mut(), self.model.as_mut(), path) {
            Ok(()) => {
                self.error = None;
                self.refresh_document(ctx, frame);
            }
            Err(message) => self.error = Some(message),
        }
    }

    /// Read the mesh file at `path` with `unit`, add its groups to the open model and redraw.
    fn import_mesh_file(
        &mut self,
        ctx: &egui::Context,
        frame: &eframe::Frame,
        path: &Path,
        unit: MeshUnit,
    ) {
        match files::import_meshes(self.editor.as_mut(), self.model.as_mut(), path, unit) {
            Ok(()) => {
                self.error = None;
                self.refresh_document(ctx, frame);
            }
            Err(message) => self.error = Some(message),
        }
    }

    fn open_save_dialog(&mut self, _ctx: &egui::Context, _frame: &eframe::Frame) {
        let Some(document) = &self.model else {
            return;
        };
        let request = files::save_model_request(&document.path);
        self.picker.queue(request);
    }

    /// Open the save dialog for an export, with a name from the document and the format.
    fn open_export_save_dialog(
        &mut self,
        _ctx: &egui::Context,
        _frame: &eframe::Frame,
        options: ExportOptions,
    ) {
        let Some(document) = &self.model else {
            return;
        };
        let request = files::export_request(&document.path, options);
        self.picker.queue(request);
    }

    /// Write an export with the open document's kernel and the editor's selection.
    fn export_to(&mut self, path: &Path, options: ExportOptions) {
        let Some(document) = &self.model else {
            return;
        };
        let selection = self
            .editor
            .as_ref()
            .map(|editor| editor.selection().to_vec())
            .unwrap_or_default();
        match files::export(document, &selection, &options, path) {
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

    /// Carry out an open request once a path is chosen, from our dialog or the picker.
    fn finish_open(
        &mut self,
        mode: OpenMode,
        path: PathBuf,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        match mode {
            OpenMode::Component => self.import_component_file(ctx, frame, &path),
            OpenMode::Models => {
                if let Some(prompt) =
                    UnitsPrompt::needed(&path, UnitsPurpose::Import, self.mesh_unit)
                {
                    self.units_prompt = Some(prompt);
                } else {
                    self.import_mesh_file(ctx, frame, &path, MeshUnit::default());
                }
            }
            OpenMode::Open => self.request(PendingAction::Open(Some(path)), ctx, frame),
        }
    }

    /// Carry out a save request once a path is chosen, from our dialog or the picker.
    fn finish_save(
        &mut self,
        mode: SaveMode,
        path: PathBuf,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        match mode {
            SaveMode::Model => {
                let state = self.undo_state();
                let result = self
                    .model
                    .as_mut()
                    .map(|document| files::save_as(document, &path, state));
                match result {
                    Some(Ok(written)) => {
                        self.error = None;
                        self.saved = Some(file_name(&written));
                        self.remember_recent(&written);
                        self.saved_now(ctx, frame);
                    }
                    Some(Err(message)) => {
                        self.error = Some(message);
                        self.abandon_after_save();
                    }
                    None => {}
                }
            }
            SaveMode::Export(options) | SaveMode::ExportFolder(options) => {
                self.export_to(&path, options);
            }
            SaveMode::Csv => self.write_cut_list_csv(&path),
            SaveMode::CutLayout => self.write_cut_layout_html(&path),
        }
    }

    /// Save the open document, asking for a file name when it has none (or is a DAE).
    fn save(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.loading.is_some() {
            return;
        }
        if self.model.is_none() {
            return;
        }
        self.error = None;
        self.saved = None;
        let state = self.undo_state();
        let result = self
            .model
            .as_mut()
            .map(|document| files::save(document, state));
        match result {
            Some(Ok(Saved::Written(path))) => {
                self.saved = Some(file_name(&path));
                self.saved_now(ctx, frame);
            }
            Some(Ok(Saved::NeedsName)) => self.open_save_dialog(ctx, frame),
            Some(Err(message)) => {
                self.error = Some(message);
                self.abandon_after_save();
            }
            None => {}
        }
    }

    /// A save succeeded: refresh the title and continue an interrupted open/new/close.
    fn saved_now(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(document) = &self.model {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(document.title()));
        }
        if let Some(action) = self.after_save.take() {
            self.perform(action, ctx, frame);
        }
    }

    /// Whether one of our modal questions is open.
    fn modal_open(&self) -> bool {
        self.confirm.is_some()
            || self.name_prompt.is_some()
            || self.text_dialog.is_some()
            || self.export_dialog.is_some()
            || self.units_prompt.is_some()
            || self.dialog.is_some()
            || self.save_dialog.is_some()
            || self.app_confirm.is_some()
            || self.materials.confirming()
            || self.customize.prompt.is_some()
            || self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.freeform_question().is_some())
            || self.updates.as_ref().is_some_and(UpdateUi::restart_pending)
    }

    /// Ask about unsaved changes first when the document is modified.
    fn request(&mut self, action: PendingAction, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.loading.is_some() {
            return;
        }
        let modified = self.model.as_ref().is_some_and(|model| model.modified);
        if modified {
            self.confirm = Some(action);
        } else {
            self.perform(action, ctx, frame);
        }
    }

    fn perform(&mut self, action: PendingAction, ctx: &egui::Context, frame: &eframe::Frame) {
        match action {
            PendingAction::New => self.new_document(ctx, frame),
            PendingAction::Open(None) => self.open_dialog(ctx, frame),
            PendingAction::Open(Some(path)) => {
                if let Some(prompt) = UnitsPrompt::needed(&path, UnitsPurpose::Open, self.mesh_unit)
                {
                    self.units_prompt = Some(prompt);
                } else {
                    self.start_loading(ctx, path);
                }
            }
            PendingAction::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PendingAction::InstallUpdate => {
                let step = self
                    .updates
                    .as_mut()
                    .map(|updates| updates.after_saved(true))
                    .unwrap_or(Step::Stay);
                self.update_step(step, ctx, frame);
            }
        }
    }

    fn update_step(&mut self, step: Step, ctx: &egui::Context, frame: &eframe::Frame) {
        match step {
            Step::Ask => {}
            Step::Save => {
                self.after_save = Some(PendingAction::InstallUpdate);
                self.save(ctx, frame);
            }
            Step::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Step::Stay | Step::Install => {}
        }
    }

    fn abandon_after_save(&mut self) {
        if matches!(self.after_save, Some(PendingAction::InstallUpdate))
            && let Some(updates) = &mut self.updates
        {
            let _ = updates.after_saved(false);
        }
        self.after_save = None;
    }

    fn cancel_after_save(&mut self) {
        if matches!(self.after_save, Some(PendingAction::InstallUpdate))
            && let Some(updates) = &mut self.updates
        {
            updates.cancel_restart();
        }
        self.after_save = None;
    }

    /// Save from the unsaved-changes question, then continue what was asked for.
    fn save_before(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(action) = self.confirm.take() else {
            return;
        };
        self.after_save = Some(action);
        self.save(ctx, frame);
    }

    fn edit(&mut self, key: input::EditKey, ctx: &egui::Context, frame: &eframe::Frame) {
        let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) else {
            return;
        };
        let Some(model) = document.kernel.as_mut() else {
            return;
        };
        if editor.key(key, model) {
            self.refresh_document(ctx, frame);
        }
    }

    /// Resolve a form material's relative texture path against the document's folder.
    fn resolve_material_texture(&self, mut material: Material) -> Material {
        let Some(texture) = &mut material.texture else {
            return material;
        };
        if Path::new(&texture.path).is_relative() {
            let folder = self
                .model
                .as_ref()
                .and_then(|document| document.path.parent())
                .unwrap_or_else(|| Path::new(""));
            texture.path = resolve_texture_path(&texture.path, folder);
        }
        material
    }

    /// The selected face side the Texture Position panel acts on: exactly one selected
    /// face, with a texture on the side facing the camera.
    fn texture_target(&self, model: &Model) -> Option<(FaceId, Side)> {
        let editor = self.editor.as_ref()?;
        let [Entity::Face(face)] = editor.selection() else {
            return None;
        };
        let face = *face;
        let body = editor.path().body(model)?;
        let transform = editor.path().transform(model)?;
        let plane = model.body(body)?.geometry().face_plane(face)?;
        let camera = self.view.camera;
        let (forward, _, _) = camera.basis();
        let direction = match camera.projection {
            Projection::Perspective => {
                let eye = transform.inverse().transform_point3(camera.eye());
                (plane.point - eye).normalize_or_zero()
            }
            Projection::Parallel => transform
                .inverse()
                .transform_vector3(forward)
                .normalize_or_zero(),
        };
        let side = if direction.dot(plane.normal) > 0.0 {
            Side::Back
        } else {
            Side::Front
        };
        let materials = model.body(body)?.face_materials(face);
        let material = match side {
            Side::Front => materials.front,
            Side::Back => materials.back,
        }?;
        model.material(material)?.texture.as_ref()?;
        Some((face, side))
    }

    /// Apply what the Materials panel asked for.
    fn apply_material_action(
        &mut self,
        action: MaterialAction,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        match action {
            MaterialAction::BrowseLibrary => self.open_library(ctx, Some(LibraryTab::Materials)),
            MaterialAction::Eyedropper => {
                if let Some(editor) = &mut self.editor {
                    editor.arm_eyedropper();
                }
            }
            MaterialAction::CancelEyedropper => {
                if let Some(editor) = &mut self.editor {
                    editor.disarm_eyedropper();
                }
            }
            MaterialAction::Choose(material) => {
                if let Some(editor) = &mut self.editor {
                    editor.set_material(material);
                }
                self.apply(input::Action::SelectTool(Tool::Paint), ctx, frame);
            }
            MaterialAction::Create(material) => {
                let material = self.resolve_material_texture(material);
                let created =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) => editor.create_material(model, material).is_some(),
                            None => false,
                        }
                    } else {
                        false
                    };
                if created {
                    self.refresh_document(ctx, frame);
                }
            }
            MaterialAction::Edit(id, material) => {
                let material = self.resolve_material_texture(material);
                let changed =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) => editor.edit_material(model, id, material),
                            None => false,
                        }
                    } else {
                        false
                    };
                if changed {
                    self.refresh_document(ctx, frame);
                }
            }
            MaterialAction::Purge => {
                let removed =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) => editor.purge_materials(model),
                            None => 0,
                        }
                    } else {
                        0
                    };
                if removed > 0 {
                    self.refresh_document(ctx, frame);
                }
            }
        }
    }

    fn fit_effect(&mut self, effect: Effect, frame: &eframe::Frame) {
        match effect {
            Effect::FitCheck => {
                if self.fit.is_some() {
                    self.fit = None;
                    self.fit_note = None;
                    self.show_scene(frame);
                    return;
                }
                let selection = self
                    .editor
                    .as_ref()
                    .map(|editor| editor.selection().to_vec())
                    .unwrap_or_default();
                let result = if let (Some(editor), Some(document)) = (&self.editor, &self.model) {
                    document.kernel.as_ref().map(|model| {
                        FitCheck::run(
                            model,
                            editor.path(),
                            editor.selection(),
                            self.undo_state(),
                            self.view.clearance_m,
                        )
                    })
                } else {
                    None
                };
                match result {
                    Some(Ok(fit)) => {
                        self.fit = Some(fit);
                        self.fit_note = None;
                        self.show_scene(frame);
                    }
                    Some(Err(message)) => self.fit_note = Some((message, selection)),
                    None => {}
                }
            }
            Effect::RecomputeFit => {
                let recomputed = if let (Some(fit), Some(document)) = (&self.fit, &self.model) {
                    document
                        .kernel
                        .as_ref()
                        .map(|model| fit.recompute(model, self.view.clearance_m))
                } else {
                    None
                };
                if let Some(fit) = recomputed {
                    self.fit = Some(fit);
                    self.show_scene(frame);
                }
            }
            _ => {}
        }
    }

    fn apply(&mut self, action: input::Action, ctx: &egui::Context, frame: &eframe::Frame) {
        self.export_note = None;
        if matches!(
            &action,
            input::Action::New
                | input::Action::Open
                | input::Action::Import
                | input::Action::ExportMesh(_)
                | input::Action::Save
                | input::Action::SaveAs
                | input::Action::OpenRecent(_)
        ) {
            self.texture_note = None;
        }
        if let Some(updates) = &mut self.updates {
            updates.clear_status();
        }
        let selects_tool = matches!(action, input::Action::SelectTool(_));
        let effect = self.view.apply(action, self.viewport_pt);
        if selects_tool {
            if let Some(editor) = &mut self.editor {
                editor.set_tool(self.view.tool);
            }
            self.dirty = true;
        }
        match effect {
            Effect::None => self.dirty = true,
            Effect::New => self.request(PendingAction::New, ctx, frame),
            Effect::OpenDialog => self.request(PendingAction::Open(None), ctx, frame),
            Effect::ImportDialog => {
                if self.model.is_some() {
                    self.open_models_dialog(ctx, frame);
                }
            }
            Effect::ExportDialog(format) => {
                if self.model.is_some() {
                    let options = self
                        .export_options
                        .iter()
                        .find(|options| options.format == format)
                        .copied()
                        .unwrap_or_else(|| ExportOptions::new(format));
                    self.export_dialog = Some(ExportPrompt {
                        dialog: ExportDialog::new(options),
                    });
                }
            }
            Effect::Save => self.save(ctx, frame),
            Effect::SaveAsDialog => self.open_save_dialog(ctx, frame),
            Effect::Edit(key) => self.edit(key, ctx, frame),
            Effect::About => self.about_open = true,
            Effect::UserGuide => self.open_user_guide(),
            Effect::CheckForUpdates => {
                if let Some(updates) = &mut self.updates {
                    updates.open_dialog();
                }
            }
            Effect::ModelInfo => self.model_info_open = true,
            Effect::ToggleShadows => self.reveal_panel(PanelId::Shadows, ctx),
            Effect::TogglePanel(id) => self.reveal_panel(id, ctx),
            Effect::ResetPanels => {
                self.app_confirm = Some(AppConfirm::ResetPanels);
            }
            Effect::OpenRecent(index) => {
                match files::pick_recent(&mut self.recent, self.recent_file.as_deref(), index) {
                    Some(Ok(path)) => self.request(PendingAction::Open(Some(path)), ctx, frame),
                    Some(Err(message)) => self.error = Some(message),
                    None => {}
                }
            }
            Effect::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Effect::ToggleHideRest => {
                if let Some(editor) = &mut self.editor {
                    let hide = !editor.hide_rest();
                    editor.set_hide_rest(hide);
                }
                self.show_editor_path(frame);
            }
            Effect::FitCheck | Effect::RecomputeFit => self.fit_effect(effect, frame),
            Effect::PrintSetup => self.print_setup.open = true,
            Effect::CutList => self.cut_list.open = self.model.is_some(),
            Effect::Stock => self.stock.open = self.model.is_some(),
            Effect::Library => self.open_library(ctx, None),
            Effect::LibraryAt(tab) => self.open_library(ctx, Some(tab)),
            Effect::Text3dDialog => {
                if self.model.is_some() {
                    let dialog = self
                        .text_options
                        .as_ref()
                        .map(TextDialog::from_options)
                        .unwrap_or_default();
                    self.text_dialog = Some(TextPrompt { dialog });
                    self.dirty = true;
                }
            }
            Effect::OffsetByClearance(direction) => {
                let mut note = None;
                let mut changed = 0;
                if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model)
                    && let Some(model) = document.kernel.as_mut()
                    && let Ok(outcome) =
                        editor.offset_instances(model, direction, self.view.clearance_m)
                {
                    changed = outcome.changed;
                    if editor.freeform_question().is_none() {
                        note = Some((
                            outcome.message(),
                            editor.selection().to_vec(),
                            editor.undo_stack().state(),
                        ));
                    }
                }
                self.repair_note = note;
                if changed > 0 {
                    self.refresh_document(ctx, frame);
                }
            }
            Effect::ReuploadScene => {
                self.show_scene(frame);
                self.dirty = true;
            }
            Effect::MakeComponent { group } => {
                self.name_prompt = Some(chrome::NamePrompt::new(group));
            }
            Effect::Explode => {
                let changed =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) => editor.explode_selection(model),
                            None => false,
                        }
                    } else {
                        false
                    };
                if changed {
                    self.refresh_document(ctx, frame);
                }
            }
            Effect::Erase => {
                let changed =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) => editor.erase_selection(model),
                            None => false,
                        }
                    } else {
                        false
                    };
                if changed {
                    self.refresh_document(ctx, frame);
                }
            }
            Effect::Copy => {
                let copied = if let (Some(editor), Some(document)) =
                    (&mut self.editor, &mut self.model)
                    && let Some(model) = document.kernel.as_ref()
                {
                    let count = editor.selection().len();
                    editor.copy(model).then_some(count)
                } else {
                    None
                };
                if let Some(count) = copied {
                    ctx.copy_text(clipboard_text(count, "copied"));
                }
                self.dirty = true;
            }
            Effect::Cut => {
                let (changed, count) =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) => {
                                let count = editor.selection().len();
                                (editor.cut(model), count)
                            }
                            None => (false, 0),
                        }
                    } else {
                        (false, 0)
                    };
                if changed {
                    ctx.copy_text(clipboard_text(count, "cut"));
                    self.refresh_document(ctx, frame);
                } else {
                    self.dirty = true;
                }
            }
            Effect::Paste => {
                let started =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_ref() {
                            Some(model) => editor.paste(model),
                            None => false,
                        }
                    } else {
                        false
                    };
                if started {
                    self.refresh_document(ctx, frame);
                } else {
                    self.dirty = true;
                }
            }
            Effect::Flip(axis) => {
                let changed =
                    if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) {
                        match document.kernel.as_mut() {
                            Some(model) => editor.flip(axis, model),
                            None => false,
                        }
                    } else {
                        false
                    };
                if changed {
                    self.refresh_document(ctx, frame);
                }
            }
        }
    }

    fn track_move_copy_modifier(&mut self, os: Os, events: &[Event], typing: bool) {
        let tool = self.editor.as_ref().map(Editor::tool).unwrap_or_default();
        let toggles = self.move_copy_modifier.feed(os, events, typing, tool);
        for _ in 0..toggles {
            if let Some(editor) = &mut self.editor
                && editor.tool() == Tool::Move
            {
                let on = editor.move_copy();
                editor.set_move_copy(!on);
            }
        }
    }

    /// Keyboard shortcuts and dropped files (window-wide).
    fn global_input(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let (events, dropped) = ctx.input(|i| (i.events.clone(), i.raw.dropped_files.clone()));
        let os = shortcuts::os(ctx);
        self.track_move_copy_modifier(os, &events, ctx.egui_wants_keyboard_input());
        let events = if drydock::app_menu::installed(ctx) {
            let bar = self.native_bar(ctx);
            drydock::native_menu::unowned_events(&bar, events)
        } else {
            events
        };
        if let Some(path) = dropped.into_iter().find_map(|file| {
            let path = file.path();
            (!path.as_os_str().is_empty()).then(|| path.to_path_buf())
        }) {
            self.request(PendingAction::Open(Some(path)), ctx, frame);
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let typing = self
            .editor
            .as_ref()
            .is_some_and(|editor| !editor.typed().is_empty());
        if !typing {
            for action in chrome::clipboard_actions(&events) {
                self.apply(action, ctx, frame);
            }
        }
        let mods = ctx.input(|i| shortcuts::shortcut_modifiers(os, i.modifiers));
        if !mods.ctrl && !mods.alt {
            for text in events.iter().filter_map(|event| match event {
                Event::Text(text) => Some(text.clone()),
                _ => None,
            }) {
                if let Some(editor) = &mut self.editor {
                    editor.text(&text);
                }
            }
        }
        for event in events {
            if let Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = event
            {
                let mods = shortcuts::shortcut_modifiers(os, modifiers);
                let action = input::key(key.name(), mods);
                let Some(action) = action else {
                    continue;
                };
                let typing = self
                    .editor
                    .as_ref()
                    .is_some_and(|editor| !editor.typed().is_empty());
                let editor_key = matches!(
                    action,
                    input::Action::Edit(
                        input::EditKey::Enter
                            | input::EditKey::Cancel
                            | input::EditKey::Backspace
                            | input::EditKey::Undo
                            | input::EditKey::Redo
                            | input::EditKey::Lock(_)
                    )
                );
                if typing && !editor_key {
                    continue;
                }
                self.apply(action, ctx, frame);
            }
        }
    }

    /// Mouse input over the viewport rectangle.
    fn viewport_input(
        &mut self,
        ctx: &egui::Context,
        frame: &eframe::Frame,
        ui: &egui::Ui,
        rect: Rect,
        response: &egui::Response,
    ) {
        let ndc = |p: Pos2| {
            DVec2::new(
                f64::from((p.x - rect.left()) / rect.width()) * 2.0 - 1.0,
                1.0 - f64::from((p.y - rect.top()) / rect.height()) * 2.0,
            )
        };
        let local = |p: Pos2| DVec2::new(f64::from(p.x - rect.left()), f64::from(p.y - rect.top()));
        let tool = self.editor.as_ref().map(Editor::tool);
        let os = shortcuts::os(ctx);
        let (mods, press_origin, events) = ui.input(|i| {
            let mods = match tool {
                Some(tool) => shortcuts::tool_modifiers(os, tool, i.modifiers),
                None => shortcuts::shortcut_modifiers(os, i.modifiers),
            };
            (mods, i.pointer.press_origin(), i.events.clone())
        });
        let armed = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.eyedropper_armed());
        let left_tool = tool.and_then(|tool| input::left_button_tool(tool, armed));
        if response.contains_pointer() && armed {
            ui.ctx().set_cursor_image(None);
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        } else if response.contains_pointer() {
            let grip = self
                .editor
                .as_ref()
                .and_then(|editor| {
                    self.model
                        .as_ref()
                        .and_then(|document| document.kernel.as_ref())
                        .and_then(|model| editor.texture_handles(model))
                })
                .and_then(|handles| handles.held.or(handles.hover))
                .map(|grip| grip.cursor());
            let middle_down = ui.input(|i| i.pointer.middle_down());
            if let Some(tool) = tool {
                cursor_set::apply(ui.ctx(), tool, grip, middle_down, mods.shift);
            }
        } else {
            ui.ctx().set_cursor_image(None);
        }
        for (egui_button, button) in [
            (PointerButton::Primary, Button::Left),
            (PointerButton::Middle, Button::Middle),
            (PointerButton::Secondary, Button::Right),
        ] {
            if response.drag_started_by(egui_button)
                && let Some(origin) = press_origin.or(response.interact_pointer_pos())
            {
                self.drag_start_ndc = ndc(origin);
                let mut grabbed_texture = false;
                if egui_button == PointerButton::Primary && self.texture_handles_showing() {
                    let view = EditorViewport {
                        camera: self.view.camera,
                        size_px: (f64::from(rect.width()), f64::from(rect.height())),
                    };
                    if self.editor_click(&view, local(origin), mods, 1) {
                        self.refresh_document(ctx, frame);
                    }
                    grabbed_texture = self.texture_grip_held();
                }
                let orbits = match button {
                    Button::Middle => !mods.shift,
                    Button::Left => left_tool == Some(Tool::Orbit) && !mods.shift,
                    Button::Right => false,
                };
                if orbits && !grabbed_texture {
                    let view = EditorViewport {
                        camera: self.view.camera,
                        size_px: (f64::from(rect.width()), f64::from(rect.height())),
                    };
                    let (ray_origin, ray_dir) = view.ray(local(origin));
                    self.view.pivot = self
                        .model
                        .as_ref()
                        .and_then(|document| document.scene.raycast(ray_origin, ray_dir))
                        .or_else(|| self.view.camera.ground_pivot(ray_origin, ray_dir));
                }
                if egui_button == PointerButton::Primary && !grabbed_texture {
                    // Only a Select drag is a box; an Orbit drag must not leave a start behind.
                    self.drag_start_px = (left_tool == Some(Tool::Select)).then(|| local(origin));
                    if left_tool == Some(Tool::Zoom) {
                        let size = (f64::from(rect.width()), f64::from(rect.height()));
                        self.view.zoom_pivot = zoom_pivot_at(
                            &self.view.camera,
                            self.model.as_ref().map(|document| &document.scene),
                            size,
                            local(origin),
                        );
                    }
                    if left_tool == Some(Tool::Scale) {
                        let view = EditorViewport {
                            camera: self.view.camera,
                            size_px: (f64::from(rect.width()), f64::from(rect.height())),
                        };
                        if self.editor_click(&view, local(origin), mods, 1) {
                            self.refresh_document(ctx, frame);
                        }
                    }
                }
            }
            if response.dragged_by(egui_button) {
                let texture_drag =
                    egui_button == PointerButton::Primary && self.texture_grip_held();
                let sampling = button == Button::Left && armed;
                if !texture_drag && !sampling {
                    let delta = response.drag_delta();
                    let delta = DVec2::new(f64::from(delta.x), f64::from(delta.y));
                    if let Some(action) =
                        input::drag(self.view.tool, button, mods, delta, self.drag_start_ndc)
                    {
                        self.apply(action, ctx, frame);
                    }
                }
            }
        }
        if response.drag_stopped() {
            self.view.pivot = None;
            self.view.zoom_pivot = None;
        }
        if let Some(cursor) = response.hover_pos() {
            let mut lines = 0.0;
            let mut through = 0.0;
            for event in events {
                if let Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } = event
                {
                    let notches = match unit {
                        MouseWheelUnit::Line => f64::from(delta.y),
                        MouseWheelUnit::Point => f64::from(delta.y) / POINTS_PER_SCROLL_LINE,
                        MouseWheelUnit::Page => f64::from(delta.y) * 3.0,
                    };
                    if modifiers.command {
                        through += notches;
                    } else {
                        lines += notches;
                    }
                }
            }
            if lines != 0.0 || through != 0.0 {
                let size = (f64::from(rect.width()), f64::from(rect.height()));
                let scene = self.model.as_ref().map(|document| &document.scene);
                if lines != 0.0 {
                    self.view.scroll_zoom(lines, local(cursor), scene, size);
                }
                if through != 0.0 {
                    self.view
                        .scroll_through(through, local(cursor), scene, size);
                }
                self.dirty = true;
            }
        }
        let Some(tool) = tool else {
            return;
        };
        if tool == Tool::Tape
            && let Some(editor) = &mut self.editor
        {
            editor.set_point_guides(mods.ctrl);
        }
        let drawing = matches!(
            tool,
            Tool::Select
                | Tool::Line
                | Tool::Rectangle
                | Tool::Circle
                | Tool::Arc
                | Tool::Arc3
                | Tool::Board
                | Tool::Panel
                | Tool::PushPull
                | Tool::Offset
                | Tool::Rotate
                | Tool::Move
                | Tool::Scale
                | Tool::Tape
                | Tool::Erase
                | Tool::Paint
                | Tool::FollowMe
        );
        if !drawing && !armed {
            return;
        }
        let view = EditorViewport {
            camera: self.view.camera,
            size_px: (f64::from(rect.width()), f64::from(rect.height())),
        };
        let cursor = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());
        if let Some(cursor) = cursor {
            self.editor_pointer_move(&view, local(cursor), mods);
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            if self.texture_grip_held() {
                if let Some(end) = cursor
                    && self.editor_click(&view, local(end), mods, 1)
                {
                    self.refresh_document(ctx, frame);
                }
                self.drag_start_px = None;
            } else if left_tool == Some(Tool::Select) {
                if let (Some(start), Some(end)) = (
                    self.drag_start_px.take(),
                    response.interact_pointer_pos().map(local),
                ) {
                    self.editor_box_select(&view, start, end, mods);
                }
            } else if left_tool == Some(Tool::Scale) {
                // A typed amount may have finished the drag while the button was still down.
                if self.editor.as_ref().is_some_and(Editor::scale_dragging)
                    && let Some(end) = cursor
                    && self.editor_click(&view, local(end), mods, 1)
                {
                    self.refresh_document(ctx, frame);
                }
                self.drag_start_px = None;
            } else {
                self.drag_start_px = None;
            }
        }
        let count = if response.triple_clicked_by(PointerButton::Primary) {
            3
        } else if response.double_clicked_by(PointerButton::Primary) {
            2
        } else if response.clicked_by(PointerButton::Primary) {
            1
        } else {
            0
        };
        if count > 0
            && let Some(cursor) = response.interact_pointer_pos()
            && self.editor_click(&view, local(cursor), mods, count)
        {
            self.refresh_document(ctx, frame);
        }
    }

    fn editor_pointer_move(&mut self, view: &EditorViewport, cursor: DVec2, mods: Modifiers) {
        let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) else {
            return;
        };
        let Some(model) = document.kernel.as_mut() else {
            return;
        };
        editor.pointer_move(model, view, cursor, mods);
    }

    fn editor_click(
        &mut self,
        view: &EditorViewport,
        cursor: DVec2,
        mods: Modifiers,
        count: u32,
    ) -> bool {
        let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model) else {
            return false;
        };
        let Some(model) = document.kernel.as_mut() else {
            return false;
        };
        let pasting = editor.pasting();
        let changed = editor.click(model, view, cursor, mods, count);
        if changed && pasting && !editor.pasting() {
            self.paste_textures = true;
        }
        changed
    }

    fn texture_handles_showing(&self) -> bool {
        let (Some(editor), Some(document)) = (&self.editor, &self.model) else {
            return false;
        };
        document
            .kernel
            .as_ref()
            .is_some_and(|model| editor.texture_handles(model).is_some())
    }

    fn texture_grip_held(&self) -> bool {
        let (Some(editor), Some(document)) = (&self.editor, &self.model) else {
            return false;
        };
        document.kernel.as_ref().is_some_and(|model| {
            editor
                .texture_handles(model)
                .is_some_and(|h| h.held.is_some())
        })
    }

    fn editor_box_select(
        &mut self,
        view: &EditorViewport,
        start: DVec2,
        end: DVec2,
        mods: Modifiers,
    ) {
        let (Some(editor), Some(document)) = (&mut self.editor, &self.model) else {
            return;
        };
        let Some(model) = document.kernel.as_ref() else {
            return;
        };
        editor.box_select(model, view, start, end, mods);
    }

    fn menu_state(&self) -> MenuState<'_> {
        MenuState {
            undo: self
                .editor
                .as_ref()
                .and_then(|editor| editor.undo_stack().undo_label()),
            redo: self
                .editor
                .as_ref()
                .and_then(|editor| editor.undo_stack().redo_label()),
            parallel: self.view.camera.projection == Projection::Parallel,
            has_selection: self
                .editor
                .as_ref()
                .is_some_and(|editor| !editor.selection().is_empty()),
            has_clipboard: self
                .editor
                .as_ref()
                .and_then(Editor::clipboard)
                .is_some_and(|clipboard| !clipboard.is_empty()),
            can_explode: self.editor.as_ref().is_some_and(|editor| {
                matches!(
                    editor.selection(),
                    [drydock_kernel::select::Entity::Instance(_)]
                )
            }),
            hide_rest: self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.hide_rest()),
            axes: self.view.axes,
            overhangs: self.view.overhangs,
            fit_check: self.fit.is_some(),
            can_fit_check: self
                .editor
                .as_ref()
                .and_then(|editor| selected_pair(editor.selection()))
                .is_some(),
            can_offset: self
                .editor
                .as_ref()
                .is_some_and(|editor| !selected_instances(editor.selection()).is_empty()),
            can_text: self
                .model
                .as_ref()
                .is_some_and(|document| document.kernel.is_some()),
            can_export: self
                .model
                .as_ref()
                .and_then(|d| d.kernel.as_ref())
                .is_some_and(mesh_export::can_export),
            update_channel: self.updates.as_ref().is_some_and(UpdateUi::has_channel),
            shadows: self.dock.is_open(PanelId::Shadows),
            entity_info: self.dock.is_open(PanelId::EntityInfo),
            materials: self.dock.is_open(PanelId::Materials),
            components: self.dock.is_open(PanelId::Components),
            tags: self.dock.is_open(PanelId::Tags),
            texture_position: self.dock.is_open(PanelId::TexturePosition),
            recent: self.recent.paths(),
            tool: self.view.tool,
        }
    }

    fn apply_menu_outcome(
        &mut self,
        outcome: chrome::MenuOutcome,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        if outcome.toolbars_changed {
            self.save_toolbars();
        }
        if outcome.customize_toolbars {
            self.customize_open = true;
        }
        if outcome.reset_toolbars {
            self.app_confirm = Some(AppConfirm::ResetToolbars);
        }
        if let Some(action) = outcome.action {
            self.apply(action, ctx, frame);
        }
    }

    fn native_model(&self) -> drydock::menu_model::MenuModel {
        drydock::menu_model::menu_model(
            &self.menu_state(),
            Some(&self.toolbars),
            drydock::menu_model::MenuPlatform {
                app_menu_installed: true,
                updates_supported: drydock::update_ui::supported(),
            },
        )
    }

    fn native_context(&self, ctx: &egui::Context) -> drydock::native_menu::NativeContext {
        drydock::native_menu::NativeContext {
            modal: self.modal_open() || self.picker.is_busy(),
            text_focus: drydock::native_menu::text_focus(ctx),
            typing: self
                .editor
                .as_ref()
                .is_some_and(|editor| !editor.typed().is_empty()),
        }
    }

    fn native_bar(&self, ctx: &egui::Context) -> drydock::native_menu::NativeMenuBar {
        let model = self.native_model();
        drydock::native_menu::native_menus(
            &model,
            drydock::update_ui::supported(),
            self.native_context(ctx),
        )
    }

    #[cfg(target_os = "macos")]
    fn poll_native_menu(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let chosen = self
            .native_menu
            .as_ref()
            .map(|menu| menu.poll())
            .unwrap_or_default();
        for id in chosen {
            let choice = {
                let model = self.native_model();
                let context = self.native_context(ctx);
                drydock::native_menu::choose(&id, &model, drydock::update_ui::supported(), context)
            };
            match choice {
                drydock::native_menu::Choice::Nothing => {}
                drydock::native_menu::Choice::Text(command) => {
                    drydock::native_menu::queue_text_command(ctx, command);
                }
                drydock::native_menu::Choice::Command(command) => {
                    let outcome = drydock::menu_model::apply(command, Some(&mut self.toolbars));
                    self.apply_menu_outcome(outcome, ctx, frame);
                }
            }
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let current = self
            .model
            .as_ref()
            .filter(|document| !document.untitled)
            .map(|document| document.path.as_path());
        let busy = self.modal_open()
            || self.picker.is_busy()
            || self.loading.is_some()
            || self.after_save.is_some()
            || self.allow_close;
        match self.open_files.next(busy, current) {
            Some(OpenFilesStep::Raise) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Some(OpenFilesStep::Open(path)) => {
                self.request(PendingAction::Open(Some(path)), ctx, frame);
            }
            None => {}
        }
        if self.open_files.is_waiting() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        drydock::native_menu::viewport_pass(ui.ctx());
        let ctx = ui.ctx().clone();
        let modal_open = self.modal_open();
        let may_start_picker = self.modal_gate.frame(modal_open);
        if let Some((started, request)) =
            self.picker
                .start_queued(&ctx, Some(frame), may_start_picker)
            && started == Started::Builtin
        {
            self.open_builtin_dialog(request);
        }
        if self.title_pending {
            if let Some(document) = &self.model {
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(document.title()));
            }
            self.title_pending = false;
        }
        let background = self
            .model
            .as_ref()
            .and_then(|document| document.kernel.as_ref())
            .map(Model::background);
        if look::apply_model_style(&mut self.style, background.as_ref()) {
            self.dirty = true;
        }
        let installing = self.updates.as_ref().is_some_and(UpdateUi::installing);
        if installing && ctx.input(|input| input.viewport().close_requested()) {
            // Quitting now could leave no app behind; the install ends by itself.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if ctx.input(|input| input.viewport().close_requested()) && !self.allow_close {
            let modified = self.model.as_ref().is_some_and(|model| model.modified);
            if modified {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.confirm.is_none()
                    && !self.picker.is_busy()
                    && self.dialog.is_none()
                    && self.save_dialog.is_none()
                {
                    self.confirm = Some(PendingAction::Close);
                }
            } else {
                self.allow_close = true;
            }
        }
        self.poll_loading(&ctx, frame);
        self.poll_texture_job(&ctx, frame);
        self.print_setup.sync_report(self.editor.as_ref());
        #[cfg(target_os = "macos")]
        self.poll_native_menu(&ctx, frame);

        {
            let mut toolbars = std::mem::take(&mut self.toolbars);
            let outcome = drydock::native_menu::menu_panel(ui, &self.menu_state(), &mut toolbars);
            self.toolbars = toolbars;
            self.apply_menu_outcome(outcome, &ctx, frame);
        }
        let toolbar_events = self.draw_toolbars(ui);
        for event in toolbar_events {
            match event {
                ToolbarEvent::Select(tool) => {
                    self.apply(input::Action::SelectTool(tool), &ctx, frame);
                }
                ToolbarEvent::Dropped { index, pos } => {
                    match toolbars::drop_target(pos, ctx.content_rect()) {
                        Some(edge) => {
                            let rects = toolbars::edge_rects(
                                &self.toolbars,
                                &self.toolbar_rects,
                                index,
                                edge,
                            );
                            let position = toolbars::insertion_index(edge, &rects, pos);
                            self.toolbars.dock(index, edge, position);
                        }
                        None => self.toolbars.float(index, pos.x, pos.y),
                    }
                    self.save_toolbars();
                }
            }
        }

        self.draw_panels(ui, &ctx, frame);

        let dialog_open = self.picker.is_busy()
            || self.dialog.is_some()
            || self.units_prompt.is_some()
            || self.export_dialog.is_some()
            || self.text_dialog.is_some()
            || self.save_dialog.is_some()
            || self.confirm.is_some()
            || self.app_confirm.is_some()
            || self.name_prompt.is_some()
            || self.materials.confirming()
            || self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.freeform_question().is_some())
            || self.updates.as_ref().is_some_and(UpdateUi::restart_pending);
        if !dialog_open {
            self.global_input(&ctx, frame);
            self.sync_editor_path(&ctx, frame);
            if self.sync_solid_marks() {
                self.show_scene(frame);
            }
        }
        let mut sun_changed = false;
        if let (Some(editor), Some(document)) = (&mut self.editor, &mut self.model)
            && let Some(model) = document.kernel.as_mut()
            && self.sun_windows.show(&ctx, model, editor)
        {
            sun_changed = true;
        }
        if sun_changed {
            self.refresh_document(&ctx, frame);
        }
        let sun = if let Some(model) = self
            .model
            .as_ref()
            .and_then(|document| document.kernel.as_ref())
        {
            match self.shadows_preview {
                Some(settings) => shading::sun_light_for(&model.geolocation(), &settings),
                None => self.sun_windows.sun_light(model),
            }
        } else {
            None
        };
        if shading::update_style(&mut self.style, sun) {
            self.dirty = true;
        }
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui, frame));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            self.viewport_pt = (f64::from(rect.width()), f64::from(rect.height()));
            if !dialog_open {
                self.viewport_input(&ctx, frame, ui, rect, &response);
                self.sync_editor_path(&ctx, frame);
                if self.sync_solid_marks() {
                    self.show_scene(frame);
                }
            }
            self.paint_viewport(ui, frame, rect);
            self.paint_overlays(ui, rect);
            if !dialog_open && self.library_hint.visible(self.model.is_some()) {
                match library_hint::hint_ui(&ctx, rect) {
                    Some(HintChoice::Open) => {
                        self.library_hint.mark_seen();
                        self.apply(input::Action::Library, &ctx, frame);
                    }
                    Some(HintChoice::Dismiss) => self.library_hint.mark_seen(),
                    None => {}
                }
            }
        });
        self.show_windows(&ctx, frame, modal_open);
        #[cfg(target_os = "macos")]
        if self.native_menu.is_some() {
            let bar = self.native_bar(&ctx);
            if let Some(menu) = &mut self.native_menu {
                menu.sync(bar);
            }
        }
        if self.picker.has_queued() {
            ctx.request_repaint();
        }
    }
}

/// The export dialog waiting for its options.
struct ExportPrompt {
    dialog: ExportDialog,
}

/// The 3D Text dialog waiting for its options.
struct TextPrompt {
    dialog: TextDialog,
}

/// What the user asked for that may need the document saved first.
#[derive(Clone, Debug)]
enum PendingAction {
    New,
    Open(Option<PathBuf>),
    Close,
    /// Continue the update restart after the document was saved.
    InstallUpdate,
}

/// A destructive app-level action waiting for confirmation (`docs/specs/m6-confirm.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppConfirm {
    ResetToolbars,
    ResetPanels,
}

/// Whether the first frame should send the fresh document's title. A `DRYDOCK_OPEN_DIALOG` test
/// hook (About, Shadows, Geolocation, Model Info, Customize Toolbars) keeps the window at its bare creation title so the
/// real-window tests can find it next to the dialog.
fn startup_title_pending(dialog_hook: bool) -> bool {
    !dialog_hook
}

/// Short text for the system clipboard after a Copy or Cut, so the next Ctrl+V arrives.
fn clipboard_text(count: usize, verb: &str) -> String {
    if count == 1 {
        format!("Drydock: 1 item {verb}")
    } else {
        format!("Drydock: {count} items {verb}")
    }
}

#[cfg(test)]
mod tests {
    use super::startup_title_pending;

    #[test]
    fn the_first_frame_titles_the_fresh_document_unless_a_dialog_hook_is_on() {
        assert!(startup_title_pending(false));
        assert!(!startup_title_pending(true));
    }
}
