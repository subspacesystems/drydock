// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m14-library-texture-fetch: library textures a model refers to are taken from the library
//! cache or downloaded (hash checked), off the UI thread. See
//! docs/specs/m14-library-texture-fetch.md.

mod library_common;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use drydock::library_source::LibrarySource;
use drydock::texture_fetch::{
    Fetched, Missing, TextureJob, fetch_textures, missing_textures, set_texture_files,
};
use drydock_dae::kernel_scene;
use drydock_kernel::meta::{Source, SourceTarget};
use drydock_kernel::model::*;
use drydock_library::{BlobHash, Kind};
use eframe::egui;
use glam::DVec2;
use library_common::*;

const NOTE: &str = "Some library textures could not be loaded: ";

fn library_material(name: &str, sha: &str, path: &str) -> Material {
    let mut texture = Texture::library(TextureBlob::new(sha, "oak.png"), DVec2::new(0.6, 0.3));
    texture.path = path.to_string();
    let mut material = Material::new(name, [0.75, 0.5, 0.25, 1.0]);
    material.texture = Some(texture);
    material
}

fn add_library_material(
    model: &mut Model,
    name: &str,
    library: Option<&str>,
    sha: &str,
    path: &str,
) -> MaterialId {
    let id = model.add_material(library_material(name, sha, path), &mut ModelEdit::new());
    if let Some(library) = library {
        model
            .set_source(
                SourceTarget::Material(id),
                Some(Source::new(library, "material/wood/white-oak", "2")),
                &mut ModelEdit::new(),
            )
            .unwrap();
    }
    id
}

fn oak_hash(w: &World) -> String {
    BlobHash::of(&w.oak_png).as_str().to_string()
}

fn missing(library: &str, sha: &str) -> Missing {
    Missing {
        library: library.into(),
        sha256: sha.into(),
        file: "oak.png".into(),
    }
}

fn blob_requests(w: &World, sha: &str) -> usize {
    w.server.urls().iter().filter(|u| u.contains(sha)).count()
}

fn scene_textures(model: &Model) -> Vec<Option<PathBuf>> {
    kernel_scene(model)
        .materials
        .iter()
        .map(|m| m.texture.clone())
        .collect()
}

// ---- what is missing ----

#[test]
fn missing_lists_each_library_texture_once_in_material_order() {
    let dir = temp_dir("missing");
    let real = dir.join("real.png");
    fs::write(&real, b"x").unwrap();
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let mut model = Model::new();
    add_library_material(&mut model, "one", Some("official"), &a, "");
    add_library_material(&mut model, "same blob", Some("official"), &a, "");
    add_library_material(
        &mut model,
        "has file",
        Some("official"),
        &b,
        real.to_str().unwrap(),
    );
    add_library_material(
        &mut model,
        "file gone",
        Some("official"),
        &b,
        dir.join("gone.png").to_str().unwrap(),
    );
    add_library_material(&mut model, "no source", None, &a, "");
    let mut own = Material::new("own", [0.1, 0.2, 0.3, 1.0]);
    own.texture = Some(Texture::new("/nowhere/brick.png", DVec2::ONE));
    model.add_material(own, &mut ModelEdit::new());
    model.add_material(
        Material::new("plain", [0.1, 0.2, 0.3, 1.0]),
        &mut ModelEdit::new(),
    );

    assert_eq!(
        missing_textures(&model),
        vec![
            missing("official", &a),
            missing("official", &b), // "file gone": the path is not a file
            missing("unknown", &a),  // no source record
        ]
    );
}

#[test]
fn a_model_with_nothing_missing_lists_nothing() {
    let model = Model::new();
    assert!(missing_textures(&model).is_empty());
}

// ---- getting them ----

#[test]
fn an_empty_cache_downloads_the_texture_and_the_scene_gets_it() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    let mut model = Model::new();
    add_library_material(&mut model, "Oak", Some("official"), &sha, "");
    assert_eq!(scene_textures(&model), vec![None], "color until it arrives");

    let list = missing_textures(&model);
    let fetched = fetch_textures(&[source], &list);
    assert_eq!(fetched.failed, Vec::<String>::new());
    assert_eq!(fetched.note, None);
    assert_eq!(fetched.found.len(), 1);
    let (found_sha, path) = &fetched.found[0];
    assert_eq!(found_sha, &sha);
    assert_eq!(fs::read(path).unwrap(), w.oak_png, "the image, as served");
    assert!(
        path.to_string_lossy()
            .ends_with(&format!("textures/{sha}.png"))
            || path
                .to_string_lossy()
                .ends_with(&format!("textures\\{sha}.png")),
        "{path:?}"
    );
    assert_eq!(blob_requests(&w, &sha), 1);

    // The texture goes into the model and the scene (the app then re-uploads it).
    assert_eq!(set_texture_files(&mut model, &fetched.found), 1);
    assert_eq!(scene_textures(&model), vec![Some(path.clone())]);
    assert!(missing_textures(&model).is_empty());
    assert_eq!(
        set_texture_files(&mut model, &fetched.found),
        0,
        "a material that has its file is left alone"
    );
}

