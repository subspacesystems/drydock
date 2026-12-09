// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The model library as a source: the built-in list of libraries, [`LibrarySource`] (a
//! [`ModelSource`] for components, plus calls that fetch a material or a stock item), and the
//! insert calls that record where each inserted thing came from.
//!
//! Everything is synchronous and may block on the network (or the cache): call it from a worker
//! thread, never from the UI thread. Behaviour: `docs/specs/m14-library-source.md`; the protocol is
//! `docs/library-protocol.md`.

use std::path::PathBuf;
use std::sync::Arc;

use drydock_kernel::meta::Source;
use drydock_kernel::model::{DefinitionId, Material, Model};
use drydock_kernel::stock_items::StockItem;
use drydock_library::cache::CachedClient;
use drydock_library::{BlobHash, Kind};

use crate::editor::Editor;
use crate::model_source::{ModelSource, SourceEntry, SourceModel};

/// The id of the official library: what a `source` record's library field holds.
pub const OFFICIAL_LIBRARY_ID: &str = "official";

/// The official library's address (the root the handshake `GET {root}/v1` goes to). The one
/// place this URL is written; tests use the fake server and never this value.
pub const OFFICIAL_LIBRARY_URL: &str = "https://library.subspacesystems.com";

/// Most catalog pages [`LibrarySource::entries`] reads for one search; more results are cut off.
pub const MAX_LIST_PAGES: usize = 20;

/// A library the app knows: its id and address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryInfo {
    pub id: &'static str,
    pub url: &'static str,
}

/// The built-in list: exactly one library, the official one, in that order. There is no way to
/// add to it (other servers come later).
pub fn libraries() -> &'static [LibraryInfo] {
    &[LibraryInfo {
        id: OFFICIAL_LIBRARY_ID,
        url: OFFICIAL_LIBRARY_URL,
    }]
}

/// The address of the built-in library with this id, or `None`.
pub fn library_url(id: &str) -> Option<&'static str> {
    libraries()
        .iter()
        .find(|info| info.id == id)
        .map(|info| info.url)
}

/// One item a search found: what to show, and which version a later fetch gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryEntry {
    /// The item's id, such as `component/hardware/hinges/euro-35mm`.
    pub item: String,
    /// The latest version when the list was made. A fetch gets exactly this one.
    pub version: u32,
    pub kind: Kind,
    pub title: String,
    pub tags: Vec<String>,
    /// The thumbnail's hash, when the item has one (the panel fetches it with
    /// `CachedClient::blob`).
    pub thumb: Option<BlobHash>,
}

impl LibraryEntry {
    /// The `source` record for this entry in the library `library`: its item and the version as
    /// decimal text.
    pub fn source(&self, library: &str) -> Source {
        Source::new(library, &self.item, &self.version.to_string())
    }
}

/// The `SourceEntry::id` of a library component: `"<item id>#<version>"`.
pub fn entry_id(item: &str, version: u32) -> String {
    format!("{item}#{version}")
}

/// Split an [`entry_id`]; `None` when the text has no `#`, an empty item, or a version that is
/// not a decimal number of 1 or more.
pub fn parse_entry_id(id: &str) -> Option<(String, u32)> {
    let (item, version) = id.rsplit_once('#')?;
    let version: u32 = version.parse().ok()?;
    if item.is_empty() || version == 0 {
        return None;
    }
    Some((item.to_string(), version))
}

/// A material read from a library item, ready for `Editor::add_library_material`.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryMaterial {
    /// Named after the item's title; color and texture from its attributes, `Stock::Board`.
    pub material: Material,
    pub source: Source,
    /// The `wood.species`, `wood.cut` and `finish` attributes when they are strings. They are
    /// for display; the model keeps no attributes on materials.
    pub species: Option<String>,
    pub cut: Option<String>,
    pub finish: Option<String>,
}

/// A library behind the cache, as a source of components, materials and stock.
// Remove this allow when the fields are used.
#[allow(dead_code)]
pub struct LibrarySource {
    client: Arc<CachedClient>,
    library: String,
    app_version: String,
    files_dir: PathBuf,
}

impl LibrarySource {
    /// `client` is the cached client for the library with id `library` (the id that goes into
    /// `source` records); `app_version` is the running Drydock's, for items whose versions need
    /// a newer one; `files_dir` is a folder this source may write to: fetched components
    /// are unpacked under `files_dir/components` and textures put in `files_dir/textures`.
    /// Sends nothing and creates nothing.
    pub fn new(
        client: Arc<CachedClient>,
        library: &str,
        app_version: &str,
        files_dir: impl Into<PathBuf>,
    ) -> LibrarySource {
        let _ = (client, library, app_version, files_dir.into());
        unimplemented!("m14-library-source")
    }

    pub fn library(&self) -> &str {
        &self.library
    }

    pub fn client(&self) -> &CachedClient {
        &self.client
    }

    /// The items of `kind` the library lists for `query`, in the library's order. The text goes
    /// to the library's own search (titles, tags, categories and attributes; never what is
    /// inside a model); this side does not filter further. A blank query lists everything.
    /// Follows `next` pages until there are none or `MAX_LIST_PAGES` were read. Items whose kind
    /// is not `kind` are left out. `Err` is one line starting `Library: `.
    pub fn entries(&self, query: &str, kind: Kind) -> Result<Vec<LibraryEntry>, String> {
        let _ = (query, kind);
        unimplemented!("m14-library-source")
    }

    /// The `source` record for a component entry this source listed; `None` when
    /// `entry.id` is not an [`entry_id`].
    pub fn source_of(&self, entry: &SourceEntry) -> Option<Source> {
        let _ = entry;
        unimplemented!("m14-library-source")
    }

    /// Read the material `entry` names (its item and version, not the latest). See the spec for
    /// the attributes and the texture. `Err` is one line naming the entry's title.
    pub fn fetch_material(&self, entry: &LibraryEntry) -> Result<LibraryMaterial, String> {
        let _ = entry;
        unimplemented!("m14-library-source")
    }

    /// Read the stock item `entry` names. The result has `source` set and no default
    /// material. `Err` is one line naming the entry's title.
    pub fn fetch_stock(&self, entry: &LibraryEntry) -> Result<StockItem, String> {
        let _ = entry;
        unimplemented!("m14-library-source")
    }
}

impl ModelSource for LibrarySource {
    fn name(&self) -> &str {
        "Library"
    }

    /// The component items matching `query`, as entries with id `entry_id(item, latest)`, the
    /// item's title and format `Native`.
    fn list(&self, query: &str) -> Result<Vec<SourceEntry>, String> {
        let _ = query;
        unimplemented!("m14-library-source")
    }

    /// Unpack the component version `entry.id` names and return its `model.drydock`.
    fn fetch(&self, entry: &SourceEntry) -> Result<SourceModel, String> {
        let _ = entry;
        unimplemented!("m14-library-source")
    }
}

/// Fetch the component `entry` (through `fetch_component`) and import it as a new definition
/// with `Editor::import_component_sourced`, the source being `source.source_of(entry)`. `Err`
/// as for `fetch_component` and `import_component_from`, plus a message when the entry's id is
/// not a library entry id; the model is unchanged on any `Err`.
pub fn import_library_component(
    editor: &mut Editor,
    model: &mut Model,
    source: &LibrarySource,
    entry: &SourceEntry,
) -> Result<DefinitionId, String> {
    let _ = (editor, model, source, entry);
    unimplemented!("m14-library-source")
}
