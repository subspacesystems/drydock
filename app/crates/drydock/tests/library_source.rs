// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-source, part 1: the library list, listing and fetching components, importing them
//! with a `source` record. Against the fake server from `drydock-library`.
//! See docs/specs/m14-library-source.md.

mod library_common;

use std::fs;
use std::path::Path;

use drydock::editor::Editor;
use drydock::input::EditKey;
use drydock::library_source::*;
use drydock::model_source::{ModelSource, SourceFormat, fetch_component};
use drydock_kernel::format;
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::Model;
use drydock_library::Kind;
use library_common::*;

// ---- the library list ----

#[test]
fn the_built_in_list_has_only_the_official_library() {
    let list = libraries();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, OFFICIAL_LIBRARY_ID);
    assert_eq!(list[0].id, "official");
    assert_eq!(list[0].url, OFFICIAL_LIBRARY_URL);
    assert!(OFFICIAL_LIBRARY_URL.starts_with("https://"));
    assert!(!OFFICIAL_LIBRARY_URL.ends_with('/'));
    assert_eq!(library_url("official"), Some(OFFICIAL_LIBRARY_URL));
    assert_eq!(library_url("other"), None);
    assert_eq!(library_url(""), None);
}

#[test]
fn the_official_url_is_the_drydock_library_host() {
    assert_eq!(
        OFFICIAL_LIBRARY_URL,
        "https://drydock-library.subspacesystems.com"
    );
}

#[test]
fn the_official_url_is_written_once_in_the_app_sources() {
    fn walk(dir: &Path, hits: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, hits);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                for _ in text.matches(OFFICIAL_LIBRARY_URL) {
                    hits.push(path.display().to_string());
                }
            }
        }
    }
    let mut hits = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut hits,
    );
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].ends_with("library_source.rs"));
}

// ---- entry ids ----

#[test]
fn entry_ids_round_trip() {
    assert_eq!(entry_id("component/a/b", 3), "component/a/b#3");
    assert_eq!(
        parse_entry_id("component/a/b#3"),
        Some(("component/a/b".into(), 3))
    );
    assert_eq!(parse_entry_id(&entry_id("x", 12)), Some(("x".into(), 12)));
    for bad in ["x", "#1", "x#0", "x#a", "x#-1", "x#", "x#1.5", ""] {
        assert_eq!(parse_entry_id(bad), None, "{bad:?}");
    }
}

#[test]
fn a_library_entry_gives_its_source_record() {
    let w = world();
    let entry = w.entry(Kind::Component, HINGE);
    assert_eq!(
        entry.source("official"),
        Source::new("official", HINGE, "2")
    );
    assert_eq!(entry.source("mine"), Source::new("mine", HINGE, "2"));
    assert_eq!(
        w.source.source_of(&w.source_entry(HINGE)),
        Some(Source::new("official", HINGE, "2"))
    );
}

// ---- listing ----

#[test]
fn the_source_is_named_library_and_sends_nothing_when_made() {
    let w = world();
    assert_eq!(w.source.name(), "Library");
    assert_eq!(w.source.library(), "official");
    assert!(w.server.urls().is_empty());
    assert!(!w.files.exists());
}

#[test]
fn list_gives_the_components_in_id_order_over_all_pages() {
    let w = world();
    let list = w.source.list("").unwrap();
    let ids: Vec<&str> = list.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            format!("{HINGE}#2"),
            format!("{BIG_TEX}#1"),
            format!("{NEWER}#1"),
            format!("{NO_MODEL}#1"),
            format!("{ODD}#1"),
        ]
    );
    let hinge = &list[0];
    assert_eq!(hinge.title, "Euro hinge 35 mm");
    assert_eq!(hinge.format, Some(SourceFormat::Native));
    // 5 components at 2 a page: three catalog requests, all asking for components.
    let catalog: Vec<String> = w
        .server
        .urls()
        .into_iter()
        .filter(|u| u.contains("/v1/catalog"))
        .collect();
    assert_eq!(catalog.len(), 3, "{catalog:?}");
    assert!(catalog.iter().all(|u| u.contains("kind=component")));
}

