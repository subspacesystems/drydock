// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Library window: search, a category tree per kind, result rows and the actions that put
//! a component, a material or a stock item into the model (`docs/specs/m14-library-panel.md`).
//!
//! All library work (listing, categories, fetching an item) runs on worker threads; the window
//! only starts jobs and, once per frame, collects what finished with [`LibraryPanel::poll`].
//! Putting a fetched item into the model happens on the UI thread, in [`apply_fetched`].
//!
//! Not registered in `lib.rs` yet: the worker adds `pub mod library_panel;` (after
//! `library_source`, which `m14-library-source` adds).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use drydock_kernel::meta::Source;
use drydock_kernel::model::Model;
use drydock_kernel::stock_items::StockItem;
use drydock_library::{CategoryTree, Kind};
use eframe::egui;

use crate::dialog::{
    DialogWindow, dialog_viewport_id, dialog_window, field_label, focus_when_window_active,
};
use crate::editor::Editor;
use crate::library_source::{LibraryEntry, LibraryMaterial, LibrarySource, entry_id};
use crate::library_thumbs::ThumbCache;
use crate::model_source::{SourceEntry, SourceFormat, fetch_component};

/// The three kinds of item the window browses, in the order of its tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LibraryTab {
    #[default]
    Components,
    Materials,
    Stock,
}

impl LibraryTab {
    pub const ALL: [LibraryTab; 3] = [
        LibraryTab::Components,
        LibraryTab::Materials,
        LibraryTab::Stock,
    ];

    /// The library kind the tab lists: `Component`, `Material`, `Stock`.
    pub fn kind(self) -> Kind {
        match self {
            LibraryTab::Components => Kind::Component,
            LibraryTab::Materials => Kind::Material,
            LibraryTab::Stock => Kind::Stock,
        }
    }

    /// The tab's text: `Components`, `Materials`, `Stock`.
    pub fn label(self) -> &'static str {
        match self {
            LibraryTab::Components => "Components",
            LibraryTab::Materials => "Materials",
            LibraryTab::Stock => "Stock",
        }
    }
}

/// One line of the category list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryRow {
    /// The node's path: its ancestors' names and its own joined with `/`, such as
    /// `Hardware/Hinges`. What goes into a search's `category`.
    pub path: String,
    /// The node's own name.
    pub name: String,
    /// 0 for a top-level node.
    pub depth: usize,
    /// The node's item count (it includes the nodes below).
    pub count: u64,
}

/// The tree flattened depth first, each parent before its children, siblings in the order
/// the library gave them.
pub fn category_rows(tree: &CategoryTree) -> Vec<CategoryRow> {
    fn walk(
        nodes: &[drydock_library::CategoryNode],
        parent: &str,
        depth: usize,
        out: &mut Vec<CategoryRow>,
    ) {
        for node in nodes {
            let path = if parent.is_empty() {
                node.name.clone()
            } else {
                format!("{parent}/{}", node.name)
            };
            out.push(CategoryRow {
                path: path.clone(),
                name: node.name.clone(),
                depth,
                count: node.count,
            });
            walk(&node.children, &path, depth + 1, out);
        }
    }
    let mut rows = Vec::new();
    walk(&tree.categories, "", 0, &mut rows);
    rows
}

/// What a finished search holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    /// The items found, in the library's order (`LibrarySource::search`).
    pub entries: Vec<LibraryEntry>,
    /// The category list for the tab's kind (the whole tree, whatever the search text).
    /// Empty when the library has none or the call failed.
    pub categories: Vec<CategoryRow>,
    /// Some answer came from the cache because the library was not reached.
    pub offline: bool,
    /// More pages were left unread (`MAX_LIST_PAGES`).
    pub truncated: bool,
    /// The library's title (`LibrarySource::title`) when known.
    pub title: Option<String>,
}

