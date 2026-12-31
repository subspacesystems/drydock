// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The model library as a source: the built-in list of libraries, [`LibrarySource`] (a
//! [`ModelSource`] for components, plus calls that fetch a material or a stock item), and the
//! insert calls that record where each inserted thing came from.
//!
//! Everything is synchronous and may block on the network (or the cache): call it from a worker
//! thread, never from the UI thread. Behaviour: `docs/specs/m14-library-source.md`; the protocol is
//! `docs/library-protocol.md`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::{
    DefinitionId, Material, MaterialId, Model, ModelEdit, Texture, TextureBlob,
};
use drydock_kernel::stock_items::{Grain, StockItem, StockKind, stock_item_is_good};
use drydock_library::cache::{Cache, CachedClient};
use drydock_library::{
    BlobHash, CategoryTree, Id, Kind, LibraryError, PublicKey, Version, check_texture_size,
    version_at_least,
};
use glam::DVec2;
use serde_json::Value;

use crate::editor::Editor;
use crate::model_source::{ModelSource, SourceEntry, SourceFormat, SourceModel};

/// The id of the official library: what a `source` record's library field holds.
pub const OFFICIAL_LIBRARY_ID: &str = "official";

/// The official library's address (the root the handshake `GET {root}/v1` goes to). The one
/// place this URL is written; tests use the fake server and never this value.
pub const OFFICIAL_LIBRARY_URL: &str = "https://drydock-library.subspacesystems.com";

/// The public keys the official library signs version manifests with, found by key id. A new key
/// is added here, and released, before the library switches to it.
pub const OFFICIAL_LIBRARY_KEYS: &[PublicKey] = &[PublicKey::new([
    0x0a, 0xdc, 0x6b, 0x58, 0xb9, 0x75, 0xfc, 0x1e, 0x9b, 0xdd, 0xf8, 0x12, 0x2e, 0xc9, 0x4c, 0xe6,
    0x37, 0x38, 0x65, 0xd3, 0xed, 0x4c, 0x97, 0x9d, 0xb9, 0x2c, 0x61, 0x5c, 0xf0, 0xdb, 0xef, 0x4f,
])];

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

/// The id of the library `DRYDOCK_LIBRARY_URL` points at: a `source` record's library field and
/// the folder of its cache, kept apart from the official library's. A server used this way answers
/// its handshake with this same `library` id.
pub const TEST_LIBRARY_ID: &str = "local-test";

/// Which library the app talks to and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryChoice {
    pub id: String,
    pub url: String,
    /// True when the transport may use plain `http://`.
    pub allow_http: bool,
}

/// The library to use, from the value of `DRYDOCK_LIBRARY_URL` (`None` when unset). Unset, empty
/// or only spaces: the official library. Otherwise the value with surrounding spaces and trailing
/// `/` removed, as `TEST_LIBRARY_ID`, with `allow_http` true; a value that is nothing but
/// slashes counts as empty. The address is not checked here (the client refuses a bad one).
pub fn choose_library(env_url: Option<&str>) -> LibraryChoice {
    let url = env_url.map(str::trim).unwrap_or("").trim_end_matches('/');
    if url.is_empty() {
        LibraryChoice {
            id: OFFICIAL_LIBRARY_ID.to_owned(),
            url: OFFICIAL_LIBRARY_URL.to_owned(),
            allow_http: false,
        }
    } else {
        LibraryChoice {
            id: TEST_LIBRARY_ID.to_owned(),
            url: url.to_owned(),
            allow_http: true,
        }
    }
}

impl LibraryChoice {
    /// The keys this library's versions must be signed with: [`OFFICIAL_LIBRARY_KEYS`] for the
    /// official library, none (signatures not required) for any other.
    pub fn trusted_keys(&self) -> &'static [PublicKey] {
        if self.id == OFFICIAL_LIBRARY_ID {
            OFFICIAL_LIBRARY_KEYS
        } else {
            &[]
        }
    }
}

