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

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::Model;
use drydock_kernel::stock_items::StockItem;
use drydock_library::{CategoryTree, Kind};
use eframe::egui;

use crate::dialog::{
    DialogWindow, dialog_viewport_id, dialog_window, field_label, focus_when_window_active,
};
use crate::editor::{Editor, existing_library_material};
use crate::library_source::{
    DefaultMaterial, ItemDetails, LibraryEntry, LibraryMaterial, LibrarySource, entry_id,
};
use crate::library_thumbs::ThumbCache;
use crate::model_source::{SourceEntry, SourceFormat};

/// The three kinds of item the window browses, in the order of its tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
    /// A stock item (its `source` is set) and what became of its default material.
    Stock {
        item: StockItem,
        material: DefaultMaterial,
    },
}

/// What a finished "add several" job hands back: every item that arrived, in the order they
/// were listed, the ones that failed to fetch as `(title, one-line reason)`, and whether the
/// user cancelled.
#[derive(Clone, Debug, Default)]
pub struct BatchResult {
    pub items: Vec<Fetched>,
    pub failed: Vec<(String, String)>,
    pub cancelled: bool,
}

/// What [`apply_batch`] did: `added` new items, `skipped` already in the model (same source),
/// and the ones that failed (fetch failures from the [`BatchResult`] first, then any the editor
/// refused), as `(title, reason)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchReport {
    pub added: usize,
    pub skipped: usize,
    pub failed: Vec<(String, String)>,
    /// Stock that is in the model without the default material its library item names:
    /// (name, one-line reason).
    pub without_material: Vec<(String, String)>,
    pub cancelled: bool,
}

