// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! File handling without a window. See docs/specs/m17-split-app-files.md.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use drydock::document::{Document, FileKind};
use drydock::editor::Editor;
use drydock::file_dialogs::SaveMode;
use drydock::files::*;
use drydock::mesh_export::{ExportFormat, ExportOptions, StlLayout};
use drydock::mesh_import::MeshUnit;
use drydock::picker::{PickKind, PickPurpose};
use drydock::recent::RecentFiles;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("m17-files-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A copy of the fixture `name` in `dir`.
fn copy(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixture(name), &path).unwrap();
    path
}

/// An ASCII STL of one tetrahedron.
fn write_stl(dir: &Path) -> PathBuf {
    let p = [[0, 0, 0], [10, 0, 0], [0, 10, 0], [0, 0, 10]];
    let mut text = String::from("solid t\n");
    for face in [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]] {
        text.push_str("facet normal 0 0 0\nouter loop\n");
        for i in face {
            let [x, y, z]: [i32; 3] = p[i];
            text.push_str(&format!("vertex {x} {y} {z}\n"));
        }
        text.push_str("endloop\nendfacet\n");
    }
    text.push_str("endsolid t\n");
    let path = dir.join("tet.stl");
    std::fs::write(&path, text).unwrap();
    path
}

/// Start loading and wait until `done` has run.
fn load(path: PathBuf, unit: Option<MeshUnit>) -> (Loading, Result<Document, String>) {
    let (sender, receiver) = mpsc::channel();
    let loading = Loading::start(path, unit, move || sender.send(()).unwrap());
    receiver.recv_timeout(Duration::from_secs(30)).unwrap();
    let result = loading.poll().expect("done runs after the result is sent");
    (loading, result)
}

fn options(format: ExportFormat, layout: StlLayout) -> ExportOptions {
    ExportOptions {
        format,
        layout,
        ..ExportOptions::new(format)
    }
}

#[test]
fn file_name_is_the_last_part_or_the_whole_path() {
    assert_eq!(file_name(Path::new("/a/b.drydock")), "b.drydock");
    assert_eq!(file_name(Path::new("/")), "/");
}

#[test]
fn loading_reads_on_another_thread() {
    let path = fixture("slab.drydock");
    let (loading, result) = load(path.clone(), None);
    assert_eq!(loading.path(), path);
    let document = result.unwrap();
    assert_eq!(document.path, path);
    assert_eq!(document.kind, FileKind::Native);
}

#[test]
fn loading_a_missing_file_gives_the_message_open_gives() {
    let path = scratch("missing").join("none.drydock");
    let (_, result) = load(path.clone(), None);
    assert_eq!(result.err(), Document::open(&path).err());
}

#[test]
fn loading_a_mesh_uses_the_unit() {
    let stl = write_stl(&scratch("unit"));
    let (_, result) = load(stl.clone(), Some(MeshUnit::Inches));
    let inches = result.unwrap();
    let expected = Document::open_mesh(&stl, MeshUnit::Inches).unwrap();
    assert_eq!(inches.stats, expected.stats);
    assert_ne!(
        inches.stats,
        Document::open_mesh(&stl, MeshUnit::default())
            .unwrap()
            .stats
    );
}

#[test]
fn only_meshes_without_a_unit_ask_for_one() {
    let stl = Path::new("/x/part.stl");
    let prompt = UnitsPrompt::needed(stl, UnitsPurpose::Import, MeshUnit::Inches).unwrap();
    assert_eq!(prompt.path, stl);
    assert_eq!(prompt.purpose, UnitsPurpose::Import);
    assert_eq!(prompt.unit, MeshUnit::Inches);
    for name in ["/x/part.drydock", "/x/part.3mf", "/x/part.dae"] {
        assert!(
            UnitsPrompt::needed(Path::new(name), UnitsPurpose::Open, MeshUnit::Inches).is_none(),
            "{name}"
        );
    }
}

#[test]
fn pickers_start_in_the_documents_folder_when_it_exists() {
    let dir = scratch("folder");
    assert_eq!(start_folder(Some(&dir.join("a.drydock"))), dir);
    let here = std::env::current_dir().unwrap();
    assert_eq!(start_folder(Some(Path::new("/no/such/a.drydock"))), here);
    assert_eq!(start_folder(None), here);
}