/// The cached client for `choice`, requiring its [`LibraryChoice::trusted_keys`].
pub fn library_client(
    choice: &LibraryChoice,
    transport: Arc<dyn drydock_net::Transport>,
    app_version: &str,
    cache: Cache,
) -> CachedClient {
    CachedClient::new(transport, &choice.url, app_version, cache)
        .with_trusted_keys(choice.trusted_keys().to_vec())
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

/// What a search found, and how it was obtained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub entries: Vec<LibraryEntry>,
    /// Some page came from the cache because the library was not reached.
    pub offline: bool,
    /// `MAX_LIST_PAGES` cut the list off; more pages were left unread.
    pub truncated: bool,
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

/// What became of a stock item's `default_material` when the stock item was fetched.
#[derive(Clone, Debug, PartialEq)]
pub enum DefaultMaterial {
    /// The stock item names no default material.
    None,
    /// The material item was fetched and is good (its texture is already in the files folder).
    Ready(Box<LibraryMaterial>),
    /// The default material could not be used; the text is one line saying why (it starts
    /// with the material item's id or title). The stock item is still usable without it.
    Skipped(String),
}

/// A stock item read from a library item with what became of its default material.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryStock {
    /// As `fetch_stock` returns it (`material` is `None`; the editor sets it).
    pub item: StockItem,
    pub material: DefaultMaterial,
}

/// A material read from a library item, ready for `Editor::add_library_material`.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryMaterial {
    /// Named after the item's title; color and texture from its attributes.
    pub material: Material,
    pub source: Source,
    /// The `wood.species`, `wood.cut` and `finish` attributes when they are strings. They are
    /// for display; the model keeps no attributes on materials.
    pub species: Option<String>,
    pub cut: Option<String>,
    pub finish: Option<String>,
}

/// A library behind the cache, as a source of components, materials and stock.
pub struct LibrarySource {
    client: Arc<CachedClient>,
    library: String,
    app_version: String,
    files_dir: PathBuf,
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

fn image_extension(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".png") {
        Some("png")
    } else if lower.ends_with(".jpg") {
        Some("jpg")
    } else if lower.ends_with(".jpeg") {
        Some("jpeg")
    } else {
        None
    }
}

fn check_image(bytes: &[u8], title: &str) -> Result<(), String> {
    let image = image::load_from_memory(bytes)
        .map_err(|error| format!("{title}: the image is not readable: {error}"))?;
    check_texture_size(image.width(), image.height()).map_err(|error| format!("{title}: {error}"))
}

fn clean_stem(title: &str, item: &str) -> String {
    let replaced: String = title
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced
        .trim()
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() {
        item.rsplit('/').next().unwrap_or(item).to_string()
    } else {
        trimmed.to_string()
    }
}

fn present<'a>(attributes: &'a BTreeMap<String, Value>, key: &str) -> Option<&'a Value> {
    attributes.get(key).filter(|value| !value.is_null())
}

fn one_line(name: &str, error: impl std::fmt::Display) -> String {
    format!("{name}: {error}").replace(['\r', '\n'], " ")
}

fn color_error(title: &str) -> String {
    format!("{title}: the color is not four numbers from 0 to 1")
}

fn parse_color(attributes: &BTreeMap<String, Value>, title: &str) -> Result<[f32; 4], String> {
    let value = present(attributes, "color").ok_or_else(|| color_error(title))?;
    let items = value.as_array().ok_or_else(|| color_error(title))?;
    if items.len() != 4 {
        return Err(color_error(title));
    }
    let mut color = [0.0f32; 4];
    for (index, item) in items.iter().enumerate() {
        let number = item.as_f64().ok_or_else(|| color_error(title))?;
        if !number.is_finite() || !(0.0..=1.0).contains(&number) {
            return Err(color_error(title));
        }
        color[index] = number as f32;
    }
    Ok(color)
}

fn parse_positive_pair(value: &Value, title: &str) -> Result<DVec2, String> {
    let items = value
        .as_array()
        .filter(|items| items.len() == 2)
        .ok_or_else(|| format!("{title}: the size is not two numbers"))?;
    let x = items[0]
        .as_f64()
        .filter(|number| number.is_finite() && *number > 0.0)
        .ok_or_else(|| format!("{title}: the size is not two positive numbers"))?;
    let y = items[1]
        .as_f64()
        .filter(|number| number.is_finite() && *number > 0.0)
        .ok_or_else(|| format!("{title}: the size is not two positive numbers"))?;
    Ok(DVec2::new(x, y))
}