/// The one-line status for a batch. Parts joined by ", ": `Added N items` (`Added 1 item`;
/// `Added nothing` when `added` is 0), then `N already in the model` when `skipped > 0`, then
/// `N failed (Title one, Title two)` when any failed; `. Cancelled` is appended when
/// `cancelled`. Example: `Added 2 items, 1 already in the model, 1 failed (Hollow)`.
pub fn batch_summary(report: &BatchReport) -> String {
    let mut parts = Vec::new();
    parts.push(match report.added {
        0 => "Added nothing".to_string(),
        1 => "Added 1 item".to_string(),
        n => format!("Added {n} items"),
    });
    if report.skipped > 0 {
        parts.push(format!("{} already in the model", report.skipped));
    }
    if !report.without_material.is_empty() {
        let items = report
            .without_material
            .iter()
            .map(|(name, reason)| format!("{name}: {reason}"))
            .collect::<Vec<_>>()
            .join("; ");
        parts.push(format!(
            "{} without a material ({items})",
            report.without_material.len()
        ));
    }
    if !report.failed.is_empty() {
        let titles = report
            .failed
            .iter()
            .map(|(title, _)| title.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(format!("{} failed ({titles})", report.failed.len()));
    }
    let mut summary = parts.join(", ");
    if report.cancelled {
        summary.push_str(". Cancelled");
    }
    summary
}

/// Put a finished batch into the model: components as definitions WITHOUT starting placement
/// (`Editor::add_component_sourced`), materials as `add_library_material` (never painted),
/// stock as `add_library_stock`. Items whose source is already in the model (or repeated in
/// the batch) are skipped, not duplicated. An item the editor refuses goes to `failed`; the
/// rest still go in. Everything that went in is ONE undo step labelled `Add from Library`
/// (none when nothing was added), and `editor.placing()` is unchanged.
pub fn apply_batch(editor: &mut Editor, model: &mut Model, result: BatchResult) -> BatchReport {
    let before = editor.undo_stack().undo_count();
    let mut added = 0;
    let mut skipped = 0;
    let mut failed = result.failed;
    let mut without_material = Vec::new();
    for item in result.items {
        match item {
            Fetched::Component {
                model: source_model,
                name,
                from,
            } => {
                let exists = model.sources().any(|(target, source)| {
                    matches!(target, SourceTarget::Definition(_)) && source == &from
                });
                if exists {
                    skipped += 1;
                    continue;
                }
                match editor.add_component_sourced(model, &source_model, &name, from) {
                    Ok((_, true)) => added += 1,
                    Ok((_, false)) => skipped += 1,
                    Err(message) => failed.push((name, message)),
                }
            }
            Fetched::Material { material, .. } => {
                let name = material.material.name.clone();
                if existing_library_material(model, &material.material, &material.source).is_some()
                {
                    skipped += 1;
                    continue;
                }
                match editor.add_library_material(model, material.material, material.source) {
                    Ok(_) => added += 1,
                    Err(message) => failed.push((name, message)),
                }
            }
            Fetched::Stock { item, material } => {
                let name = item.name.clone();
                let existing = item.source.as_ref().and_then(|from| {
                    model
                        .stock_items()
                        .find(|(_, other)| other.source.as_ref() == Some(from))
                        .map(|(id, other)| (id, other.material.is_some()))
                });
                if let Some((id, has_material)) = existing {
                    skipped += 1;
                    match material {
                        DefaultMaterial::Ready(material) => {
                            if !has_material {
                                let pair = (material.material, material.source);
                                match editor.add_library_stock_with_material(
                                    model,
                                    item,
                                    Some(pair),
                                ) {
                                    Ok(_) => {}
                                    Err(message) => {
                                        let still_none = model
                                            .stock_item(id)
                                            .is_some_and(|stock| stock.material.is_none());
                                        if still_none {
                                            without_material.push((name, message));
                                        }
                                    }
                                }
                            }
                        }
                        DefaultMaterial::Skipped(reason) => {
                            if !has_material {
                                without_material.push((name, reason));
                            }
                        }
                        DefaultMaterial::None => {}
                    }
                    continue;
                }
                match material {
                    DefaultMaterial::None => match editor.add_library_stock(model, item) {
                        Ok(_) => added += 1,
                        Err(message) => failed.push((name, message)),
                    },
                    DefaultMaterial::Skipped(reason) => match editor.add_library_stock(model, item)
                    {
                        Ok(_) => {
                            added += 1;
                            without_material.push((name, reason));
                        }
                        Err(message) => failed.push((name, message)),
                    },
                    DefaultMaterial::Ready(material) => {
                        let pair = (material.material, material.source);
                        match editor.add_library_stock_with_material(
                            model,
                            item.clone(),
                            Some(pair),
                        ) {
                            Ok(_) => added += 1,
                            Err(message) => match editor.add_library_stock(model, item) {
                                Ok(_) => {
                                    added += 1;
                                    without_material.push((name, message));
                                }
                                Err(item_message) => failed.push((name, item_message)),
                            },
                        }
                    }
                }
            }
        }
    }
    editor.merge_undo_since(before, "Add from Library");
    editor.clear_message();
    BatchReport {
        added,
        skipped,
        failed,
        without_material,
        cancelled: result.cancelled,
    }
}

/// What a worker thread sends back (private: [`LibraryPanel::poll`] turns it into state).
enum Reply {
    Search {
        serial: u64,
        tab: LibraryTab,
        category: String,
        query: String,
        result: Result<Listing, String>,
    },
    Fetch {
        /// Boxed: a fetched item is much larger than a search reply.
        result: Box<Result<Fetched, String>>,
    },
    Details {
        serial: u64,
        result: Result<ItemDetails, String>,
    },
    BatchProgress {
        done: usize,
        total: usize,
    },
    BatchDone {
        result: BatchResult,
    },
}

/// The window's state. Everything that touches the library runs on a thread this starts.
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
    /// The chosen result indices, ascending.
    chosen: BTreeSet<usize>,
    /// The last plain or Ctrl-clicked index, for Shift-click ranges.
    anchor: Option<usize>,
    /// The message after the last action (`Inserted Euro hinge 35 mm`); shown under the
    /// results. The app sets it from [`apply_fetched`].
    pub status: Option<String>,
    source: Option<Arc<LibrarySource>>,
    listing: Option<Listing>,
    /// The tab, category and trimmed query the newest listing was searched with.
    listing_tab: LibraryTab,
    listing_category: String,
    listing_query: String,
    error: Option<String>,
    /// The selected entry's details once loaded.
    details: Option<ItemDetails>,
    /// Number of the newest details load; replies of older selections are dropped.
    details_serial: u64,
    /// Number of the newest search; replies of older ones are dropped.
    serial: u64,
    searching: bool,
    /// A search reached the library (was not offline) since the last `take_reached`.
    reached: bool,
    /// The title of the item being fetched.
    fetching: Option<String>,
    batch_progress: Option<(usize, usize)>,
    batch_cancel: Option<Arc<AtomicBool>>,
    batch_active: bool,
    batch_result: Option<BatchResult>,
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
            chosen: BTreeSet::new(),
            anchor: None,
            status: None,
            source,
            listing: None,
            listing_tab: LibraryTab::default(),
            listing_category: String::new(),
            listing_query: String::new(),
            error: None,
            details: None,
            details_serial: 0,
            serial: 0,
            searching: false,
            reached: false,
            fetching: None,
            batch_progress: None,
            batch_cancel: None,
            batch_active: false,
            batch_result: None,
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

    /// Indices into `listing().entries` of the chosen items, ascending. Empty when none.
    pub fn chosen(&self) -> Vec<usize> {
        self.chosen.iter().copied().collect()
    }

    /// A click on result `index` with `modifiers` held. Plain: only `index` is chosen (and it
    /// is `selected`, as `select` does once the layout task has merged). `modifiers.command`
    /// or `modifiers.ctrl` (Ctrl, or Cmd on macOS): toggle `index` in the chosen set. `modifiers.shift`: choose
    /// the whole range between the last plain or toggled click (the anchor) and `index`,
    /// replacing the chosen set (with no anchor, as a plain click). Bad indices do nothing.
    /// `selected` is the last clicked item while it is chosen, else the highest chosen one,
    /// else `None`.
    pub fn click(&mut self, ctx: &egui::Context, index: usize, modifiers: egui::Modifiers) {
        let Some(count) = self.listing.as_ref().map(|listing| listing.entries.len()) else {
            return;
        };
        if index >= count {
            return;
        }
        let was_multi = self.chosen.len() >= 2;
        if modifiers.shift
            && let Some(anchor) = self.anchor
        {
            let (lo, hi) = if anchor <= index {
                (anchor, index)
            } else {
                (index, anchor)
            };
            self.chosen = (lo..=hi).collect();
            self.settle_selection(ctx, Some(index), was_multi);
            return;
        }
        if !modifiers.shift && (modifiers.command || modifiers.ctrl) {
            if !self.chosen.remove(&index) {
                self.chosen.insert(index);
            }
            self.anchor = Some(index);
            self.settle_selection(ctx, Some(index), was_multi);
            return;
        }
        self.chosen.clear();
        self.chosen.insert(index);
        self.anchor = Some(index);
        self.settle_selection(ctx, Some(index), was_multi);
    }

    /// Choose every result of the current listing (the whole category when one is selected and
    /// the search is blank).
    pub fn select_all(&mut self, ctx: &egui::Context) {
        let was_multi = self.chosen.len() >= 2;
        let count = self
            .listing
            .as_ref()
            .map_or(0, |listing| listing.entries.len());
        self.chosen = (0..count).collect();
        self.anchor = if count > 0 { Some(0) } else { None };
        self.settle_selection(ctx, None, was_multi);
    }

    /// Clear the chosen set and `selected`.
    pub fn select_none(&mut self, ctx: &egui::Context) {
        self.chosen.clear();
        self.anchor = None;
        self.select(ctx, None);
    }

    fn settle_selection(&mut self, ctx: &egui::Context, clicked: Option<usize>, was_multi: bool) {
        let selected = match clicked {
            Some(index) if self.chosen.contains(&index) => Some(index),
            _ => self.chosen.iter().next_back().copied(),
        };
        let old = self.selected;
        if self.chosen.len() >= 2 {
            self.details = None;
            self.details_serial += 1;
            self.selected = selected;
        } else if selected != old || was_multi {
            if selected == old && selected.is_some() {
                self.selected = None;
            }
            self.select(ctx, selected);
        }
    }

    /// Start adding every chosen item (in index order) on one worker thread, one after the
    /// other: components, materials and stock as "Add to Model" (never `apply`). False, and
    /// nothing started, when nothing is chosen, a search, fetch or batch is running, or there
    /// is no source. Clears `status` and `error`. While it runs `busy()` is true and
    /// `batch_progress()` is `Some((done, total))`.
    pub fn add_chosen(&mut self, ctx: &egui::Context) -> bool {
        if self.busy() {
            return false;
        }
        let Some(source) = self.source.clone() else {
            return false;
        };
        let Some(listing) = self.listing.as_ref() else {
            return false;
        };
        let entries: Vec<LibraryEntry> = self
            .chosen
            .iter()
            .filter_map(|&index| listing.entries.get(index).cloned())
            .collect();
        if entries.is_empty() {
            return false;
        }
        let total = entries.len();
        self.status = None;
        self.error = None;
        self.batch_result = None;
        self.batch_progress = Some((0, total));
        let cancel = Arc::new(AtomicBool::new(false));
        self.batch_cancel = Some(cancel.clone());
        self.batch_active = true;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let kind = self.tab.kind();
        std::thread::spawn(move || {
            let mut items = Vec::new();
            let mut failed = Vec::new();
            let mut cancelled = false;
            for (done, entry) in entries.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                let title = entry.title.clone();
                match fetch_one(source.as_ref(), &kind, &entry, false) {
                    Ok(item) => items.push(item),
                    Err(reason) => failed.push((title, one_line_reason(&reason))),
                }
                let _ = tx.send(Reply::BatchProgress {
                    done: done + 1,
                    total,
                });
                request_library_repaint(&ctx);
            }
            let result = BatchResult {
                items,
                failed,
                cancelled,
            };
            let _ = tx.send(Reply::BatchDone { result });
            request_library_repaint(&ctx);
        });
        true
    }

    /// `(finished, total)` of the running batch; `None` when none runs. `finished` counts the
    /// items done or failed; the value stays `Some` until `poll` has seen the batch's final reply,
    /// so the window can say `Adding {finished + 1} of {total}...`.
    pub fn batch_progress(&self) -> Option<(usize, usize)> {
        self.batch_progress
    }

    /// Ask the running batch to stop before its next item (the one being fetched finishes).
    /// What arrived is still returned, with `cancelled` set. Does nothing without a batch.
    pub fn cancel_batch(&mut self) {
        if let Some(cancel) = &self.batch_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The finished batch, once, after `poll` has seen its reply (the panel is not `busy()`
    /// from then on). `None` before that.
    pub fn take_batch(&mut self) -> Option<BatchResult> {
        self.batch_result.take()
    }

    /// A search or a fetch is running, or finished but not yet taken by `poll`.
    pub fn busy(&self) -> bool {
        self.searching || self.fetching.is_some() || self.batch_active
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
        self.selected = None;
        self.chosen.clear();
        self.anchor = None;
        self.details = None;
        self.details_serial += 1;
        self.status = None;
        self.error = None;
        let Some(source) = self.source.clone() else {
            self.error = Some("The library is not available".to_string());
            return;
        };
        self.serial += 1;
        let serial = self.serial;
        self.searching = true;
        let query = self.query.trim().to_string();
        let kind = self.tab.kind();
        let category = self.category.clone();
        let tab = self.tab;
        let reply_query = query.clone();
        let reply_category = category.clone();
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
                    title: source.title(),
                })
            })();
            let _ = tx.send(Reply::Search {
                serial,
                tab,
                category: reply_category,
                query: reply_query,
                result,
            });
            request_library_repaint(&ctx);
        });
    }

    /// Switch to `tab`: `category` and `selected` are cleared, `query` is kept, then `search`.
    /// The same tab again still searches.
    pub fn set_tab(&mut self, ctx: &egui::Context, tab: LibraryTab) {
        self.tab = tab;
        self.category.clear();
        self.selected = None;
        self.details = None;
        self.details_serial += 1;
        self.search(ctx);
    }

    /// Open the window for the app: set `open`, then show `tab`, or keep the current section when
    /// `tab` is `None`. Details in `docs/specs/m15-library-open-api.md`.
    pub fn show_on(&mut self, ctx: &egui::Context, tab: Option<LibraryTab>) {
        self.open = true;
        match tab {
            Some(tab) => {
                if tab != self.tab || (self.listing.is_none() && !self.busy()) {
                    self.set_tab(ctx, tab);
                }
            }
            None => {
                if self.listing.is_none() && !self.busy() {
                    self.search(ctx);
                }
            }
        }
    }

    /// Select the category `path` (empty = all) and `search`.
    pub fn set_category(&mut self, ctx: &egui::Context, path: &str) {
        self.category = path.to_string();
        self.search(ctx);
    }

    /// Start fetching `listing().entries[index]` on a worker thread: a component through
    /// `fetch_marked_component` (its textures become library references), a material through
    /// `fetch_material` (`apply` says whether the selection is painted), a stock item through
    /// `fetch_stock` (`apply` is ignored).
    /// Does nothing when `index` is out of range or a fetch is already running. Clears
    /// `status` and `error`.
    pub fn fetch(&mut self, ctx: &egui::Context, index: usize, apply: bool) {
        if self.fetching.is_some() || self.batch_active {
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
            let result = fetch_one(source.as_ref(), &kind, &entry, apply);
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
                Reply::Search {
                    serial,
                    tab,
                    category,
                    query,
                    result,
                } => {
                    if serial != self.serial {
                        continue;
                    }
                    self.searching = false;
                    match result {
                        Ok(mut listing) => {
                            let mut seen_thumbs = HashSet::new();
                            for entry in &mut listing.entries {
                                if let Some(hash) = &entry.thumb
                                    && !seen_thumbs.insert(hash.clone())
                                {
                                    entry.thumb = None;
                                }
                            }
                            if !listing.offline {
                                self.reached = true;
                            }
                            self.listing = Some(listing);
                            self.listing_tab = tab;
                            self.listing_category = category;
                            self.listing_query = query;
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
                Reply::Details { serial, result } => {
                    if serial != self.details_serial {
                        continue;
                    }
                    if let Ok(details) = result {
                        self.details = Some(details);
                    }
                }
                Reply::BatchProgress { done, total } => {
                    if self.batch_active {
                        self.batch_progress = Some((done, total));
                    }
                }
                Reply::BatchDone { result } => {
                    self.batch_active = false;
                    self.batch_progress = None;
                    self.batch_cancel = None;
                    self.batch_result = Some(result);
                }
            }
        }
        fetched
    }
}

fn fetch_one(
    source: &LibrarySource,
    kind: &Kind,
    entry: &LibraryEntry,
    apply: bool,
) -> Result<Fetched, String> {
    match kind {
        Kind::Component => {
            let source_entry = SourceEntry {
                id: entry_id(&entry.item, entry.version),
                title: entry.title.clone(),
                format: Some(SourceFormat::Native),
            };
            source
                .fetch_marked_component(&source_entry)
                .map(|(model, _, from)| Fetched::Component {
                    model: Box::new(model),
                    name: entry.title.clone(),
                    from,
                })
        }
        Kind::Material => source
            .fetch_material(entry)
            .map(|material| Fetched::Material { material, apply }),
        Kind::Stock => source
            .fetch_stock_with_material(entry)
            .map(|stock| Fetched::Stock {
                item: stock.item,
                material: stock.material,
            }),
        Kind::Other(_) => Err(format!(
            "Library: {} is not an item this window can use",
            entry.title
        )),
    }
}

fn one_line_reason(reason: &str) -> String {
    let joined = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.is_empty() {
        "Unknown error".to_string()
    } else {
        joined
    }
}

/// The results pane's header: what is listed and how many. See the spec for the exact text.
pub fn results_header(tab: LibraryTab, category: &str, query: &str, count: usize) -> String {
    let items = if count == 1 {
        "1 item".to_string()
    } else {
        format!("{count} items")
    };
    let query = query.trim();
    let category = category.replace('/', " > ");
    match (category.is_empty(), query.is_empty()) {
        (true, true) => {
            let all = match tab {
                LibraryTab::Components => "components",
                LibraryTab::Materials => "materials",
                LibraryTab::Stock => "stock items",
            };
            format!("All {all}: {items}")
        }
        (false, true) => format!("{category}: {items}"),
        (true, false) => format!("Search \"{query}\": {items}"),
        (false, false) => format!("Search \"{query}\" in {category}: {items}"),
    }
}

impl LibraryPanel {
    /// The header of the current listing (`results_header` with the category and query the
    /// listing was made for); `None` before the first listing.
    pub fn header(&self) -> Option<String> {
        let listing = self.listing.as_ref()?;
        Some(results_header(
            self.listing_tab,
            &self.listing_category,
            &self.listing_query,
            listing.entries.len(),
        ))
    }

    /// The library's title from the newest listing, when known.
    pub fn library_title(&self) -> Option<String> {
        self.listing
            .as_ref()
            .and_then(|listing| listing.title.clone())
    }

    /// Select the entry at `index` (`None` clears the selection) and, for a new selection,
    /// start loading its details on a worker thread (`LibrarySource::details`).
    pub fn select(&mut self, ctx: &egui::Context, index: Option<usize>) {
        let Some(index) = index else {
            self.selected = None;
            self.details = None;
            self.details_serial += 1;
            return;
        };
        if self.selected == Some(index) {
            return;
        }
        self.selected = Some(index);
        self.details = None;
        self.details_serial += 1;
        let serial = self.details_serial;
        let Some(source) = self.source.clone() else {
            return;
        };
        let Some(entry) = self
            .listing
            .as_ref()
            .and_then(|listing| listing.entries.get(index))
            .cloned()
        else {
            return;
        };
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = source.details(&entry);
            let _ = tx.send(Reply::Details { serial, result });
            request_library_repaint(&ctx);
        });
    }

    /// The details of the selected entry once loaded; `None` while loading, when nothing is
    /// selected, or when loading failed.
    pub fn details(&self) -> Option<&ItemDetails> {
        self.details.as_ref()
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
        Fetched::Stock { item, material } => {
            let name = item.name.clone();
            let (id, wanted_reason) = match material {
                DefaultMaterial::None => (editor.add_library_stock(model, item)?, None),
                DefaultMaterial::Skipped(reason) => {
                    (editor.add_library_stock(model, item)?, Some(reason))
                }
                DefaultMaterial::Ready(material) => {
                    let pair = (material.material, material.source);
                    match editor.add_library_stock_with_material(model, item.clone(), Some(pair)) {
                        Ok(id) => (id, None),
                        Err(error) => (editor.add_library_stock(model, item)?, Some(error)),
                    }
                }
            };
            if let Some(material_id) = model.stock_item(id).and_then(|stock| stock.material)
                && let Some(material) = model.material(material_id)
            {
                Ok(format!(
                    "Added {name} to the model's stock, made of {}",
                    material.name
                ))
            } else if let Some(reason) = wanted_reason {
                Ok(format!(
                    "Added {name} to the model's stock without a material: {reason}"
                ))
            } else {
                Ok(format!("Added {name} to the model's stock"))
            }
        }
    }
}