/// An item fetched and checked, ready to go into the model on the UI thread.
#[derive(Clone, Debug)]
pub enum Fetched {
    /// A component: its model (boxed: it is large), the definition name and the `source`
    /// record.
    Component {
        model: Box<Model>,
        name: String,
        from: Source,
    },
    /// A material; `apply` paints the selection with it as well as adding it.
    Material {
        material: LibraryMaterial,
        apply: bool,
    },
    /// A stock item (its `source` is set).
    Stock { item: StockItem },
}

/// What a worker thread sends back (private: [`LibraryPanel::poll`] turns it into state).
#[allow(dead_code)]
enum Reply {
    Search {
        serial: u64,
        result: Result<Listing, String>,
    },
    Fetch {
        /// Boxed: a fetched item is much larger than a search reply.
        result: Box<Result<Fetched, String>>,
    },
}

/// The window's state. Everything that touches the library runs on a thread this starts.
#[allow(dead_code)]
pub struct LibraryPanel {
    /// The window is showing.
    pub open: bool,
    pub tab: LibraryTab,
    /// The search text as typed (sent trimmed).
    pub query: String,
    /// The selected category path; empty = all.
    pub category: String,
    /// Index into `listing().entries` of the selected row.
    pub selected: Option<usize>,
    /// The message after the last action (`Inserted Euro hinge 35 mm`); shown under the
    /// results. The app sets it from [`apply_fetched`].
    pub status: Option<String>,
    source: Option<Arc<LibrarySource>>,
    listing: Option<Listing>,
    error: Option<String>,
    /// Number of the newest search; replies of older ones are dropped.
    serial: u64,
    searching: bool,
    /// A search reached the library (was not offline) since the last `take_reached`.
    reached: bool,
    /// The title of the item being fetched.
    fetching: Option<String>,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
    thumbs: ThumbCache,
}

impl LibraryPanel {
    /// A closed panel on the Components tab with no listing. `source` is `None` when the app
    /// could not make one (no cache folder). Sends no request and starts no thread.
    pub fn new(source: Option<Arc<LibrarySource>>) -> LibraryPanel {
        let (tx, rx) = std::sync::mpsc::channel();
        LibraryPanel {
            open: false,
            tab: LibraryTab::default(),
            query: String::new(),
            category: String::new(),
            selected: None,
            status: None,
            source,
            listing: None,
            error: None,
            serial: 0,
            searching: false,
            reached: false,
            fetching: None,
            tx,
            rx,
            thumbs: ThumbCache::new(),
        }
    }

    /// The library source this panel uses, if any.
    pub fn source(&self) -> Option<Arc<LibrarySource>> {
        self.source.clone()
    }

    /// True once after a search that reached the library (the listing was not offline).
    pub fn take_reached(&mut self) -> bool {
        std::mem::replace(&mut self.reached, false)
    }

    /// The window's thumbnails: textures by blob hash, decoded on worker threads (see
    /// [`ThumbCache`]). Switching tabs does not clear it.
    pub fn thumbs(&self) -> &ThumbCache {
        &self.thumbs
    }

    /// A search or a fetch is running, or finished but not yet taken by `poll`.
    pub fn busy(&self) -> bool {
        self.searching || self.fetching.is_some()
    }

    /// The newest finished search's result; kept while the next one runs, `None` before the
    /// first and after a failed one.
    pub fn listing(&self) -> Option<&Listing> {
        self.listing.as_ref()
    }

    /// The last failure (a search or a fetch), one line; cleared when the next job starts.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Show `message` as the error (the app uses it for a failed `apply_fetched`).
    pub fn set_error(&mut self, message: &str) {
        self.error = Some(message.to_string());
    }