fn required_string(
    attributes: &BTreeMap<String, Value>,
    key: &str,
    title: &str,
) -> Result<String, String> {
    present(attributes, key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{title}: the item has no {key}"))
}

fn required_number(
    attributes: &BTreeMap<String, Value>,
    key: &str,
    title: &str,
) -> Result<f64, String> {
    present(attributes, key)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("{title}: the item has no {key}"))
}

fn number_list(value: &Value, title: &str) -> Result<Vec<f64>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| format!("{title}: the lengths are not a list of numbers"))?;
    items
        .iter()
        .map(|item| {
            item.as_f64()
                .ok_or_else(|| format!("{title}: the lengths are not a list of numbers"))
        })
        .collect()
}

fn profile_list(value: &Value, title: &str) -> Result<Vec<DVec2>, String> {
    let error = || format!("{title}: the profile is not a list of [x, y] points");
    value
        .as_array()
        .ok_or_else(error)?
        .iter()
        .map(|point| {
            let pair = point
                .as_array()
                .filter(|pair| pair.len() == 2)
                .ok_or_else(error)?;
            let x = pair[0].as_f64().ok_or_else(error)?;
            let y = pair[1].as_f64().ok_or_else(error)?;
            Ok(DVec2::new(x, y))
        })
        .collect()
}

/// The message for a version the library's signature check refused, or `None` for other errors.
fn refusal_message(title: &str, error: &LibraryError) -> Option<String> {
    match error {
        LibraryError::NotSigned => Some(format!(
            "{title}: refused because the library has not signed it"
        )),
        LibraryError::UnknownKey(id) => Some(format!(
            "{title}: refused because it is signed with a key this Drydock does not know ({id}); \
             update Drydock and try again"
        )),
        LibraryError::BadSignature => Some(format!(
            "{title}: refused because its signature does not match; it may have been changed"
        )),
        _ => None,
    }
}