/// The size of a card's picture square, in points.
pub const CARD_THUMB: f32 = 96.0;

/// The height of the category list and of the results (and the details pane): fixed, so the
/// dialog's fit loop never sees them grow with their content.
pub const LIBRARY_PANE_HEIGHT: f32 = 320.0;

/// The window's contents. Top to bottom: the library line, the tab row, the search row, then
/// the Categories, Results and Details panes side by side, then the status. See the spec for
/// the exact labels. Buttons start jobs on `panel` (through `ui.ctx()`); nothing here blocks.
pub fn library_ui(ui: &mut egui::Ui, panel: &mut LibraryPanel) {
    panel.thumbs.poll(ui.ctx());

    let library_line = match panel.library_title() {
        Some(title) => format!("Library: {title}"),
        None => "Library".to_string(),
    };
    ui.label(egui::RichText::new(library_line).strong());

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
        if panel.searching || panel.fetching.is_some() {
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
    let chosen = panel.chosen();
    let chosen_count = chosen.len();
    let header = panel.header();
    let listing_flags = panel
        .listing()
        .map(|listing| {
            (
                listing.offline,
                listing.truncated,
                listing.entries.is_empty(),
            )
        })
        .unwrap_or((false, false, false));
    let has_listing = panel.listing().is_some();
    let error = panel.error().map(str::to_string);
    let details = panel.details().cloned();
    let tab = panel.tab;
    let selected_entry = selected.and_then(|index| entries.get(index).cloned());

    let spacing = ui.spacing().item_spacing.x;
    const CATEGORIES_WIDTH: f32 = 170.0;
    const DETAILS_WIDTH: f32 = 240.0;
    let results_width =
        (ui.available_width() - CATEGORIES_WIDTH - DETAILS_WIDTH - 2.0 * spacing).max(160.0);
    ui.horizontal_top(|ui| {
        pane(ui, CATEGORIES_WIDTH, |ui| {
            ui.label(egui::RichText::new("Categories").strong());
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("library_categories")
                .max_height(LIBRARY_PANE_HEIGHT)
                .auto_shrink([false, false])
                .show(ui, |ui| {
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
        });
        pane(ui, results_width, |ui| {
            ui.horizontal(|ui| {
                if let Some(header) = &header {
                    ui.label(egui::RichText::new(header).strong());
                }
                if ui.button("Select all").clicked() {
                    panel.select_all(ui.ctx());
                }
                if ui.button("Select none").clicked() {
                    panel.select_none(ui.ctx());
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("library_entries")
                .max_height(LIBRARY_PANE_HEIGHT)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let (offline, truncated, empty) = listing_flags;
                    if offline {
                        ui.label("Offline: showing what is stored on this computer.");
                    }
                    if truncated {
                        ui.label("Only the first items are shown. Narrow the search to see more.");
                    }
                    if has_listing && empty {
                        ui.label("No items found");
                    }
                    if let Some(error) = &error {
                        ui.colored_label(ui.visuals().warn_fg_color, error);
                        if !has_listing {
                            ui.label("Nothing for this search is stored on this computer.");
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (index, entry) in entries.iter().enumerate() {
                            card(ui, panel, index, entry, chosen.contains(&index));
                        }
                    });
                });
        });
        pane(ui, DETAILS_WIDTH, |ui| {
            ui.label(egui::RichText::new("Details").strong());
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("library_details")
                .max_height(LIBRARY_PANE_HEIGHT)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if chosen_count >= 2 {
                        ui.label(format!("{chosen_count} selected"));
                    } else {
                        match &selected_entry {
                            None => {
                                ui.label("Select an item to see its details.");
                            }
                            Some(entry) => {
                                details_pane(ui, panel, entry, details.as_ref());
                            }
                        }
                    }
                });
            if chosen_count >= 2 {
                let label = format!("Add {chosen_count} to Model");
                if ui
                    .add_enabled(!panel.busy(), egui::Button::new(label))
                    .clicked()
                {
                    panel.add_chosen(ui.ctx());
                }
            } else {
                let enabled = panel.selected.is_some() && !panel.busy();
                ui.horizontal(|ui| match tab {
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
            }
        });
    });

    if let Some((finished, total)) = panel.batch_progress() {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new());
            ui.label(format!("Adding {} of {}...", finished + 1, total));
            if ui.button("Cancel").clicked() {
                panel.cancel_batch();
            }
        });
    }
    if let Some(status) = &panel.status {
        ui.label(status);
    }
}

/// One framed pane of fixed width, with a visible stroke.
fn pane(ui: &mut egui::Ui, width: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        egui::Frame::new()
            .inner_margin(egui::Margin::same(8))
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .show(ui, |ui| add_contents(ui));
    });
}

