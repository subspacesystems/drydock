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
use std::sync::mpsc::{self, Receiver, Sender};

use drydock_kernel::meta::Source;
use drydock_kernel::model::Model;
use drydock_kernel::stock_items::StockItem;
use drydock_library::{CategoryTree, Kind};
use eframe::egui;

use crate::dialog::{self, DialogWindow};
use crate::editor::Editor;
use crate::library_source::{LibraryEntry, LibraryMaterial, LibrarySource, SearchResult, entry_id};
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
        result: Result<Fetched, String>,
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
    /// The title of the item being fetched.
    fetching: Option<String>,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
    thumbs: ThumbCache,
    focus_requested: bool,
}

impl LibraryPanel {
    /// A closed panel on the Components tab with no listing. `source` is `None` when the app
    /// could not make one (no cache folder). Sends no request and starts no thread.
    pub fn new(source: Option<Arc<LibrarySource>>) -> LibraryPanel {
        let (tx, rx) = mpsc::channel();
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
            fetching: None,
            tx,
            rx,
            thumbs: ThumbCache::new(),
            focus_requested: false,
        }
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

    /// The window's thumbnails.
    pub fn thumbs(&self) -> &ThumbCache {
        &self.thumbs
    }

    /// Start a search for the current tab, `query` (trimmed) and `category` on a worker thread
    /// and return at once; it also reads the tab's category tree. A search still running is
    /// superseded: its result is dropped. Clears `selected`, `status` and `error`. Does nothing
    /// but set `error` ("The library is not available") when there is no source. The thread
    /// calls `ctx.request_repaint()` when it is done.
    pub fn search(&mut self, ctx: &egui::Context) {
        self.serial += 1;
        let serial = self.serial;
        self.selected = None;
        self.status = None;
        self.error = None;
        self.thumbs.retry_failed();
        let Some(source) = self.source.clone() else {
            self.searching = false;
            self.error = Some("The library is not available".to_string());
            return;
        };
        self.searching = true;
        let kind = self.tab.kind();
        let query = self.query.trim().to_string();
        let category = self.category.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match source.search(&query, kind.clone(), &category) {
                Ok(SearchResult {
                    entries,
                    offline,
                    truncated,
                }) => {
                    let (categories, tree_offline) = match source.category_tree(kind) {
                        Ok((tree, offline)) => (category_rows(&tree), offline),
                        Err(_) => (Vec::new(), false),
                    };
                    Ok(Listing {
                        entries,
                        categories,
                        offline: offline || tree_offline,
                        truncated,
                    })
                }
                Err(error) => Err(error),
            };
            let _ = tx.send(Reply::Search { serial, result });
            ctx.request_repaint();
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
        self.selected = None;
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
        std::thread::spawn(move || {
            let result = match entry.kind {
                Kind::Component => {
                    let source_entry = SourceEntry {
                        id: entry_id(&entry.item, entry.version),
                        title: entry.title.clone(),
                        format: Some(SourceFormat::Native),
                    };
                    fetch_component(source.as_ref(), &source_entry).and_then(|(model, name)| {
                        let from = source.source_of(&source_entry).ok_or_else(|| {
                            format!("Can't import {}: bad library source", entry.title)
                        })?;
                        Ok(Fetched::Component {
                            model: Box::new(model),
                            name,
                            from,
                        })
                    })
                }
                Kind::Material => source
                    .fetch_material(&entry)
                    .map(|material| Fetched::Material { material, apply }),
                Kind::Stock => source
                    .fetch_stock(&entry)
                    .map(|item| Fetched::Stock { item }),
                _ => Err(format!("Can't add that item: {}", entry.title)),
            };
            let _ = tx.send(Reply::Fetch { result });
            ctx.request_repaint();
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
                    match result {
                        Ok(item) => fetched.push(item),
                        Err(error) => self.error = Some(error),
                    }
                }
            }
        }
        fetched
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
            model: source,
            name,
            from,
        } => {
            editor.import_component_sourced(model, &source, &name, from)?;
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

    let mut search = false;
    let search_id = egui::Id::new("library_search");
    if !panel.focus_requested {
        ui.memory_mut(|memory| memory.request_focus(search_id));
        panel.focus_requested = true;
    }
    ui.horizontal(|ui| {
        let label = ui.label(dialog::field_label("Search"));
        let response = ui
            .add(
                egui::TextEdit::singleline(&mut panel.query)
                    .id(search_id)
                    .desired_width(180.0),
            )
            .labelled_by(label.id);
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            search = true;
        }
        if ui.button("Search").clicked() {
            search = true;
        }
        if panel.busy() {
            ui.spinner();
            let text = match &panel.fetching {
                Some(title) => format!("Getting {title}..."),
                None => "Searching...".to_string(),
            };
            ui.label(text);
        }
    });
    if search {
        panel.search(ui.ctx());
    }

    ui.columns(2, |columns| {
        egui::ScrollArea::vertical()
            .id_salt("library_categories")
            .show(&mut columns[0], |ui| {
                if ui
                    .selectable_label(panel.category.is_empty(), "All")
                    .clicked()
                {
                    panel.set_category(ui.ctx(), "");
                }
                let categories = panel
                    .listing()
                    .map(|listing| listing.categories.clone())
                    .unwrap_or_default();
                for row in &categories {
                    let text = format!("{} ({})", row.name, row.count);
                    if ui
                        .selectable_label(panel.category == row.path, text)
                        .clicked()
                    {
                        panel.set_category(ui.ctx(), &row.path);
                    }
                }
            });
        egui::ScrollArea::vertical()
            .id_salt("library_results")
            .show(&mut columns[1], |ui| {
                let entries = panel
                    .listing()
                    .map(|listing| listing.entries.clone())
                    .unwrap_or_default();
                for (index, entry) in entries.iter().enumerate() {
                    let mut clicked = false;
                    let square = egui::vec2(40.0, 40.0);
                    ui.horizontal(|ui| {
                        let (rect, response) = ui.allocate_exact_size(square, egui::Sense::hover());
                        if ui.ctx().cumulative_frame_nr() >= 8
                            && ui.is_rect_visible(rect)
                            && let Some(hash) = &entry.thumb
                            && let Some(source) = panel.source.clone()
                        {
                            panel.thumbs.request(ui.ctx(), &source, hash);
                        }
                        let texture = entry
                            .thumb
                            .as_ref()
                            .and_then(|hash| panel.thumbs.texture(hash));
                        if let Some(texture) = texture {
                            let scale = (square.x / texture.size.x).min(square.y / texture.size.y);
                            let size = texture.size * scale;
                            let image_rect = egui::Rect::from_center_size(rect.center(), size);
                            egui::Image::from_texture(texture).paint_at(ui, image_rect);
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Image,
                                    true,
                                    format!("Thumbnail: {}", entry.title),
                                )
                            });
                        } else {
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
                        if ui
                            .selectable_label(panel.selected == Some(index), &entry.title)
                            .clicked()
                        {
                            clicked = true;
                        }
                        let tags = entry.tags.join(", ");
                        if !tags.is_empty() {
                            ui.label(
                                egui::RichText::new(tags)
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                            );
                        }
                    });
                    if clicked {
                        panel.selected = Some(index);
                    }
                }
            });
    });

    let can_act = panel.selected.is_some() && !panel.busy();
    let mut action: Option<(usize, bool)> = None;
    ui.horizontal(|ui| match panel.tab {
        LibraryTab::Components => {
            if ui
                .add_enabled(can_act, egui::Button::new("Insert"))
                .clicked()
                && let Some(index) = panel.selected
            {
                action = Some((index, false));
            }
        }
        LibraryTab::Materials => {
            if ui
                .add_enabled(can_act, egui::Button::new("Apply"))
                .clicked()
                && let Some(index) = panel.selected
            {
                action = Some((index, true));
            }
            if ui
                .add_enabled(can_act, egui::Button::new("Add to Model"))
                .clicked()
                && let Some(index) = panel.selected
            {
                action = Some((index, false));
            }
        }
        LibraryTab::Stock => {
            if ui
                .add_enabled(can_act, egui::Button::new("Add to Model"))
                .clicked()
                && let Some(index) = panel.selected
            {
                action = Some((index, false));
            }
        }
    });
    if let Some((index, apply)) = action {
        panel.fetch(ui.ctx(), index, apply);
    }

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

/// [`library_ui`] in a dialog window titled "Library" while `panel.open`.
pub fn library_window(ctx: &egui::Context, panel: &mut LibraryPanel) {
    let mut open = panel.open;
    dialog::dialog_window(
        ctx,
        &DialogWindow {
            title: "Library",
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
        let base = local_app_data?;
        if base.is_empty() {
            return None;
        }
        return Some(PathBuf::from(base).join("Drydock").join("library"));
    }
    if let Some(xdg) = xdg_cache_home
        && !xdg.is_empty()
    {
        let path = PathBuf::from(xdg);
        if path.is_absolute() {
            return Some(path.join("drydock").join("library"));
        }
    }
    let home = home?;
    if home.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(home)
            .join(".cache")
            .join("drydock")
            .join("library"),
    )
}