/// A failure reading a version: either its signature refusal message or any other error.
enum VersionProblem {
    Refused(String),
    Other(String),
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
        LibrarySource {
            client,
            library: library.to_string(),
            app_version: app_version.to_string(),
            files_dir: files_dir.into(),
        }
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
        Ok(self.search(query, kind, "")?.entries)
    }

    /// Like [`LibrarySource::entries`] but with the optional `category` filter (trimmed; empty
    /// means every category), and reporting whether a page came from the cache and whether the
    /// page limit cut the list off. `Err` is one line starting `Library: `.
    pub fn search(&self, query: &str, kind: Kind, category: &str) -> Result<SearchResult, String> {
        let mut entries = Vec::new();
        let mut cursor = None;
        let mut offline = false;
        let mut truncated = false;
        for _ in 0..MAX_LIST_PAGES {
            let request = drydock_library::CatalogQuery {
                q: query.trim().to_string(),
                kind: Some(kind.clone()),
                category: category.trim().to_string(),
                cursor: cursor.clone(),
                ..Default::default()
            };
            let answer = self
                .client
                .catalog(&request)
                .map_err(|error| format!("Library: {error}"))?;
            offline |= answer.offline;
            for item in answer.value.items {
                if item.kind != kind {
                    continue;
                }
                entries.push(LibraryEntry {
                    item: item.id.as_str().to_string(),
                    version: item.latest,
                    kind: item.kind,
                    title: item.title,
                    tags: item.tags,
                    thumb: item.thumb,
                });
            }
            match answer.value.next {
                Some(next) => {
                    cursor = Some(next);
                    truncated = true;
                }
                None => {
                    truncated = false;
                    break;
                }
            }
        }
        Ok(SearchResult {
            entries,
            offline,
            truncated,
        })
    }

    /// The category tree of `kind`, and whether it came from the cache.
    /// `Err` is one line starting `Library: `.
    pub fn category_tree(&self, kind: Kind) -> Result<(CategoryTree, bool), String> {
        let answer = self
            .client
            .categories(Some(&kind))
            .map_err(|error| format!("Library: {error}"))?;
        Ok((answer.value, answer.offline))
    }

    /// The `source` record for a component entry this source listed; `None` when
    /// `entry.id` is not an [`entry_id`].
    pub fn source_of(&self, entry: &SourceEntry) -> Option<Source> {
        let (item, version) = parse_entry_id(&entry.id)?;
        Some(Source::new(&self.library, &item, &version.to_string()))
    }

    /// Read the material `entry` names (its item and version, not the latest). See the spec for
    /// the attributes and the texture. `Err` is one line naming the entry's title.
    pub fn fetch_material(&self, entry: &LibraryEntry) -> Result<LibraryMaterial, String> {
        let version =
            self.read_version(&entry.item, entry.version, &entry.title, Kind::Material)?;
        let attributes = &version.attributes;
        let color = parse_color(attributes, &entry.title)?;

        let texture_name = present(attributes, "texture")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let texture_size = present(attributes, "texture_size_m");
        let texture = match (texture_name, texture_size) {
            (None, None) => None,
            (Some(name), Some(size)) => {
                let extension = image_extension(&name)
                    .ok_or_else(|| format!("{}: the texture is not a png or jpeg", entry.title))?;
                let size = parse_positive_pair(size, &entry.title)?;
                let bytes = self
                    .client
                    .file(&version, &name)
                    .map_err(|error| format!("{}: {error}", entry.title))?
                    .value;
                check_image(&bytes, &entry.title)?;
                let hash = BlobHash::of(&bytes);
                let path = self.write_texture(hash.as_str(), extension, &bytes, &entry.title)?;
                Some(Texture {
                    path: path.to_string_lossy().into_owned(),
                    size,
                    blob: Some(TextureBlob::new(hash.as_str(), &name)),
                })
            }
            _ => {
                return Err(format!(
                    "{}: the texture and its size must come together",
                    entry.title
                ));
            }
        };

        let mut material = Material::new(&entry.title, color);
        material.texture = texture;
        Ok(LibraryMaterial {
            material,
            source: entry.source(&self.library),
            species: present(attributes, "wood.species")
                .and_then(Value::as_str)
                .map(str::to_owned),
            cut: present(attributes, "wood.cut")
                .and_then(Value::as_str)
                .map(str::to_owned),
            finish: present(attributes, "finish")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }

    /// The image with the given SHA-256 as a file in this source's textures folder
    /// (`<files>/textures/<sha256>.<ext>`, `ext` from `file`: png, jpg or jpeg, as in
    /// `fetch_material`). An existing file is returned without any request. Otherwise the blob
    /// comes from the cache or the library (`CachedClient::blob`, which checks the hash), is
    /// checked like a material's image (`check_image`: readable, within the pixel limit) and
    /// written; nothing is written when a check fails. `Err` is one line starting `Library: `
    /// (or the library's error text).
    pub fn fetch_texture(&self, sha256: &str, file: &str) -> Result<PathBuf, String> {
        let extension = image_extension(file)
            .ok_or_else(|| "Library: the texture is not a png or jpeg".to_string())?;
        let path = self
            .files_dir
            .join("textures")
            .join(format!("{sha256}.{extension}"));
        if path.exists() {
            return Ok(path);
        }
        let hash = BlobHash::new(sha256).map_err(|error| format!("Library: {error}"))?;
        let bytes = self
            .client
            .blob(&hash, None)
            .map_err(|error| format!("Library: {error}"))?
            .value;
        check_image(&bytes, "Library")?;
        self.write_texture(sha256, extension, &bytes, "Library")
    }

    fn write_texture(
        &self,
        sha256: &str,
        extension: &str,
        bytes: &[u8],
        title: &str,
    ) -> Result<PathBuf, String> {
        let path = self
            .files_dir
            .join("textures")
            .join(format!("{sha256}.{extension}"));
        if !path.exists() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|error| format!("{title}: {error}"))?;
            }
            fs::write(&path, bytes).map_err(|error| format!("{title}: {error}"))?;
        }
        Ok(path)
    }

    /// Read the stock item `entry` names. The result has `source` set and no default
    /// material. `Err` is one line naming the entry's title.
    pub fn fetch_stock(&self, entry: &LibraryEntry) -> Result<StockItem, String> {
        Ok(self.read_stock(entry)?.0)
    }

    fn read_stock(&self, entry: &LibraryEntry) -> Result<(StockItem, Option<String>), String> {
        let version = self.read_version(&entry.item, entry.version, &entry.title, Kind::Stock)?;
        let attributes = &version.attributes;
        let nominal = required_string(attributes, "nominal", &entry.title)?;
        let thickness = required_number(attributes, "thickness_m", &entry.title)?;
        let grain = match required_string(attributes, "grain", &entry.title)?.as_str() {
            "length" => Grain::Length,
            "width" => Grain::Width,
            "none" => Grain::None,
            _ => {
                return Err(format!(
                    "{}: the grain is not length, width or none",
                    entry.title
                ));
            }
        };
        let default_material = present(attributes, "default_material")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned);

        let width = match present(attributes, "width_m") {
            Some(value) => Some(
                value
                    .as_f64()
                    .ok_or_else(|| format!("{}: the width is not a number", entry.title))?,
            ),
            None => None,
        };
        let lengths = present(attributes, "lengths_m");
        let sheet = present(attributes, "sheet_size_m");

        let kind = match (width, lengths, sheet) {
            (Some(width), Some(lengths), None) => {
                let lengths = number_list(lengths, &entry.title)?;
                if lengths.is_empty() {
                    return Err(format!("{}: the lengths are empty", entry.title));
                }
                StockKind::Board { width, lengths }
            }
            (None, None, Some(sheet)) => {
                let size = parse_positive_pair(sheet, &entry.title)?;
                StockKind::Sheet {
                    length: size.x,
                    width: size.y,
                }
            }
            _ => {
                return Err(format!(
                    "{}: the size is neither a board nor a sheet",
                    entry.title
                ));
            }
        };

        let profile = match present(attributes, "profile") {
            Some(value) => Some(profile_list(value, &entry.title)?),
            None => None,
        };
        let item = StockItem {
            name: entry.title.clone(),
            nominal,
            thickness,
            kind,
            grain,
            material: None,
            source: Some(entry.source(&self.library)),
            profile,
        };
        if !stock_item_is_good(&item) {
            return Err(format!("{}: the stock item is not good", entry.title));
        }
        Ok((item, default_material))
    }

    /// [`LibrarySource::fetch_stock`], then the stock item's optional `default_material`
    /// attribute (an item id of a material in this library). Behaviour:
    /// `docs/specs/m14-library-stock-material.md`. `Err` only when the stock item itself is
    /// bad (as `fetch_stock`); a default material that is missing, of another kind, bad or
    /// unreachable gives `DefaultMaterial::Skipped`.
    pub fn fetch_stock_with_material(&self, entry: &LibraryEntry) -> Result<LibraryStock, String> {
        let (item, default_material) = self.read_stock(entry)?;
        let material = match default_material {
            None => DefaultMaterial::None,
            Some(text) => match self.fetch_default_material(&text) {
                Ok(material) => DefaultMaterial::Ready(Box::new(material)),
                Err(reason) => DefaultMaterial::Skipped(reason),
            },
        };
        Ok(LibraryStock { item, material })
    }

    fn fetch_default_material(&self, text: &str) -> Result<LibraryMaterial, String> {
        let id = Id::new(text).map_err(|error| one_line(text, error))?;
        let response = self
            .client
            .item(&id)
            .map_err(|error| one_line(text, error))?
            .value;
        if response.item.kind != Kind::Material {
            return Err(one_line(text, "not a material item"));
        }
        let entry = LibraryEntry {
            item: response.item.id.to_string(),
            version: response.item.latest,
            kind: Kind::Material,
            title: response.item.title.clone(),
            tags: response.item.tags.clone(),
            thumb: None,
        };
        self.fetch_material(&entry)
            .map_err(|error| one_line(text, error))
    }

    fn read_version(
        &self,
        item: &str,
        number: u32,
        title: &str,
        expected: Kind,
    ) -> Result<Version, String> {
        self.read_version_problem(item, number, title, expected)
            .map_err(|problem| match problem {
                VersionProblem::Refused(message) | VersionProblem::Other(message) => message,
            })
    }

    fn read_version_problem(
        &self,
        item: &str,
        number: u32,
        title: &str,
        expected: Kind,
    ) -> Result<Version, VersionProblem> {
        let id =
            Id::new(item).map_err(|error| VersionProblem::Other(format!("{title}: {error}")))?;
        let version = self
            .client
            .version(&id, number)
            .map_err(|error| match refusal_message(title, &error) {
                Some(message) => VersionProblem::Refused(message),
                None => VersionProblem::Other(format!("{title}: {error}")),
            })?
            .value;
        if version.kind != expected {
            return Err(VersionProblem::Other(format!(
                "{title}: not a {} item",
                expected.as_str()
            )));
        }
        if let Some(min_client) = &version.min_client {
            match version_at_least(&self.app_version, min_client) {
                Some(true) => {}
                Some(false) => {
                    return Err(VersionProblem::Other(format!(
                        "{title}: needs Drydock {min_client} or newer"
                    )));
                }
                None => {
                    return Err(VersionProblem::Other(format!(
                        "{title}: the item's min_client is not a version"
                    )));
                }
            }
        }
        Ok(version)
    }

    /// The folder [`LibrarySource::fetch`] (and thus [`fetch_component`]) unpacks the files of
    /// `version` of item `item` into.
    fn component_folder(&self, item: &str, version: &Version) -> PathBuf {
        let segment = item.replace('/', "__");
        self.files_dir
            .join("components")
            .join(&self.library)
            .join(segment)
            .join(version.version.to_string())
    }

    /// The version `entry` names and the folder its files are unpacked into (the cache answers
    /// after `fetch`). `Err` as for [`parse_entry_id`] and [`LibrarySource::read_version`].
    fn component_version(&self, entry: &SourceEntry) -> Result<(Version, PathBuf), String> {
        let (item, number) = parse_entry_id(&entry.id)
            .ok_or_else(|| format!("{}: not a library entry", entry.title))?;
        let version = self.read_version(&item, number, &entry.title, Kind::Component)?;
        let folder = self.component_folder(&item, &version);
        Ok((version, folder))
    }

    /// Fetch the component `entry` (through `fetch_component`) and mark its textures as library
    /// references (`mark_component_textures`), so the model is ready for
    /// `Editor::import_component_sourced` or `Editor::add_component_sourced`. Returns the model,
    /// the definition name and the `source` record naming the entry. `Err` as for
    /// `fetch_component`, [`LibrarySource::source_of`] and `component_version`.
    pub fn fetch_marked_component(
        &self,
        entry: &SourceEntry,
    ) -> Result<(Model, String, Source), String> {
        let (mut component, name) = crate::model_source::fetch_component(self, entry)?;
        let from = self
            .source_of(entry)
            .ok_or_else(|| format!("{}: not a library entry", entry.title))?;
        let (version, folder) = self.component_version(entry)?;
        mark_component_textures(&mut component, &folder, &version, &from);
        Ok((component, name, from))
    }
}