/// One results card: the picture, then the title under it, in one clickable widget.
fn card(
    ui: &mut egui::Ui,
    panel: &mut LibraryPanel,
    index: usize,
    entry: &LibraryEntry,
    selected: bool,
) {
    let line_height = ui.text_style_height(&egui::TextStyle::Body);
    let card_width = CARD_THUMB + 16.0;
    let card_height = 8.0 + CARD_THUMB + 4.0 + 2.0 * line_height + 4.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(card_width, card_height), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &entry.title)
    });

    let selection_fill = ui.visuals().selection.bg_fill;
    let selection_stroke = ui.visuals().selection.stroke;
    let hovered_fill = ui.visuals().widgets.hovered.bg_fill;
    let hovered_stroke = ui.visuals().widgets.hovered.bg_stroke;
    if selected {
        ui.painter().rect_filled(rect, 4.0, selection_fill);
        ui.painter()
            .rect_stroke(rect, 4.0, selection_stroke, egui::StrokeKind::Inside);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, hovered_fill);
        ui.painter()
            .rect_stroke(rect, 4.0, hovered_stroke, egui::StrokeKind::Inside);
    }

    let thumb_rect = egui::Rect::from_min_size(
        egui::pos2(rect.center().x - CARD_THUMB / 2.0, rect.top() + 8.0),
        egui::vec2(CARD_THUMB, CARD_THUMB),
    );
    let thumb_response = ui.interact(
        thumb_rect,
        ui.make_persistent_id(("library-card-thumb", index, &entry.item)),
        egui::Sense::hover(),
    );
    paint_picture(
        ui,
        panel,
        entry,
        thumb_rect,
        &thumb_response,
        "Thumbnail",
        "No thumbnail",
    );

    let text_rect = egui::Rect::from_min_size(
        egui::pos2(
            rect.center().x - CARD_THUMB / 2.0,
            thumb_rect.bottom() + 4.0,
        ),
        egui::vec2(CARD_THUMB, 2.0 * line_height),
    );
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().text_color();
    let galley = ui
        .painter()
        .layout(entry.title.clone(), font, color, text_rect.width());
    ui.painter()
        .with_clip_rect(text_rect)
        .galley(text_rect.min, galley, color);

    if response.clicked() || response.double_clicked() {
        let modifiers = ui.input(|i| i.modifiers);
        panel.click(ui.ctx(), index, modifiers);
    }
    if response.double_clicked() && panel.tab == LibraryTab::Components {
        panel.fetch(ui.ctx(), index, false);
    }
}