    /// Start a search for the current tab, `query` (trimmed) and `category` on a worker thread
    /// and return at once; it also reads the tab's category tree. A search still running is
    /// superseded: its result is dropped. Clears `selected`, `status` and `error`. Does nothing
    /// but set `error` ("The library is not available") when there is no source. The thread
    /// calls [`request_library_repaint`] when it is done.
    pub fn search(&mut self, ctx: &egui::Context) {
        self.thumbs.retry_failed();
        self.reached = false;
        let Some(source) = self.source.clone() else {
            self.error = Some("The library is not available".to_string());
            return;
        };
        self.serial += 1;
        let serial = self.serial;
        self.searching = true;
        self.selected = None;
        self.status = None;
        self.error = None;
        let query = self.query.trim().to_string();
        let kind = self.tab.kind();
        let category = self.category.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result: Result<Listing, String> = (|| {
                let found = source.search(&query, kind.clone(), &category)?;
                let (categories, tree_offline) = match source.category_tree(kind) {
                    Ok((tree, offline)) => (category_rows(&tree), offline),
                    Err(_) => (Vec::new(), false),
                };
                Ok(Listing {
                    entries: found.entries,
                    categories,
                    offline: found.offline || tree_offline,
                    truncated: found.truncated,
                    title: None,
                })
            })();
            let _ = tx.send(Reply::Search { serial, result });
            request_library_repaint(&ctx);
        });
    }

    /// Switch to `tab`: `category` and `selected` are cleared, `query` is kept, then `search`.
    /// The same tab again still searches.
    pub fn set_tab(&mut self, ctx: &egui::Context, tab: LibraryTab) {
        self.tab = tab;
        self.category.clear();
        self.selected = None;
        self.search(ctx);
    }

    /// Select the category `path` (empty = all) and `search`.
    pub fn set_category(&mut self, ctx: &egui::Context, path: &str) {
        self.category = path.to_string();
        self.search(ctx);
    }

    /// Start fetching `listing().entries[index]` on a worker thread: a component through
    /// `fetch_component`, a material through `fetch_material` (`apply` says whether the
    /// selection is painted), a stock item through `fetch_stock` (`apply` is ignored).
    /// Does nothing when `index` is out of range or a fetch is already running. Clears
    /// `status` and `error`.
    pub fn fetch(&mut self, ctx: &egui::Context, index: usize, apply: bool) {
        if self.fetching.is_some() {
            return;
        }
        let Some(entry) = self
            .listing
            .as_ref()
            .and_then(|listing| listing.entries.get(index))
            .cloned()
        else {
            return;
        };
        let Some(source) = self.source.clone() else {
            return;
        };
        self.status = None;
        self.error = None;
        self.fetching = Some(entry.title.clone());
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let kind = self.tab.kind();
        std::thread::spawn(move || {
            let result: Result<Fetched, String> = match kind {
                Kind::Component => {
                    let source_entry = SourceEntry {
                        id: entry_id(&entry.item, entry.version),
                        title: entry.title.clone(),
                        format: Some(SourceFormat::Native),
                    };
                    match fetch_component(source.as_ref(), &source_entry) {
                        Ok((model, _)) => match source.source_of(&source_entry) {
                            Some(from) => Ok(Fetched::Component {
                                model: Box::new(model),
                                name: entry.title.clone(),
                                from,
                            }),
                            None => Err("Library: bad entry id".to_string()),
                        },
                        Err(error) => Err(error),
                    }
                }
                Kind::Material => source
                    .fetch_material(&entry)
                    .map(|material| Fetched::Material { material, apply }),
                Kind::Stock => source
                    .fetch_stock(&entry)
                    .map(|item| Fetched::Stock { item }),
                Kind::Other(_) => Err(format!(
                    "Library: {} is not an item this window can use",
                    entry.title
                )),
            };
            let _ = tx.send(Reply::Fetch {
                result: Box::new(result),
            });
            request_library_repaint(&ctx);
        });
    }

    /// Take everything the workers have finished since the last call (never blocks). A search
    /// reply with the newest serial replaces `listing` (success, with `error` cleared) or
    /// clears it and sets `error` (failure); older replies are dropped. A fetch reply is
    /// returned (success) or sets `error` (failure, the listing stays). Returns the fetched
    /// items in the order they finished.
    pub fn poll(&mut self) -> Vec<Fetched> {
        let mut fetched = Vec::new();
        while let Ok(reply) = self.rx.try_recv() {
            match reply {
                Reply::Search { serial, result } => {
                    if serial != self.serial {
                        continue;
                    }
                    self.searching = false;
                    match result {
                        Ok(listing) => {
                            if !listing.offline {
                                self.reached = true;
                            }
                            self.listing = Some(listing);
                            self.error = None;
                        }
                        Err(error) => {
                            self.listing = None;
                            self.error = Some(error);
                        }
                    }
                }
                Reply::Fetch { result } => {
                    self.fetching = None;
                    match *result {
                        Ok(item) => fetched.push(item),
                        Err(error) => self.error = Some(error),
                    }
                }
            }
        }
        fetched
    }
}