#[test]
fn save_model_suggests_the_native_name() {
    let dir = scratch("save-name");
    let request = save_model_request(&dir.join("shed.dae"));
    assert_eq!(request.purpose, PickPurpose::Save(SaveMode::Model));
    assert_eq!(request.dir, dir);
    assert_eq!(request.name, "shed.drydock");
}

#[test]
fn export_requests_pick_a_file_or_a_folder() {
    let dir = scratch("export-name");
    let path = dir.join("shed.drydock");
    let one = options(ExportFormat::Stl, StlLayout::SingleFile);
    let request = export_request(&path, one);
    assert_eq!(request.purpose, PickPurpose::Save(SaveMode::Export(one)));
    assert_eq!(request.kind, PickKind::SaveFile);
    assert_eq!(request.name, "shed.stl");
    assert_eq!(request.dir, dir);

    let each = options(ExportFormat::Stl, StlLayout::OneFilePerObject);
    let request = export_request(&path, each);
    assert_eq!(
        request.purpose,
        PickPurpose::Save(SaveMode::ExportFolder(each))
    );
    assert_eq!(request.kind, PickKind::Folder);

    let package = options(ExportFormat::ThreeMf, StlLayout::OneFilePerObject);
    let request = export_request(&path, package);
    assert_eq!(
        request.purpose,
        PickPurpose::Save(SaveMode::Export(package))
    );
}

#[test]
fn the_cut_list_name_comes_from_the_document() {
    let dir = scratch("csv-name");
    let request = csv_request(&dir.join("shed.drydock"));
    assert_eq!(request.purpose, PickPurpose::Save(SaveMode::Csv));
    assert_eq!(request.name, "shed-cut-list.csv");
    assert_eq!(request.dir, dir);
}

#[test]
fn save_asks_for_a_name_for_a_new_model_and_a_dae() {
    let mut document = Document::new_empty();
    assert_eq!(save(&mut document, 0), Ok(Saved::NeedsName));

    let dir = scratch("dae");
    let dae = copy(&dir, "slab.dae");
    let before = std::fs::read(&dae).unwrap();
    let mut document = Document::open(&dae).unwrap();
    assert_eq!(save(&mut document, 0), Ok(Saved::NeedsName));
    assert_eq!(std::fs::read(&dae).unwrap(), before);
}