/// The details pane's selected-item content: title, picture, tags, then the loaded details.
fn details_pane(
    ui: &mut egui::Ui,
    panel: &mut LibraryPanel,
    entry: &LibraryEntry,
    details: Option<&ItemDetails>,
) {
    ui.label(egui::RichText::new(&entry.title).strong());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(CARD_THUMB, CARD_THUMB), egui::Sense::hover());
    paint_picture(ui, panel, entry, rect, &response, "Preview", "No preview");
    if !entry.tags.is_empty() {
        ui.label(egui::RichText::new(entry.tags.join(", ")).weak());
    }
    if let Some(details) = details {
        if let Some(refused) = &details.refused {
            let warning = ui.visuals().warn_fg_color;
            ui.add(egui::Label::new(egui::RichText::new(refused.as_str()).color(warning)).wrap());
        }
        if !details.description.is_empty() {
            ui.add(egui::Label::new(details.description.as_str()).wrap());
        }
        if !details.rows.is_empty() {
            egui::Grid::new("library-details-rows")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    for (name, value) in &details.rows {
                        ui.label(egui::RichText::new(name).weak());
                        ui.label(value);
                        ui.end_row();
                    }
                });
        }
    }
}

/// Paint `entry`'s thumbnail in `rect`, requesting the texture when visible. `response` carries
/// the accessibility label: `"<found>: <title>"` or `"<missing>: <title>"`.
fn paint_picture(
    ui: &mut egui::Ui,
    panel: &mut LibraryPanel,
    entry: &LibraryEntry,
    rect: egui::Rect,
    response: &egui::Response,
    found: &str,
    missing: &str,
) {
    if ui.is_rect_visible(rect)
        && let (Some(hash), Some(source)) = (entry.thumb.as_ref(), panel.source.as_ref())
    {
        panel.thumbs.request(ui.ctx(), source, hash);
    }
    let found_label = format!("{found}: {}", entry.title);
    let missing_label = format!("{missing}: {}", entry.title);
    match entry
        .thumb
        .as_ref()
        .and_then(|hash| panel.thumbs.texture(hash))
    {
        Some(texture) => {
            let scale = (rect.width() / texture.size.x).min(rect.height() / texture.size.y);
            let size = texture.size * scale;
            egui::Image::from_texture(texture)
                .paint_at(ui, egui::Rect::from_center_size(rect.center(), size));
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Image, true, found_label.clone())
            });
        }
        None => {
            let faint = ui.visuals().faint_bg_color;
            let weak = ui.visuals().weak_text_color();
            ui.painter().rect_filled(rect, 2.0, faint);
            ui.painter().rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.0, weak),
                egui::StrokeKind::Inside,
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Image, true, missing_label.clone())
            });
        }
    }
}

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
            size: egui::vec2(900.0, 560.0),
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