/// The results pane's header: what is listed and how many. See the spec for the exact text.
pub fn results_header(_tab: LibraryTab, _category: &str, _query: &str, _count: usize) -> String {
    unimplemented!("m14-library-panel-layout")
}

impl LibraryPanel {
    /// The header of the current listing (`results_header` with the category and query the
    /// listing was made for); `None` before the first listing.
    pub fn header(&self) -> Option<String> {
        unimplemented!("m14-library-panel-layout")
    }

    /// The library's title from the newest listing, when known.
    pub fn library_title(&self) -> Option<String> {
        unimplemented!("m14-library-panel-layout")
    }

    /// Select the entry at `index` (`None` clears the selection) and, for a new selection,
    /// start loading its details on a worker thread (`LibrarySource::details`).
    pub fn select(&mut self, _ctx: &egui::Context, _index: Option<usize>) {
        unimplemented!("m14-library-panel-layout")
    }

    /// The details of the selected entry once loaded; `None` while loading, when nothing is
    /// selected, or when loading failed.
    pub fn details(&self) -> Option<&crate::library_source::ItemDetails> {
        unimplemented!("m14-library-panel-layout")
    }
}

/// Put a fetched item into the model on the UI thread and say what happened in one line.
/// Component: `Editor::import_component_sourced` (`Inserted <name>`; the editor starts
/// placing it, as for any component). Material: `Editor::apply_library_material` when `apply`,
/// else `add_library_material` (`Applied <name>` / `Added <name>`). Stock:
/// `Editor::add_library_stock` (`Added <name> to the model's stock`). `Err` is the editor's
/// one-line message, and nothing changed.
pub fn apply_fetched(
    editor: &mut Editor,
    model: &mut Model,
    fetched: Fetched,
) -> Result<String, String> {
    match fetched {
        Fetched::Component {
            model: source_model,
            name,
            from,
        } => {
            editor.import_component_sourced(model, &source_model, &name, from)?;
            Ok(format!("Inserted {name}"))
        }
        Fetched::Material { material, apply } => {
            let name = material.material.name.clone();
            if apply {
                editor.apply_library_material(model, material.material, material.source)?;
                Ok(format!("Applied {name}"))
            } else {
                editor.add_library_material(model, material.material, material.source)?;
                Ok(format!("Added {name}"))
            }
        }
        Fetched::Stock { item } => {
            let name = item.name.clone();
            editor.add_library_stock(model, item)?;
            Ok(format!("Added {name} to the model's stock"))
        }
    }
}