#[test]
fn set_texture_files_fills_every_material_with_that_blob_and_no_other() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let mut model = Model::new();
    add_library_material(&mut model, "one", Some("official"), &a, "");
    add_library_material(&mut model, "two", Some("other"), &a, "");
    add_library_material(&mut model, "three", Some("official"), &b, "");
    let found = vec![(a.clone(), PathBuf::from("/files/textures/a.png"))];
    assert_eq!(set_texture_files(&mut model, &found), 2);
    assert_eq!(
        scene_textures(&model),
        vec![
            Some(PathBuf::from("/files/textures/a.png")),
            Some(PathBuf::from("/files/textures/a.png")),
            None
        ]
    );
}

#[test]
fn a_cached_blob_needs_no_request() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    // Applying the library material fills this source's cache and its textures folder.
    let got = source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let file = PathBuf::from(got.material.texture.unwrap().local_file().unwrap());
    fs::remove_file(&file).unwrap();
    w.server.clear_requests();

    let fetched = fetch_textures(&[source], &[missing("official", &sha)]);
    assert_eq!(fetched.found, vec![(sha.clone(), file.clone())]);
    assert_eq!(fs::read(&file).unwrap(), w.oak_png);
    assert!(w.server.urls().is_empty(), "{:?}", w.server.urls());
}

#[test]
fn a_file_already_there_needs_no_request() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    let got = source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    let file = PathBuf::from(got.material.texture.unwrap().local_file().unwrap());
    w.server.clear_requests();
    let fetched = fetch_textures(&[source], &[missing("official", &sha)]);
    assert_eq!(fetched.found, vec![(sha, file)]);
    assert!(w.server.urls().is_empty(), "{:?}", w.server.urls());
}

#[test]
fn two_references_to_one_blob_download_it_once() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    let mut model = Model::new();
    add_library_material(&mut model, "one", Some("official"), &sha, "");
    add_library_material(&mut model, "two", Some("official"), &sha, "");
    let list = missing_textures(&model);
    assert_eq!(list.len(), 1);
    let fetched = fetch_textures(&[source], &list);
    assert_eq!(fetched.found.len(), 1);
    assert_eq!(blob_requests(&w, &sha), 1);
}

// ---- failures ----

#[test]
fn a_library_that_cannot_be_reached_leaves_the_color_and_one_note() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    w.server.set_offline(true);
    let mut model = Model::new();
    add_library_material(&mut model, "one", Some("official"), &sha, "");
    add_library_material(&mut model, "two", Some("official"), &"c".repeat(64), "");
    let fetched = fetch_textures(&[source], &missing_textures(&model));
    assert!(fetched.found.is_empty());
    assert_eq!(fetched.failed, vec!["official".to_string()]);
    assert_eq!(
        fetched.note,
        Some(format!("{NOTE}official not reachable")),
        "one note for the library, not one per texture"
    );
    assert_eq!(set_texture_files(&mut model, &fetched.found), 0);
    assert_eq!(scene_textures(&model), vec![None, None]);
}

#[test]
fn a_library_this_computer_does_not_know_is_not_asked() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    w.server.clear_requests();
    let fetched = fetch_textures(&[source], &[missing("elsewhere", &sha)]);
    assert!(fetched.found.is_empty());
    assert_eq!(fetched.failed, vec!["elsewhere".to_string()]);
    assert_eq!(fetched.note, Some(format!("{NOTE}elsewhere not reachable")));
    assert!(w.server.urls().is_empty(), "nothing is sent for it");
}

#[test]
fn several_libraries_make_one_note_in_the_order_they_were_needed() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    w.server.set_offline(true);
    let list = [
        missing("elsewhere", &sha),
        missing("official", &"c".repeat(64)),
        missing("elsewhere", &"d".repeat(64)),
    ];
    let fetched = fetch_textures(&[source], &list);
    assert_eq!(
        fetched.failed,
        vec!["elsewhere".to_string(), "official".into()]
    );
    assert_eq!(
        fetched.note,
        Some(format!(
            "{NOTE}elsewhere not reachable, official not reachable"
        ))
    );
}