impl ModelSource for LibrarySource {
    fn name(&self) -> &str {
        "Library"
    }

    /// The component items matching `query`, as entries with id `entry_id(item, latest)`, the
    /// item's title and format `Native`.
    fn list(&self, query: &str) -> Result<Vec<SourceEntry>, String> {
        let entries = self.entries(query, Kind::Component)?;
        Ok(entries
            .into_iter()
            .map(|entry| SourceEntry {
                id: entry_id(&entry.item, entry.version),
                title: entry.title,
                format: Some(SourceFormat::Native),
            })
            .collect())
    }

    /// Unpack the component version `entry.id` names and return its `model.drydock`.
    fn fetch(&self, entry: &SourceEntry) -> Result<SourceModel, String> {
        let (item, number) = parse_entry_id(&entry.id)
            .ok_or_else(|| format!("{}: not a library entry", entry.title))?;
        let version = self.read_version(&item, number, &entry.title, Kind::Component)?;
        let folder = self.component_folder(&item, &version);

        for path in version.files.keys() {
            if path == "thumb.png" {
                continue;
            }
            let bytes = self
                .client
                .file(&version, path)
                .map_err(|error| format!("{}: {error}", entry.title))?
                .value;
            if is_image_name(path) {
                check_image(&bytes, &entry.title)?;
            }
            let destination = folder.join(path);
            if fs::read(&destination).ok().as_deref() == Some(bytes.as_slice()) {
                continue;
            }
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", entry.title))?;
            }
            fs::write(&destination, &bytes).map_err(|error| format!("{}: {error}", entry.title))?;
        }