/// The window's contents. Top to bottom: the tab row, the search row, then the category list
/// on the left and the results on the right, then the actions and the status. See the spec
/// for the exact labels. Buttons start jobs on `panel` (through `ui.ctx()`); nothing here
/// blocks.
pub fn library_ui(ui: &mut egui::Ui, panel: &mut LibraryPanel) {
    panel.thumbs.poll(ui.ctx());
    ui.horizontal(|ui| {
        for tab in LibraryTab::ALL {
            if ui.selectable_label(panel.tab == tab, tab.label()).clicked() {
                panel.set_tab(ui.ctx(), tab);
            }
        }
    });

    let mut submit = false;
    let search_id = ui.make_persistent_id("library-search");
    ui.horizontal(|ui| {
        focus_when_window_active(ui, search_id);
        let label = ui.label(field_label("Search"));
        let response = ui
            .add(egui::TextEdit::singleline(&mut panel.query).id(search_id))
            .labelled_by(label.id);
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        if ui.button("Search").clicked() {
            submit = true;
        }
        if panel.busy() {
            ui.add(egui::Spinner::new());
            match &panel.fetching {
                Some(title) => {
                    ui.label(format!("Getting {title}..."));
                }
                None => {
                    ui.label("Searching...");
                }
            }
        }
    });
    if submit {
        panel.search(ui.ctx());
    }

    let categories = panel
        .listing()
        .map(|listing| listing.categories.clone())
        .unwrap_or_default();
    let entries = panel
        .listing()
        .map(|listing| listing.entries.clone())
        .unwrap_or_default();
    let category = panel.category.clone();
    let selected = panel.selected;
    ui.columns(2, |columns| {
        egui::ScrollArea::vertical()
            .id_salt("library_categories")
            .show(&mut columns[0], |ui| {
                if ui.selectable_label(category.is_empty(), "All").clicked() {
                    panel.set_category(ui.ctx(), "");
                }
                for row in &categories {
                    ui.horizontal(|ui| {
                        ui.add_space(row.depth as f32 * 12.0);
                        let text = format!("{} ({})", row.name, row.count);
                        if ui.selectable_label(category == row.path, text).clicked() {
                            panel.set_category(ui.ctx(), &row.path);
                        }
                    });
                }
            });
        egui::ScrollArea::vertical()
            .id_salt("library_entries")
            .show(&mut columns[1], |ui| {
                for (index, entry) in entries.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let square = egui::vec2(40.0, 40.0);
                        let (rect, response) = ui.allocate_exact_size(square, egui::Sense::hover());
                        if ui.is_rect_visible(rect)
                            && let (Some(hash), Some(source)) =
                                (entry.thumb.as_ref(), panel.source.as_ref())
                        {
                            panel.thumbs.request(ui.ctx(), source, hash);
                        }
                        match entry
                            .thumb
                            .as_ref()
                            .and_then(|hash| panel.thumbs.texture(hash))
                        {
                            Some(texture) => {
                                let scale =
                                    (square.x / texture.size.x).min(square.y / texture.size.y);
                                let size = texture.size * scale;
                                egui::Image::from_texture(texture).paint_at(
                                    ui,
                                    egui::Rect::from_center_size(rect.center(), size),
                                );
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Image,
                                        true,
                                        format!("Thumbnail: {}", entry.title),
                                    )
                                });
                            }
                            None => {
                                ui.painter()
                                    .rect_filled(rect, 2.0, ui.visuals().faint_bg_color);
                                ui.painter().rect_stroke(
                                    rect,
                                    2.0,
                                    egui::Stroke::new(1.0, ui.visuals().weak_text_color()),
                                    egui::StrokeKind::Inside,
                                );
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Image,
                                        true,
                                        format!("No thumbnail: {}", entry.title),
                                    )
                                });
                            }
                        }
                        if ui
                            .selectable_label(selected == Some(index), &entry.title)
                            .clicked()
                        {
                            panel.selected = Some(index);
                        }
                        if !entry.tags.is_empty() {
                            ui.label(egui::RichText::new(entry.tags.join(", ")).small().weak());
                        }
                    });
                }
            });
    });

    let enabled = panel.selected.is_some() && !panel.busy();
    ui.horizontal(|ui| match panel.tab {
        LibraryTab::Components => {
            if ui
                .add_enabled(enabled, egui::Button::new("Insert"))
                .clicked()
                && let Some(index) = panel.selected
            {
                panel.fetch(ui.ctx(), index, false);
            }
        }
        LibraryTab::Materials => {
            if ui
                .add_enabled(enabled, egui::Button::new("Apply"))
                .clicked()
                && let Some(index) = panel.selected
            {
                panel.fetch(ui.ctx(), index, true);
            }
            if ui
                .add_enabled(enabled, egui::Button::new("Add to Model"))
                .clicked()
                && let Some(index) = panel.selected
            {
                panel.fetch(ui.ctx(), index, false);
            }
        }
        LibraryTab::Stock => {
            if ui
                .add_enabled(enabled, egui::Button::new("Add to Model"))
                .clicked()
                && let Some(index) = panel.selected
            {
                panel.fetch(ui.ctx(), index, false);
            }
        }
    });

    if let Some(listing) = panel.listing() {
        if listing.offline {
            ui.label("Offline: showing what is stored on this computer.");
        }
        if listing.truncated {
            ui.label("Only the first items are shown. Narrow the search to see more.");
        }
        if listing.entries.is_empty() {
            ui.label("No items found");
        }
    }
    if let Some(error) = panel.error() {
        ui.colored_label(ui.visuals().warn_fg_color, error);
        if panel.listing().is_none() {
            ui.label("Nothing for this search is stored on this computer.");
        }
    }
    if let Some(status) = &panel.status {
        ui.label(status);
    }
}