#[test]
fn list_searches_titles_tags_and_categories_and_blank_means_all() {
    let w = world();
    let titles = |q: &str| -> Vec<String> {
        w.source
            .list(q)
            .unwrap()
            .into_iter()
            .map(|e| e.title)
            .collect()
    };
    assert_eq!(titles("hinge"), vec!["Euro hinge 35 mm"]);
    assert_eq!(titles("HARDWARE"), vec!["Euro hinge 35 mm"]);
    assert_eq!(titles("Hinges"), vec!["Euro hinge 35 mm"]);
    assert!(titles("no such thing").is_empty());
    assert_eq!(titles("   "), titles(""));
    assert_eq!(titles("  hinge  "), vec!["Euro hinge 35 mm"]);
}

#[test]
fn listing_never_reads_model_files() {
    let w = world();
    w.source.list("").unwrap();
    w.source.list("hinge").unwrap();
    assert!(
        w.server.urls().iter().all(|u| !u.contains("/blobs/")),
        "{:?}",
        w.server.urls()
    );
    // Words that only occur inside a model file's bytes find nothing.
    assert!(w.source.list("drydock-model").unwrap().is_empty());
}

#[test]
fn entries_filter_by_kind_and_skip_unknown_kinds() {
    let w = world();
    let materials = w.source.entries("", Kind::Material).unwrap();
    let items: Vec<&str> = materials.iter().map(|e| e.item.as_str()).collect();
    assert_eq!(
        items,
        vec![BIG_MAT, BMP, BAD_COLOR, NO_SIZE, SIZE_ONLY, RED, OAK]
    );
    let oak = materials.iter().find(|e| e.item == OAK).unwrap();
    assert_eq!(oak.version, 2);
    assert_eq!(oak.title, "White oak");
    assert_eq!(oak.kind, Kind::Material);
    assert!(oak.tags.contains(&"material".to_string()));
    let stock = w.source.entries("", Kind::Stock).unwrap();
    assert_eq!(stock.len(), 6);
    assert!(stock.iter().all(|e| e.kind == Kind::Stock));
    assert!(
        w.source
            .entries("", Kind::Other("parametric".into()))
            .unwrap()
            .iter()
            .all(|e| e.item == FUTURE)
    );
}

#[test]
fn a_search_reads_at_most_twenty_pages() {
    let w = world();
    w.server.set_page_size(1);
    for n in 0..30 {
        let item = format!("component/many/item-{n:02}");
        w.server.add_item(
            drydock_library::Item {
                id: id(&item),
                kind: Kind::Component,
                title: format!("Many {n}"),
                description: String::new(),
                tags: vec![],
                category: String::new(),
                region: None,
                license: "CC0-1.0".into(),
                provenance: drydock_library::Provenance {
                    author: "t".into(),
                    source_url: None,
                    method: None,
                },
                latest: 1,
            },
            vec![],
        );
    }
    assert_eq!(MAX_LIST_PAGES, 20);
    assert_eq!(w.source.list("").unwrap().len(), MAX_LIST_PAGES);
}

#[test]
fn listing_works_from_the_cache_when_the_library_is_gone() {
    let w = world();
    let before = w.source.list("").unwrap();
    w.server.set_offline(true);
    w.server.clear_requests();
    assert_eq!(w.source.list("").unwrap(), before);
    assert!(w.server.urls().is_empty(), "fresh answers need no request");
    // After the freshness window the old answers still serve.
    w.clock.advance(10_000);
    assert_eq!(w.source.list("").unwrap(), before);
}

#[test]
fn an_unreachable_library_with_nothing_cached_is_a_one_line_error() {
    let w = world();
    w.server.set_offline(true);
    let error = w.source.list("").unwrap_err();
    assert!(error.starts_with("Library: "), "{error}");
    assert!(!error.contains('\n'));
}

// ---- fetching a component ----

