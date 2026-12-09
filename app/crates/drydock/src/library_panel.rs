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

use crate::editor::Editor;
use crate::library_source::{LibraryEntry, LibraryMaterial, LibrarySource};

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
        unimplemented!("m14-library-panel")
    }

    /// The tab's text: `Components`, `Materials`, `Stock`.
    pub fn label(self) -> &'static str {
        unimplemented!("m14-library-panel")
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
    let _ = tree;
    unimplemented!("m14-library-panel")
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
}

impl LibraryPanel {
    /// A closed panel on the Components tab with no listing. `source` is `None` when the app
    /// could not make one (no cache folder). Sends no request and starts no thread.
    pub fn new(source: Option<Arc<LibrarySource>>) -> LibraryPanel {
        let _ = source;
        unimplemented!("m14-library-panel")
    }

    /// A search or a fetch is running, or finished but not yet taken by `poll`.
    pub fn busy(&self) -> bool {
        unimplemented!("m14-library-panel")
    }

    /// The newest finished search's result; kept while the next one runs, `None` before the
    /// first and after a failed one.
    pub fn listing(&self) -> Option<&Listing> {
        unimplemented!("m14-library-panel")
    }

    /// The last failure (a search or a fetch), one line; cleared when the next job starts.
    pub fn error(&self) -> Option<&str> {
        unimplemented!("m14-library-panel")
    }

    /// Show `message` as the error (the app uses it for a failed `apply_fetched`).
    pub fn set_error(&mut self, message: &str) {
        let _ = message;
        unimplemented!("m14-library-panel")
    }

    /// Start a search for the current tab, `query` (trimmed) and `category` on a worker thread
    /// and return at once; it also reads the tab's category tree. A search still running is
    /// superseded: its result is dropped. Clears `selected`, `status` and `error`. Does nothing
    /// but set `error` ("The library is not available") when there is no source. The thread
    /// calls `ctx.request_repaint()` when it is done.
    pub fn search(&mut self, ctx: &egui::Context) {
        let _ = ctx;
        unimplemented!("m14-library-panel")
    }

    /// Switch to `tab`: `category` and `selected` are cleared, `query` is kept, then `search`.
    /// The same tab again still searches.
    pub fn set_tab(&mut self, ctx: &egui::Context, tab: LibraryTab) {
        let _ = (ctx, tab);
        unimplemented!("m14-library-panel")
    }

    /// Select the category `path` (empty = all) and `search`.
    pub fn set_category(&mut self, ctx: &egui::Context, path: &str) {
        let _ = (ctx, path);
        unimplemented!("m14-library-panel")
    }

    /// Start fetching `listing().entries[index]` on a worker thread: a component through
    /// `fetch_component`, a material through `fetch_material` (`apply` says whether the
    /// selection is painted), a stock item through `fetch_stock` (`apply` is ignored).
    /// Does nothing when `index` is out of range or a fetch is already running. Clears
    /// `status` and `error`.
    pub fn fetch(&mut self, ctx: &egui::Context, index: usize, apply: bool) {
        let _ = (ctx, index, apply);
        unimplemented!("m14-library-panel")
    }

    /// Take everything the workers have finished since the last call (never blocks). A search
    /// reply with the newest serial replaces `listing` (success, with `error` cleared) or
    /// clears it and sets `error` (failure); older replies are dropped. A fetch reply is
    /// returned (success) or sets `error` (failure, the listing stays). Returns the fetched
    /// items in the order they finished.
    pub fn poll(&mut self) -> Vec<Fetched> {
        unimplemented!("m14-library-panel")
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
    let _ = (editor, model, fetched);
    unimplemented!("m14-library-panel")
}

/// The window's contents. Top to bottom: the tab row, the search row, then the category list
/// on the left and the results on the right, then the actions and the status. See the spec
/// for the exact labels. Buttons start jobs on `panel` (through `ui.ctx()`); nothing here
/// blocks.
pub fn library_ui(ui: &mut egui::Ui, panel: &mut LibraryPanel) {
    let _ = (ui, panel);
    unimplemented!("m14-library-panel")
}

/// [`library_ui`] in a dialog window titled "Library" while `panel.open`.
pub fn library_window(ctx: &egui::Context, panel: &mut LibraryPanel) {
    let _ = (ctx, panel);
    unimplemented!("m14-library-panel")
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
    let _ = (windows, xdg_cache_home, home, local_app_data);
    unimplemented!("m14-library-panel")
}