#[test]
fn one_failing_texture_does_not_stop_the_others() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    let fetched = fetch_textures(
        &[source],
        &[
            missing("official", &"c".repeat(64)),
            missing("official", &sha),
        ],
    );
    assert_eq!(fetched.found.len(), 1, "{fetched:?}");
    assert_eq!(fetched.found[0].0, sha);
    assert_eq!(fetched.failed, vec!["official".to_string()]);
}

#[test]
fn wrong_bytes_are_refused_and_not_cached() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    let hash = BlobHash::new(&sha).unwrap();
    w.server.add_blob_as(&hash, b"this is not the image");
    let fetched = fetch_textures(std::slice::from_ref(&source), &[missing("official", &sha)]);
    assert!(fetched.found.is_empty(), "{fetched:?}");
    assert_eq!(fetched.failed, vec!["official".to_string()]);
    assert!(fetched.note.is_some());

    // The server serves the right image again: it must be asked again (nothing bad was cached).
    w.server.add_blob_as(&hash, &w.oak_png);
    w.server.clear_requests();
    let fetched = fetch_textures(&[source], &[missing("official", &sha)]);
    assert_eq!(fetched.found.len(), 1, "{fetched:?}");
    assert_eq!(fs::read(&fetched.found[0].1).unwrap(), w.oak_png);
    assert_eq!(blob_requests(&w, &sha), 1, "{:?}", w.server.urls());
}

#[test]
fn fetch_texture_refuses_a_bad_or_oversized_image_and_writes_nothing() {
    let w = world();
    let source = w.fresh_source();
    let sha = oak_hash(&w);
    let good = source.fetch_texture(&sha, "oak.png").unwrap();
    let folder = good.parent().unwrap().to_path_buf();

    // Not an image, though its hash is right.
    let junk_hash = w.server.add_blob(b"definitely not a png");
    let error = source
        .fetch_texture(junk_hash.as_str(), "junk.png")
        .unwrap_err();
    assert!(!error.is_empty());

    // An image over the pixel limit (4097 x 1).
    let big_hash = w.server.add_blob(&png(4097, 1));
    assert!(source.fetch_texture(big_hash.as_str(), "big.png").is_err());

    // A file name that is not a png or jpeg.
    assert!(source.fetch_texture(&sha, "oak.bmp").is_err());

    let names: Vec<_> = fs::read_dir(&folder).unwrap().collect();
    assert_eq!(names.len(), 1, "only the good image is on disk: {names:?}");
}

#[test]
fn fetch_texture_writes_the_file_a_material_would_get() {
    let w = world();
    let sha = oak_hash(&w);
    let source = w.fresh_source();
    let path = source.fetch_texture(&sha, "oak.png").unwrap();
    let again = source.fetch_texture(&sha, "oak.png").unwrap();
    assert_eq!(path, again);
    let material = source
        .fetch_material(&w.entry(Kind::Material, OAK))
        .unwrap();
    assert_eq!(
        material
            .material
            .texture
            .unwrap()
            .local_file()
            .map(PathBuf::from),
        Some(path),
        "the same file, so a model opened on this computer finds it either way"
    );
}

// ---- off the UI thread ----

fn wait(job: &mut TextureJob) -> Fetched {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(done) = job.poll() {
            return done;
        }
        assert!(Instant::now() < deadline, "the job never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_job_reports_once_and_asks_for_a_repaint() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    let ctx = egui::Context::default();
    let repaint = Arc::new(AtomicBool::new(false));
    let flag = repaint.clone();
    ctx.set_request_repaint_callback(move |_| flag.store(true, Ordering::SeqCst));

    let mut job = TextureJob::start(&ctx, vec![source], vec![missing("official", &sha)]);
    let done = wait(&mut job);
    assert_eq!(done.found.len(), 1, "{done:?}");
    assert!(
        repaint.load(Ordering::SeqCst),
        "the UI is asked to draw again"
    );
    assert_eq!(job.poll(), None, "reported only once");
}

#[test]
fn a_job_with_an_unreachable_library_reports_the_note() {
    let w = world();
    let sha = oak_hash(&w);
    let source = Arc::new(w.fresh_source());
    w.server.set_offline(true);
    let ctx = egui::Context::default();
    let mut job = TextureJob::start(&ctx, vec![source], vec![missing("official", &sha)]);
    let done = wait(&mut job);
    assert!(done.found.is_empty());
    assert_eq!(done.note, Some(format!("{NOTE}official not reachable")));
}