#[test]
fn fetch_unpacks_the_version_and_returns_its_model() {
    let w = world();
    let entry = w.source_entry(HINGE);
    let fetched = w.source.fetch(&entry).unwrap();
    assert_eq!(fetched.file_name, "Euro hinge 35 mm.drydock");
    assert_eq!(fetched.format, SourceFormat::Native);
    assert_eq!(fetched.bytes, w.hinge_v2);
    let origin = fetched.origin.clone().expect("origin");
    assert!(origin.starts_with(w.files.join("components")), "{origin:?}");
    assert!(origin.ends_with("model.drydock"));
    assert_eq!(fs::read(&origin).unwrap(), w.hinge_v2);
    // The version's other files sit next to it at their own paths; the thumbnail is not fetched.
    let dir = origin.parent().unwrap();
    assert!(dir.join("textures/grain.png").is_file());
    assert!(!dir.join("thumb.png").exists());
    assert!(
        w.server
            .urls()
            .iter()
            .filter(|u| u.contains("/blobs/"))
            .count()
            == 2
    );
    // The model reads.
    assert!(
        fetched
            .into_model(drydock::mesh_import::MeshUnit::default())
            .is_ok()
    );
}

#[test]
fn fetch_gets_the_version_the_entry_names_not_the_latest() {
    let w = world();
    let mut entry = w.source_entry(HINGE);
    entry.id = entry_id(HINGE, 1);
    let fetched = w.source.fetch(&entry).unwrap();
    assert_eq!(fetched.bytes, w.hinge_v1);
    let latest = w.source.fetch(&w.source_entry(HINGE)).unwrap();
    assert_ne!(
        fetched.origin.unwrap().parent().unwrap(),
        latest.origin.unwrap().parent().unwrap(),
        "each version has its own folder"
    );
    assert_eq!(
        w.source.source_of(&entry),
        Some(Source::new("official", HINGE, "1"))
    );
}

#[test]
fn fetch_component_works_on_the_library_source_unchanged() {
    let w = world();
    let (model, name) = fetch_component(&w.source, &w.source_entry(HINGE)).unwrap();
    assert_eq!(name, "Euro hinge 35 mm");
    assert!(!model.root().is_empty());
}

#[test]
fn a_title_that_is_not_a_file_name_is_cleaned() {
    let w = world();
    let fetched = w.source.fetch(&w.source_entry(ODD)).unwrap();
    assert_eq!(fetched.file_name, "A_B_ c_.drydock");
    let (_, name) = fetch_component(&w.source, &w.source_entry(ODD)).unwrap();
    assert_eq!(name, "A_B_ c_");
}

#[test]
fn fetching_again_works_offline_without_a_request() {
    let w = world();
    let entry = w.source_entry(HINGE);
    let first = w.source.fetch(&entry).unwrap();
    w.server.set_offline(true);
    w.server.clear_requests();
    let again = w.source.fetch(&entry).unwrap();
    assert_eq!(again.bytes, first.bytes);
    assert!(w.server.urls().is_empty(), "{:?}", w.server.urls());
    // A source with an empty cache cannot.
    let error = w.fresh_source().fetch(&entry).unwrap_err();
    assert!(error.contains("Euro hinge 35 mm"), "{error}");
}

#[test]
fn fetch_errors_are_one_line_and_name_the_item() {
    let w = world();
    let cases = [
        (NO_MODEL, "model.drydock"),
        (NEWER, "99.0.0"),
        (BIG_TEX, "Huge texture"),
    ];
    for (item, needle) in cases {
        let entry = w.source_entry(item);
        let error = w.source.fetch(&entry).unwrap_err();
        assert!(!error.contains('\n'), "{error}");
        assert!(error.contains(needle), "{item}: {error}");
        assert!(error.contains(&entry.title), "{item}: {error}");
    }
    // Not a library entry id.
    let mut entry = w.source_entry(HINGE);
    entry.id = "hinge.drydock".into();
    let error = w.source.fetch(&entry).unwrap_err();
    assert!(error.contains("Euro hinge 35 mm"), "{error}");
    // An item the library does not have.
    entry.id = entry_id("component/not/there", 1);
    assert!(w.source.fetch(&entry).is_err());
    // A version the item does not have.
    entry.id = entry_id(HINGE, 9);
    assert!(w.source.fetch(&entry).is_err());
    // A material is not a component.
    entry.id = entry_id(OAK, 1);
    let error = w.source.fetch(&entry).unwrap_err();
    assert!(error.contains("component"), "{error}");
}

// ---- importing ----