        if !version.files.contains_key("model.drydock") {
            return Err(format!("{}: the item has no model.drydock", entry.title));
        }
        let origin = folder.join("model.drydock");
        let bytes = fs::read(&origin).map_err(|error| format!("{}: {error}", entry.title))?;
        let stem = clean_stem(&entry.title, &item);
        Ok(SourceModel {
            file_name: format!("{stem}.drydock"),
            bytes,
            format: SourceFormat::Native,
            origin: Some(origin),
        })
    }
}

/// Make the textures of a component fetched from a library into library references. For each
/// material of `component` whose texture has no `blob` and whose `path` is a file of the unpacked
/// version, that is `folder` joined with a key of `version.files` (compared with `/` as the
/// separator; the key is an image name ending `.png`, `.jpg` or `.jpeg`, and is not
/// `thumb.png`), set `blob` to `TextureBlob::new(<that file's sha256>, <the key's last path
/// segment>)`; `path` is kept (the file in this computer's cache). A material changed this way
/// that has no `source` gets `from` (`Model::set_source`; one that has its own source keeps it).
/// Any other texture (the user's own, outside `folder`, not in the file list) and every
/// material without a texture is left alone. Returns the number of materials changed.
/// Behaviour: `docs/specs/m14-library-component-textures.md`.
pub fn mark_component_textures(
    component: &mut Model,
    folder: &Path,
    version: &Version,
    from: &Source,
) -> usize {
    // The materials to change and the ones that still need a source, collected first so the
    // model can be mutated afterwards.
    let mut updates: Vec<(MaterialId, Material)> = Vec::new();
    let mut unsource: Vec<MaterialId> = Vec::new();
    for (id, material) in component.materials() {
        let Some(texture) = &material.texture else {
            continue;
        };
        if texture.blob.is_some() {
            continue;
        }
        let Some(key) = version.files.keys().find(|key| {
            *key != "thumb.png"
                && is_image_name(key)
                && Path::new(&texture.path) == folder.join(key)
        }) else {
            continue;
        };
        let file = &version.files[key];
        let name = key.rsplit('/').next().unwrap_or(key);
        let mut to = material.clone();
        to.texture.as_mut().expect("a texture").blob =
            Some(TextureBlob::new(file.sha256.as_str(), name));
        updates.push((id, to));
        if component.source(SourceTarget::Material(id)).is_none() {
            unsource.push(id);
        }
    }
    let mut log = ModelEdit::new();
    let mut changed = 0;
    for (id, to) in updates {
        if component.set_material(id, to, &mut log).is_ok() {
            changed += 1;
        }
    }
    for id in unsource {
        let _ = component.set_source(SourceTarget::Material(id), Some(from.clone()), &mut log);
    }
    changed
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
    let (component, name, from) = source.fetch_marked_component(entry)?;
    editor.import_component_sourced(model, &component, &name, from)
}