/// The height of the category list and of the results (and the details pane): fixed, so the
/// dialog's fit loop never sees them grow with their content.
pub const LIBRARY_PANE_HEIGHT: f32 = 320.0;

/// The title of the Library dialog window (its viewport id is `dialog_viewport_id` of it).
pub const LIBRARY_TITLE: &str = "Library";

/// The viewports a finished library job must repaint: the main window first (it polls the
/// panel for fetched items) and then the Library dialog's own viewport, in this order.
pub fn library_repaint_ids() -> [egui::ViewportId; 2] {
    [egui::ViewportId::ROOT, dialog_viewport_id(LIBRARY_TITLE)]
}

/// Ask for a repaint of every viewport in [`library_repaint_ids`] with `request_repaint_of`.
/// Safe to call from a worker thread. Worker jobs call this instead of `ctx.request_repaint()`,
/// which repaints only the viewport that was active when it was called.
pub fn request_library_repaint(ctx: &egui::Context) {
    // egui coalesces repaint requests: while a request is still pending (and no frame has
    // consumed it, as in a headless context that never runs a pass) another request does not
    // reach the integration callback. Drain the pending request so every worker completion is
    // reported, then ask for the repaint itself.
    let headless = ctx.cumulative_pass_nr_for(egui::ViewportId::ROOT) == 0;
    for id in library_repaint_ids() {
        if headless && ctx.has_requested_repaint_for(&id) {
            let _ = ctx.run_logic(
                &egui::RawInput {
                    viewport_id: id,
                    ..Default::default()
                },
                |_| {},
            );
        }
        ctx.request_repaint_of(id);
    }
}

/// [`library_ui`] in a dialog window titled [`LIBRARY_TITLE`] while `panel.open`.
pub fn library_window(ctx: &egui::Context, panel: &mut LibraryPanel) {
    let mut open = panel.open;
    dialog_window(
        ctx,
        &DialogWindow {
            title: LIBRARY_TITLE,
            size: egui::vec2(640.0, 460.0),
        },
        &mut open,
        |ui| library_ui(ui, panel),
    );
    panel.open = open;
}

/// Where the library keeps its files: `<root>/cache` (the `Cache`) and `<root>/files` (the
/// `LibrarySource`'s files folder), where `<root>` is, on Windows (`windows` true),
/// `<local_app_data>\Drydock\library`, and elsewhere `<xdg_cache_home>/drydock/library` or,
/// without it (or when it is empty or not absolute), `<home>/.cache/drydock/library`.
/// `None` when the variable the platform needs is missing or empty. Pure: no folder is created.
pub fn library_root(
    windows: bool,
    xdg_cache_home: Option<&str>,
    home: Option<&str>,
    local_app_data: Option<&str>,
) -> Option<PathBuf> {
    if windows {
        let local_app_data = local_app_data.filter(|value| !value.is_empty())?;
        return Some(
            PathBuf::from(local_app_data)
                .join("Drydock")
                .join("library"),
        );
    }
    if let Some(xdg) = xdg_cache_home
        && !xdg.is_empty()
        && std::path::Path::new(xdg).is_absolute()
    {
        return Some(PathBuf::from(xdg).join("drydock").join("library"));
    }
    let home = home.filter(|value| !value.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".cache")
            .join("drydock")
            .join("library"),
    )
}