#[test]
fn import_adds_a_named_definition_with_its_source_in_one_undo_step() {
    let w = world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let definition =
        import_library_component(&mut editor, &mut model, &w.source, &w.source_entry(HINGE))
            .unwrap();
    assert_eq!(
        model.definition(definition).unwrap().name,
        "Euro hinge 35 mm"
    );
    assert_eq!(
        model.source(SourceTarget::Definition(definition)),
        Some(&Source::new("official", HINGE, "2"))
    );
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.undo_stack().undo_label(), Some("Import Component"));
    assert!(editor.message().is_none());

    editor.key(EditKey::Undo, &mut model);
    assert!(model.definition(definition).is_none());
    assert_eq!(model.sources().count(), 0);
    editor.key(EditKey::Redo, &mut model);
    assert_eq!(
        model.source(SourceTarget::Definition(definition)),
        Some(&Source::new("official", HINGE, "2"))
    );
}

#[test]
fn importing_twice_reuses_the_definition_with_that_source() {
    // m14-library-insert-unwrap: the same library, item and version is the same definition.
    let w = world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let entry = w.source_entry(HINGE);
    let a = import_library_component(&mut editor, &mut model, &w.source, &entry).unwrap();
    let definitions = model.definitions().count();
    let b = import_library_component(&mut editor, &mut model, &w.source, &entry).unwrap();
    assert_eq!(a, b);
    assert_eq!(model.definitions().count(), definitions);
    assert_eq!(model.sources().count(), 1);
    assert_eq!(editor.undo_stack().undo_count(), 1);
    assert_eq!(editor.placing(), Some(a));
}

#[test]
fn a_failed_import_changes_nothing() {
    let w = world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    for item in [NO_MODEL, NEWER] {
        let entry = w.source_entry(item);
        assert!(import_library_component(&mut editor, &mut model, &w.source, &entry).is_err());
    }
    let mut bad = w.source_entry(HINGE);
    bad.id = "nonsense".into();
    let error = import_library_component(&mut editor, &mut model, &w.source, &bad).unwrap_err();
    assert!(error.contains("Euro hinge 35 mm"), "{error}");
    assert_eq!(model, Model::new());
    assert_eq!(editor.undo_stack().undo_count(), 0);
}

#[test]
fn import_component_sourced_refuses_a_bad_source_before_changing_anything() {
    let (component, _) =
        drydock::components_panel::read_component_source(&slab_path()).expect("fixture");
    let mut editor = Editor::new();
    let mut model = Model::new();
    for bad in [
        Source::new("", HINGE, "1"),
        Source::new("official", "", "1"),
        Source::new("official", HINGE, ""),
        Source::new("official", "a\nb", "1"),
    ] {
        let error = editor
            .import_component_sourced(&mut model, &component, " Chair ", bad)
            .unwrap_err();
        assert_eq!(error, "Can't import Chair: bad library source");
        assert_eq!(
            editor.message(),
            Some("Can't import Chair: bad library source")
        );
        assert_eq!(model, Model::new());
        assert_eq!(editor.undo_stack().undo_count(), 0);
    }
    let error = editor
        .import_component_sourced(&mut model, &component, "", Source::new("", "x", "1"))
        .unwrap_err();
    assert_eq!(error, "Can't import Component: bad library source");

    let id = editor
        .import_component_sourced(
            &mut model,
            &component,
            "Chair",
            Source::new("official", "c/chair", "4"),
        )
        .unwrap();
    assert_eq!(
        model.source(SourceTarget::Definition(id)),
        Some(&Source::new("official", "c/chair", "4"))
    );
    assert_eq!(editor.undo_stack().undo_count(), 1);
}

#[test]
fn the_saved_file_keeps_the_source_and_opens_without_the_library() {
    let w = world();
    let mut editor = Editor::new();
    let mut model = Model::new();
    let definition =
        import_library_component(&mut editor, &mut model, &w.source, &w.source_entry(HINGE))
            .unwrap();
    let text = format::to_text(&model).unwrap();
    assert!(
        text.lines().any(|l| l.starts_with("source definition ")
            && l.ends_with(&format!("\"official\" \"{HINGE}\" \"2\""))),
        "{text}"
    );
    w.server.set_offline(true);
    let back = format::from_text(&text).unwrap();
    assert_eq!(back, model);
    assert_eq!(
        back.source(SourceTarget::Definition(definition)),
        Some(&Source::new("official", HINGE, "2"))
    );
}