/// What the Library window's details pane shows for an item besides the entry (title, tags and
/// thumbnail come from the entry itself): its description and a few labeled values.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ItemDetails {
    /// The item's description (may be empty).
    pub description: String,
    /// Label and value, in display order; see [`item_rows`].
    pub rows: Vec<(String, String)>,
    /// Why the selected version is refused (its signature), in the words the window shows;
    /// `rows` is then empty. `None` when the version may be installed.
    pub refused: Option<String>,
}

/// A length in meters as text: 1 m or more as meters with at most 2 decimals (`2.44 m`, `3 m`),
/// less as millimeters with at most 1 decimal (`38.1 mm`, `600 mm`). No trailing zeros.
pub fn format_length(meters: f64) -> String {
    fn trimmed(value: f64, decimals: usize, unit: &str) -> String {
        let mut text = format!("{value:.decimals$}");
        if text.contains('.') {
            while text.ends_with('0') {
                text.pop();
            }
            if text.ends_with('.') {
                text.pop();
            }
        }
        format!("{text} {unit}")
    }
    if meters >= 1.0 {
        trimmed(meters, 2, "m")
    } else {
        trimmed(meters * 1000.0, 1, "mm")
    }
}

/// The labeled values of an item of `kind` from its version's attributes, in display order; see
/// the spec for the rows of each kind. Attributes that are missing or of the wrong type are
/// left out; never fails.
pub fn item_rows(kind: &Kind, attributes: &BTreeMap<String, Value>) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    let pair = |key: &str| -> Option<(f64, f64)> {
        let items = present(attributes, key)?.as_array()?;
        if items.len() != 2 {
            return None;
        }
        let a = items[0]
            .as_f64()
            .filter(|number| number.is_finite() && *number > 0.0)?;
        let b = items[1]
            .as_f64()
            .filter(|number| number.is_finite() && *number > 0.0)?;
        Some((a, b))
    };
    let string = |key: &str| {
        present(attributes, key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let number = |key: &str| {
        present(attributes, key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
    };
    match kind {
        Kind::Component => {}
        Kind::Material => {
            match pair("texture_size_m") {
                Some((a, b)) => rows.push((
                    "Texture size".to_string(),
                    format!("{} x {}", format_length(a), format_length(b)),
                )),
                None => rows.push(("Texture".to_string(), "None".to_string())),
            }
            if let Some(value) = string("wood.species") {
                rows.push(("Species".to_string(), value));
            }
            if let Some(value) = string("wood.cut") {
                rows.push(("Cut".to_string(), value));
            }
            if let Some(value) = string("finish") {
                rows.push(("Finish".to_string(), value));
            }
        }
        Kind::Stock => {
            if let Some(value) = string("nominal") {
                rows.push(("Nominal".to_string(), value));
            }
            if let Some(value) = number("thickness_m") {
                rows.push(("Thickness".to_string(), format_length(value)));
            }
            if let Some(value) = number("width_m") {
                rows.push(("Width".to_string(), format_length(value)));
            }
            if let Some(items) = present(attributes, "lengths_m").and_then(Value::as_array) {
                let mut lengths = Vec::new();
                let mut valid = true;
                for item in items {
                    match item.as_f64().filter(|value| value.is_finite()) {
                        Some(value) => lengths.push(format_length(value)),
                        None => {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid && !lengths.is_empty() {
                    rows.push(("Lengths".to_string(), lengths.join(", ")));
                }
            }
            if let Some((a, b)) = pair("sheet_size_m") {
                rows.push((
                    "Sheet size".to_string(),
                    format!("{} x {}", format_length(a), format_length(b)),
                ));
            }
            if let Some(grain) = string("grain") {
                let text = match grain.as_str() {
                    "length" => Some("Along the length"),
                    "width" => Some("Across the width"),
                    "none" => Some("None"),
                    _ => None,
                };
                if let Some(text) = text {
                    rows.push(("Grain".to_string(), text.to_string()));
                }
            }
        }
        Kind::Other(_) => {}
    }
    rows
}

impl LibrarySource {
    /// The library's title from its handshake as stored in the cache; `None` when no handshake
    /// has been stored yet. Sends no request.
    pub fn title(&self) -> Option<String> {
        self.client.library_title()
    }

    /// The details of `entry`: the description of its item and `item_rows` of the version the
    /// entry names. `Err` is one line naming the entry's title.
    pub fn details(&self, entry: &LibraryEntry) -> Result<ItemDetails, String> {
        let id = Id::new(&entry.item).map_err(|error| format!("{}: {error}", entry.title))?;
        let item = self
            .client
            .item(&id)
            .map_err(|error| format!("{}: {error}", entry.title))?
            .value
            .item;
        match self.read_version_problem(
            &entry.item,
            entry.version,
            &entry.title,
            entry.kind.clone(),
        ) {
            Ok(version) => Ok(ItemDetails {
                description: item.description,
                rows: item_rows(&entry.kind, &version.attributes),
                refused: None,
            }),
            Err(VersionProblem::Refused(refused)) => Ok(ItemDetails {
                description: item.description,
                rows: Vec::new(),
                refused: Some(refused),
            }),
            Err(VersionProblem::Other(error)) => Err(error),
        }
    }
}