#[test]
fn save_writes_a_native_document_and_marks_the_undo_state() {
    let dir = scratch("save");
    let path = copy(&dir, "slab.drydock");
    let mut document = Document::open(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    document.modified = true;
    assert_eq!(save(&mut document, 7), Ok(Saved::Written(path.clone())));
    assert!(path.is_file());
    assert!(!document.modified);
    document.sync_modified(7);
    assert!(!document.modified);
    document.sync_modified(8);
    assert!(document.modified);
}

#[test]
fn a_failed_save_keeps_the_document_modified() {
    let dir = scratch("save-fail");
    let path = copy(&dir, "slab.drydock");
    let mut document = Document::open(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    document.modified = true;
    let message = save(&mut document, 1).unwrap_err();
    assert!(message.contains("slab.drydock"), "{message}");
    assert!(document.modified);
    let message = save_as(&mut document, &dir.join("other"), 1).unwrap_err();
    assert!(message.contains("other.drydock"), "{message}");
    assert_eq!(document.path, path);
}

#[test]
fn save_as_writes_the_native_path_and_marks_the_undo_state() {
    let dir = scratch("save-as");
    let mut document = Document::open(&fixture("slab.dae")).unwrap();
    let written = save_as(&mut document, &dir.join("copy"), 3).unwrap();
    assert_eq!(written, dir.join("copy.drydock"));
    assert_eq!(document.path, written);
    assert!(written.is_file());
    document.sync_modified(3);
    assert!(!document.modified);
}

#[test]
fn export_writes_the_file_and_returns_the_status_line() {
    let dir = scratch("export");
    // A solid; the fixtures are not.
    let document = Document::open_mesh(&write_stl(&dir), MeshUnit::default()).unwrap();
    let path = dir.join("out.stl");
    let one = options(ExportFormat::Stl, StlLayout::SingleFile);
    let note = export(&document, &[], &one, &path).unwrap();
    assert!(path.is_file());
    let report = drydock::mesh_export::export(
        document.kernel.as_ref().unwrap(),
        &[],
        &one,
        &scratch("export-again").join("out.stl"),
    )
    .unwrap();
    assert_eq!(note, drydock::mesh_export::status_message(&report, &one));
}

#[test]
fn export_without_a_model_says_so() {
    let mut document = Document::open(&fixture("slab.drydock")).unwrap();
    document.kernel = None;
    let one = options(ExportFormat::Stl, StlLayout::SingleFile);
    let result = export(&document, &[], &one, &scratch("none").join("a.stl"));
    assert_eq!(result, Err("slab.drydock: no model".to_owned()));
}

#[test]
fn writing_the_csv_reports_the_name_or_the_path() {
    let dir = scratch("csv");
    let path = dir.join("list.csv");
    assert_eq!(write_csv(&path, "a,b\n"), Ok("Saved list.csv".to_owned()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a,b\n");
    let bad = dir.join("no/list.csv");
    let message = write_csv(&bad, "a").unwrap_err();
    assert!(
        message.starts_with(&format!("{}: ", bad.display())),
        "{message}"
    );
}

#[test]
fn imports_need_an_open_model() {
    let dae = fixture("slab.dae");
    let expected = Err("slab.dae: no open model".to_owned());
    assert_eq!(import_component(None, None, &dae), expected);
    let mut editor = Editor::new();
    assert_eq!(import_component(Some(&mut editor), None, &dae), expected);

    let mut document = Document::new_empty();
    assert_eq!(
        import_meshes(None, Some(&mut document), &dae, MeshUnit::default()),
        expected
    );
    document.kernel = None;
    assert_eq!(
        import_component(Some(&mut editor), Some(&mut document), &dae),
        Err("slab.dae: no model".to_owned())
    );
    document.kernel_error = Some("why".to_owned());
    assert_eq!(
        import_meshes(
            Some(&mut editor),
            Some(&mut document),
            &dae,
            MeshUnit::default()
        ),
        Err("why".to_owned())
    );
}

#[test]
fn imports_add_to_the_open_model() {
    let dir = scratch("import");
    let mut editor = Editor::new();
    let mut document = Document::new_empty();
    import_component(Some(&mut editor), Some(&mut document), &fixture("slab.dae")).unwrap();

    let state = editor.undo_stack().state();
    let stl = write_stl(&dir);
    import_meshes(
        Some(&mut editor),
        Some(&mut document),
        &stl,
        MeshUnit::default(),
    )
    .unwrap();
    assert_ne!(editor.undo_stack().state(), state);
}

#[test]
fn remembering_a_file_stores_the_list() {
    let dir = scratch("recent");
    let store = dir.join("recent-files");
    let file = copy(&dir, "slab.drydock");
    let mut recent = RecentFiles::default();
    remember_recent(&mut recent, Some(&store), &file);
    assert_eq!(recent.paths(), std::slice::from_ref(&file));
    assert_eq!(RecentFiles::load(&store), recent);
    // Without a place to keep it, the list still changes.
    let mut unsaved = RecentFiles::default();
    remember_recent(&mut unsaved, None, &file);
    assert_eq!(unsaved, recent);
}

#[test]
fn picking_a_recent_file_that_is_gone_drops_it() {
    let dir = scratch("pick");
    let store = dir.join("recent-files");
    let kept = copy(&dir, "slab.drydock");
    let gone = dir.join("gone.drydock");
    let mut recent = RecentFiles::default();
    remember_recent(&mut recent, Some(&store), &kept);
    remember_recent(&mut recent, Some(&store), &gone);

    assert_eq!(pick_recent(&mut recent, Some(&store), 5), None);
    assert_eq!(
        pick_recent(&mut recent, Some(&store), 1),
        Some(Ok(kept.clone()))
    );
    assert_eq!(
        pick_recent(&mut recent, Some(&store), 0),
        Some(Err("Can't find gone.drydock".to_owned()))
    );
    assert_eq!(recent.paths(), std::slice::from_ref(&kept));
    assert_eq!(RecentFiles::load(&store), recent);
}
