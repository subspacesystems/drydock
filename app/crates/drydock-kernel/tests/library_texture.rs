// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Library textures kept as blob references, and native format version 11
//! (`docs/specs/m14-library-texture-ref.md`, `docs/format.md`).

use std::collections::BTreeMap;

use drydock_kernel::copy::{Clipboard, extract, import_component, insert};
use drydock_kernel::format::*;
use drydock_kernel::meta::*;
use drydock_kernel::model::*;
use drydock_kernel::paint::{self, PaintError};
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use glam::{DMat4, DVec2, DVec3};
use proptest::prelude::*;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const SHA2: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const OAK_COLOR: [f32; 4] = [0.75, 0.5, 0.25, 1.0];

/// Where the library put Oak's image on the computer that added it.
fn cache_file() -> String {
    format!("/home/me/.cache/drydock/library/files/textures/{SHA}.png")
}

fn oak_blob() -> TextureBlob {
    TextureBlob::new(SHA, "oak.png")
}

fn oak_source() -> Source {
    Source::new("official", "oak-white", "2")
}

/// The library Oak with its image at `path` on this computer ("" for none).
fn library_oak(path: &str) -> Material {
    let mut texture = Texture::library(oak_blob(), DVec2::new(0.6, 0.3));
    texture.path = path.to_string();
    let mut material = Material::new("Oak", OAK_COLOR);
    material.texture = Some(texture);
    material
}

fn brick() -> Material {
    let mut material = Material::new("Brick", [1.0, 1.0, 1.0, 1.0]);
    material.texture = Some(Texture::new("brick.png", DVec2::new(1.0, 0.25)));
    material
}

fn add(model: &mut Model, material: Material) -> MaterialId {
    model.add_material(material, &mut ModelEdit::new())
}

fn give_source(model: &mut Model, id: MaterialId, source: Source) {
    model
        .set_source(
            SourceTarget::Material(id),
            Some(source),
            &mut ModelEdit::new(),
        )
        .unwrap();
}

/// A model whose material 0 is the library Oak (image at `path`, with its source).
fn model_with_oak(path: &str) -> Model {
    let mut model = Model::new();
    let oak = add(&mut model, library_oak(path));
    give_source(&mut model, oak, oak_source());
    model
}

/// `model` as a reader gives it back: library textures have no local file.
fn without_local_files(model: &Model) -> Model {
    let mut out = model.clone();
    let changes: Vec<(MaterialId, Material, Material)> = model
        .materials()
        .filter_map(|(id, material)| {
            let texture = material.texture.as_ref()?;
            texture.blob.as_ref()?;
            let mut to = material.clone();
            to.texture.as_mut().unwrap().path = String::new();
            Some((id, material.clone(), to))
        })
        .collect();
    for (id, from, to) in changes {
        out.apply(&ModelRecord::SetMaterial { id, from, to })
            .unwrap();
    }
    out
}

fn texture_of(model: &Model, id: u64) -> Texture {
    model
        .material(MaterialId(id))
        .expect("material")
        .texture
        .clone()
        .expect("texture")
}

fn header(text: &str) -> &str {
    text.lines().next().unwrap()
}

fn read_err(text: &str) -> ReadError {
    match from_text(text) {
        Ok(_) => panic!("read should fail: {text:?}"),
        Err(e) => e,
    }
}

fn err_at(text: &str, line: usize, kind: ReadErrorKind) {
    assert_eq!(read_err(text), ReadError { line, kind }, "{text:?}");
}

// ---- the reference in the model ----

#[test]
fn a_good_blob_is_a_lowercase_sha256_and_a_file_name() {
    assert!(TextureBlob::new(SHA, "oak.png").is_good());
    assert!(TextureBlob::new(SHA2, "textures/grain.jpg").is_good());
    assert!(TextureBlob::new(SHA, "a").is_good());
    assert!(TextureBlob::new(SHA, &"é".repeat(MAX_TEXTURE_FILE / 2)).is_good());
    assert!(TextureBlob::new(SHA, "oak \"quarter\" sawn.png").is_good());

    let upper = SHA.to_uppercase();
    let not_hex = format!("{}g", &SHA[..63]);
    let short = &SHA[..63];
    let long = format!("{SHA}0");
    for sha in ["", short, long.as_str(), upper.as_str(), not_hex.as_str()] {
        assert!(!TextureBlob::new(sha, "oak.png").is_good(), "{sha:?}");
    }
    let too_long = "a".repeat(MAX_TEXTURE_FILE + 1);
    for file in [
        "",
        "oak\n.png",
        "oak\u{7f}.png",
        "\toak.png",
        too_long.as_str(),
    ] {
        assert!(!TextureBlob::new(SHA, file).is_good(), "{file:?}");
    }
}

#[test]
fn a_texture_is_either_the_users_own_or_a_library_blob() {
    let own = Texture::new("brick.png", DVec2::ONE);
    assert_eq!(own.blob, None);
    assert_eq!(own.local_file(), Some("brick.png"));
    assert_eq!(Texture::from("brick.png"), own);

    let library = Texture::library(oak_blob(), DVec2::new(0.6, 0.3));
    assert_eq!(library.blob, Some(oak_blob()));
    assert_eq!(library.path, "");
    assert_eq!(library.local_file(), None);
    assert_eq!(library.size, DVec2::new(0.6, 0.3));
}

#[test]
fn the_model_refuses_a_bad_blob() {
    let mut bad = library_oak("");
    bad.texture.as_mut().unwrap().blob = Some(TextureBlob::new(&SHA.to_uppercase(), "oak.png"));
    let mut no_file = library_oak("");
    no_file.texture.as_mut().unwrap().blob = Some(TextureBlob::new(SHA, ""));

    for material in [bad.clone(), no_file.clone()] {
        let mut model = Model::new();
        assert_eq!(
            model.apply(&ModelRecord::AddMaterial(MaterialId(0), material.clone())),
            Err(ModelError::BadTexture)
        );
        assert_eq!(model.materials().count(), 0);

        let mut undo = UndoStack::new();
        assert_eq!(
            paint::create_material(&mut model, material.clone(), &mut undo, "New"),
            Err(PaintError::Model(ModelError::BadTexture))
        );
        assert_eq!(model.materials().count(), 0);

        let good = paint::create_material(&mut model, library_oak(""), &mut undo, "New").unwrap();
        assert_eq!(
            model.apply(&ModelRecord::SetMaterial {
                id: good,
                from: library_oak(""),
                to: material.clone(),
            }),
            Err(ModelError::BadTexture)
        );
        assert_eq!(
            paint::edit_material(&mut model, good, material, &mut undo, "Edit"),
            Err(PaintError::Model(ModelError::BadTexture))
        );
        assert_eq!(model.material(good), Some(&library_oak("")));
    }
}

#[test]
fn a_library_texture_needs_no_local_file_and_a_good_size() {
    let mut model = Model::new();
    let mut undo = UndoStack::new();
    for path in ["", cache_file().as_str()] {
        assert!(paint::create_material(&mut model, library_oak(path), &mut undo, "New").is_ok());
    }
    let mut flat = library_oak("");
    flat.texture.as_mut().unwrap().size = DVec2::new(0.0, 1.0);
    assert_eq!(
        paint::create_material(&mut model, flat, &mut undo, "New"),
        Err(PaintError::Model(ModelError::BadTexture))
    );
}

// ---- writing version 11 ----

#[test]
fn the_format_version_is_thirteen() {
    // 13 since `docs/specs/m22-library-instance-material.md`.
    assert_eq!(FORMAT_VERSION, 13);
}

#[test]
fn version_fourteen_is_not_known() {
    err_at(
        "drydock-model 14\nbody root\nend\n",
        1,
        ReadErrorKind::UnsupportedVersion(14),
    );
}

#[test]
fn writes_version_eleven_exactly() {
    let mut model = model_with_oak(&cache_file());
    add(&mut model, brick());
    add(&mut model, Material::new("Paint", [0.5, 0.5, 0.5, 1.0]));
    let expected = format!(
        "drydock-model 11
material 0 0.75 0.5 0.25 1 \"Oak\" library \"{SHA}\" \"oak.png\" 0.6 0.3
source material 0 \"official\" \"oak-white\" \"2\"
material 1 1 1 1 1 \"Brick\" \"brick.png\" 1 0.25
material 2 0.5 0.5 0.5 1 \"Paint\" -
body root
end
"
    );
    let text = to_text(&model).unwrap();
    assert_eq!(text, expected);
    assert!(!text.contains("cache"), "never the local file: {text}");
}

#[test]
fn the_local_file_is_never_written() {
    let a = to_text(&model_with_oak(&cache_file())).unwrap();
    let b = to_text(&model_with_oak("")).unwrap();
    let c = to_text(&model_with_oak("C:\\Users\\me\\oak.png")).unwrap();
    assert_eq!(a, b);
    assert_eq!(a, c);
}

#[test]
fn version_eleven_only_when_a_texture_is_a_library_blob() {
    // A library texture alone (no source, unit size) makes it 11.
    let mut model = Model::new();
    let mut oak = library_oak(&cache_file());
    oak.texture.as_mut().unwrap().size = DVec2::ONE;
    add(&mut model, oak);
    assert_eq!(header(&to_text(&model).unwrap()), "drydock-model 11");

    // The user's own texture with a source stays 10.
    let mut model = Model::new();
    let mut own = Material::new("Oak", OAK_COLOR);
    own.texture = Some(Texture::new(&cache_file(), DVec2::new(0.6, 0.3)));
    let id = add(&mut model, own.clone());
    give_source(&mut model, id, oak_source());
    assert_eq!(header(&to_text(&model).unwrap()), "drydock-model 10");

    // ... and with neither, the size alone makes it 3, a unit texture 1.
    let mut model = Model::new();
    add(&mut model, own);
    assert_eq!(header(&to_text(&model).unwrap()), "drydock-model 3");
    let mut model = Model::new();
    add(&mut model, {
        let mut m = Material::new("Oak", OAK_COLOR);
        m.texture = Some(Texture::from("oak.png"));
        m
    });
    assert_eq!(header(&to_text(&model).unwrap()), "drydock-model 1");

    // Taking the library texture away goes back to 10 (the source stays).
    let mut model = model_with_oak(&cache_file());
    let mut plain = library_oak(&cache_file());
    plain.texture = None;
    model
        .apply(&ModelRecord::SetMaterial {
            id: MaterialId(0),
            from: library_oak(&cache_file()),
            to: plain,
        })
        .unwrap();
    assert_eq!(header(&to_text(&model).unwrap()), "drydock-model 10");
}

// ---- reading version 11 ----

fn v11(oak_line: &str) -> String {
    format!(
        "drydock-model 11\n{oak_line}\nsource material 0 \"official\" \"oak-white\" \"2\"\nbody root\nend\n"
    )
}

#[test]
fn reads_a_library_texture_without_a_local_file() {
    let text = format!(
        "drydock-model 11
material 0 0.75 0.5 0.25 1 \"Oak\" library \"{SHA}\" \"oak.png\" 0.6 0.3
source material 0 \"official\" \"oak-white\" \"2\"
material 1 1 1 1 1 \"Brick\" \"brick.png\" 1 0.25
body root
end
"
    );
    let model = from_text(&text).unwrap();
    assert_eq!(model.material(MaterialId(0)), Some(&library_oak("")));
    assert_eq!(
        model.source(SourceTarget::Material(MaterialId(0))),
        Some(&oak_source())
    );
    assert_eq!(model.material(MaterialId(1)), Some(&brick()));
    assert_eq!(to_text(&model).unwrap(), text);
}

#[test]
fn a_round_trip_keeps_the_reference() {
    let mut model = model_with_oak(&cache_file());
    add(&mut model, brick());
    let mut walnut = Material::new("Walnut", [0.3, 0.2, 0.1, 0.5]);
    walnut.texture = Some(Texture::library(
        TextureBlob::new(SHA2, "textures/walnut \"figured\".jpg"),
        DVec2::new(1.25, 0.125),
    ));
    add(&mut model, walnut);
    let text = to_text(&model).unwrap();
    let back = from_text(&text).unwrap();
    assert_eq!(back, without_local_files(&model));
    assert_eq!(to_text(&back).unwrap(), text);
}

#[test]
fn malformed_library_textures_are_bad_fields() {
    let upper = SHA.to_uppercase();
    let short = &SHA[..63];
    let long = format!("{SHA}0");
    let not_hex = format!("{}g", &SHA[..63]);
    let long_file = "a".repeat(MAX_TEXTURE_FILE + 1);
    let records = [
        // the hash: not 64 lowercase hex digits, or not quoted
        format!("library \"{upper}\" \"oak.png\" 0.6 0.3"),
        format!("library \"{short}\" \"oak.png\" 0.6 0.3"),
        format!("library \"{long}\" \"oak.png\" 0.6 0.3"),
        format!("library \"{not_hex}\" \"oak.png\" 0.6 0.3"),
        "library \"\" \"oak.png\" 0.6 0.3".to_string(),
        format!("library {SHA} \"oak.png\" 0.6 0.3"),
        // the file name: empty, a control character, too long, not quoted
        format!("library \"{SHA}\" \"\" 0.6 0.3"),
        format!("library \"{SHA}\" \"oak\\u{{1}}.png\" 0.6 0.3"),
        format!("library \"{SHA}\" \"{long_file}\" 0.6 0.3"),
        format!("library \"{SHA}\" oak.png 0.6 0.3"),
        // the shape
        format!("library \"{SHA}\" \"oak.png\" 0.6"),
        format!("library \"{SHA}\" \"oak.png\" 0.6 0.3 1"),
        format!("library \"{SHA}\" \"oak.png\""),
        format!("library \"{SHA}\" 0.6 0.3"),
        format!("library \"{SHA}\" \"oak.png\" x 0.3"),
        format!("library \"{SHA}\" \"oak.png\" 0.6 inf"),
        format!("\"library\" \"{SHA}\" \"oak.png\" 0.6 0.3"),
        format!("blob \"{SHA}\" \"oak.png\" 0.6 0.3"),
    ];
    for texture in records {
        err_at(
            &v11(&format!("material 0 0.75 0.5 0.25 1 \"Oak\" {texture}")),
            2,
            ReadErrorKind::BadField,
        );
    }
}

#[test]
fn a_library_texture_size_the_model_refuses_is_rejected() {
    for size in ["0 0.3", "0.6 -1", "-0 1"] {
        err_at(
            &v11(&format!(
                "material 0 0.75 0.5 0.25 1 \"Oak\" library \"{SHA}\" \"oak.png\" {size}"
            )),
            2,
            ReadErrorKind::Rejected(ModelError::BadTexture),
        );
    }
}

#[test]
fn older_versions_have_no_library_textures() {
    let line = format!("material 0 0.75 0.5 0.25 1 \"Oak\" library \"{SHA}\" \"oak.png\" 0.6 0.3");
    for version in [1, 3, 9, 10] {
        err_at(
            &format!("drydock-model {version}\n{line}\nbody root\nend\n"),
            2,
            ReadErrorKind::BadField,
        );
    }
}

#[test]
fn the_users_own_textures_read_as_before_in_version_eleven() {
    let model = from_text(
        "drydock-model 11\nmaterial 0 1 1 1 1 \"Brick\" \"brick.png\" 1 0.25\nmaterial 1 1 1 1 1 \"B\" -\nbody root\nend\n",
    )
    .unwrap();
    assert_eq!(model.material(MaterialId(0)), Some(&brick()));
    assert_eq!(model.material(MaterialId(1)).unwrap().texture, None);
}

// ---- version 10 files: library cache paths become references ----

fn v10_oak(path: &str, source: bool) -> String {
    let source = if source {
        "source material 0 \"official\" \"oak-white\" \"2\"\n"
    } else {
        ""
    };
    format!(
        "drydock-model 10\nmaterial 0 0.75 0.5 0.25 1 \"Oak\" \"{path}\" 0.6 0.3\n{source}body root\nend\n"
    )
}

#[test]
fn a_v10_library_cache_path_becomes_a_reference() {
    let path = format!("../home/worker/.cache/drydock/library/files/textures/{SHA}.png");
    let model = from_text(&v10_oak(&path, true)).unwrap();
    let texture = texture_of(&model, 0);
    assert_eq!(
        texture.blob,
        Some(TextureBlob::new(SHA, &format!("{SHA}.png")))
    );
    // The path stays as read: the app may still find the file there on this computer.
    assert_eq!(texture.path, path);
    assert_eq!(texture.size, DVec2::new(0.6, 0.3));
    assert_eq!(
        model.source(SourceTarget::Material(MaterialId(0))),
        Some(&oak_source())
    );

    // Saving it again writes the reference in version 11, without the path.
    let text = to_text(&model).unwrap();
    assert_eq!(
        text,
        v11(&format!(
            "material 0 0.75 0.5 0.25 1 \"Oak\" library \"{SHA}\" \"{SHA}.png\" 0.6 0.3"
        ))
    );
}

#[test]
fn library_cache_paths_of_every_platform_convert() {
    let paths = [
        format!("/home/me/.cache/drydock/library/files/textures/{SHA}.jpg"),
        format!("library/files/textures/{SHA}.jpeg"),
        // Windows: backslashes (written as `\\` inside a quoted string)
        format!(
            "C:\\\\Users\\\\me\\\\AppData\\\\Local\\\\Drydock\\\\library\\\\files\\\\textures\\\\{SHA}.png"
        ),
        format!("..\\\\..\\\\Drydock\\\\library\\\\files/textures\\\\{SHA}.png"),
    ];
    for path in paths {
        let model = from_text(&v10_oak(&path, true)).unwrap();
        let texture = texture_of(&model, 0);
        let blob = texture
            .blob
            .unwrap_or_else(|| panic!("{path} should convert"));
        assert_eq!(blob.sha256, SHA, "{path}");
        assert_eq!(
            Some(blob.file.as_str()),
            path.rsplit(['/', '\\']).next(),
            "{path}"
        );
    }
}

#[test]
fn the_conversion_waits_for_a_source_record_anywhere_in_the_file() {
    let text = format!(
        "drydock-model 10
material 0 0.75 0.5 0.25 1 \"Oak\" \"library/files/textures/{SHA}.png\" 0.6 0.3
material 1 1 1 1 1 \"Paint\" -
definition 0 component \"Chair\"
source definition 0 \"official\" \"chair\" \"1\"
source material 0 \"official\" \"oak-white\" \"2\"
body root
body 0
end
"
    );
    let model = from_text(&text).unwrap();
    assert_eq!(
        texture_of(&model, 0).blob,
        Some(TextureBlob::new(SHA, &format!("{SHA}.png")))
    );
}

#[test]
fn other_textures_stay_paths() {
    let upper = SHA.to_uppercase();
    let short = &SHA[..63];
    let no_source = format!("library/files/textures/{SHA}.png");
    let cases = [
        // not a hash file name
        format!("library/files/textures/{upper}.png"),
        format!("library/files/textures/{short}.png"),
        format!("library/files/textures/{SHA}.bmp"),
        format!("library/files/textures/{SHA}"),
        format!("library/files/textures/{SHA}.png.png"),
        "library/files/textures/oak.png".to_string(),
        // not inside a library's texture folder
        format!("files/textures/{SHA}.png"),
        format!("library/textures/{SHA}.png"),
        format!("library/files/{SHA}.png"),
        format!("library/files/components/{SHA}.png"),
        format!("library/files/textures/x/{SHA}.png"),
        format!("{SHA}.png"),
    ];
    for path in &cases {
        let model = from_text(&v10_oak(path, true)).unwrap();
        let texture = texture_of(&model, 0);
        assert_eq!(texture, Texture::new(path, DVec2::new(0.6, 0.3)), "{path}");
    }
    // A cache path without a material source.
    let model = from_text(&v10_oak(&no_source, false)).unwrap();
    assert_eq!(texture_of(&model, 0).blob, None);
    // A definition's source doesn't count for material 0.
    let text = format!(
        "drydock-model 10\nmaterial 0 0.75 0.5 0.25 1 \"Oak\" \"{no_source}\" 0.6 0.3\ndefinition 0 component \"Chair\"\nsource definition 0 \"official\" \"oak-white\" \"2\"\nbody root\nbody 0\nend\n"
    );
    assert_eq!(texture_of(&from_text(&text).unwrap(), 0).blob, None);
    // Version 11 files are never converted: a path there is the user's own texture.
    let text = v10_oak(&no_source, true).replacen("drydock-model 10", "drydock-model 11", 1);
    let model = from_text(&text).unwrap();
    assert_eq!(
        texture_of(&model, 0),
        Texture::new(&no_source, DVec2::new(0.6, 0.3))
    );
}

// ---- copies ----

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// One square face in the root at height `z`; returns it.
fn square(model: &mut Model, z: f64) -> FaceId {
    let mut edit = ModelEdit::new();
    model
        .edit_geometry(BodyId::Root, &mut edit, |ctx, log| {
            let points = [
                v(0.0, 0.0, z),
                v(1.0, 0.0, z),
                v(1.0, 1.0, z),
                v(0.0, 1.0, z),
            ];
            let vs: Vec<VertexId> = points.iter().map(|&p| ctx.insert_vertex(p, log)).collect();
            let mut uses = Vec::new();
            for i in 0..4 {
                let e = ctx.insert_edge(vs[i], vs[(i + 1) % 4], log).unwrap();
                uses.push(EdgeUse::forward(e));
            }
            ctx.insert_face(
                Face {
                    outer: Loop { uses },
                    inner: vec![],
                },
                log,
            )
            .unwrap()
        })
        .unwrap()
}

fn paint_face(model: &mut Model, face: FaceId, material: MaterialId) {
    let materials = FaceMaterials {
        front: Some(material),
        ..FaceMaterials::default()
    };
    model
        .set_face_materials(BodyId::Root, face, materials, &mut ModelEdit::new())
        .unwrap();
}

/// A model with one face painted with `material` (and `source`, if any); copied to a clipboard.
fn clip_of(material: Material, source: Option<Source>) -> Clipboard {
    let mut model = Model::new();
    let id = add(&mut model, material);
    if let Some(source) = source {
        give_source(&mut model, id, source);
    }
    let face = square(&mut model, 0.0);
    paint_face(&mut model, face, id);
    extract(&model, BodyId::Root, &[Entity::Face(face)]).unwrap()
}

fn paste(target: &mut Model, clip: &Clipboard) {
    let mut undo = UndoStack::new();
    insert(
        target,
        BodyId::Root,
        clip,
        DMat4::from_translation(v(0.0, 0.0, 5.0)),
        &mut undo,
        "Paste",
    )
    .unwrap();
}

fn materials_by_name(model: &Model) -> BTreeMap<String, (Material, Option<Source>)> {
    model
        .materials()
        .map(|(id, m)| {
            (
                m.name.clone(),
                (m.clone(), model.source(SourceTarget::Material(id)).cloned()),
            )
        })
        .collect()
}

fn painted(model: &Model) -> Vec<MaterialId> {
    model
        .root()
        .geometry()
        .faces()
        .filter_map(|(f, _)| model.root().face_materials(f).front)
        .collect()
}

#[test]
fn a_copy_keeps_the_reference_and_the_local_file() {
    let clip = clip_of(library_oak(&cache_file()), Some(oak_source()));
    let (_, (material, source)) = materials_by_name(clip.model()).into_iter().next().unwrap();
    assert_eq!(material, library_oak(&cache_file()));
    assert_eq!(source, Some(oak_source()));

    let mut target = Model::new();
    add(&mut target, Material::new("Paint", [0.1, 0.2, 0.3, 1.0]));
    paste(&mut target, &clip);
    let got = materials_by_name(&target);
    assert_eq!(got["Oak"], (library_oak(&cache_file()), Some(oak_source())));
    assert_eq!(header(&to_text(&target).unwrap()), "drydock-model 11");
}

#[test]
fn a_paste_reuses_the_same_library_texture_whatever_its_local_file() {
    for (here, pasted) in [(String::new(), cache_file()), (cache_file(), String::new())] {
        let mut target = Model::new();
        let oak = add(&mut target, library_oak(&here));
        give_source(&mut target, oak, oak_source());
        paste(
            &mut target,
            &clip_of(library_oak(&pasted), Some(oak_source())),
        );
        assert_eq!(target.materials().count(), 1, "{here:?} <- {pasted:?}");
        // The material here is unchanged and the pasted face uses it.
        assert_eq!(target.material(oak), Some(&library_oak(&here)));
        assert_eq!(painted(&target), vec![oak]);
    }
}

#[test]
fn a_paste_keeps_different_textures_apart() {
    let mut other_blob = library_oak(&cache_file());
    other_blob.texture.as_mut().unwrap().blob = Some(TextureBlob::new(SHA2, "oak.png"));
    let mut other_size = library_oak(&cache_file());
    other_size.texture.as_mut().unwrap().size = DVec2::new(0.5, 0.3);
    let mut own_same_file = library_oak(&cache_file());
    own_same_file.texture.as_mut().unwrap().blob = None;

    for here in [other_blob, other_size, own_same_file] {
        let mut target = Model::new();
        let oak = add(&mut target, here.clone());
        give_source(&mut target, oak, oak_source());
        paste(
            &mut target,
            &clip_of(library_oak(&cache_file()), Some(oak_source())),
        );
        let got = materials_by_name(&target);
        assert_eq!(got.len(), 2, "{here:?}");
        assert_eq!(got["Oak"].0, here);
        let mut pasted = library_oak(&cache_file());
        pasted.name = "Oak 2".into();
        assert_eq!(got["Oak 2"], (pasted, Some(oak_source())));
    }

    // The user's own textures still match only on the same path.
    let mut target = Model::new();
    add(&mut target, brick());
    let mut brick2 = brick();
    brick2.texture.as_mut().unwrap().path = "other/brick.png".into();
    paste(&mut target, &clip_of(brick2.clone(), None));
    brick2.name = "Brick 2".into();
    assert_eq!(materials_by_name(&target)["Brick 2"].0, brick2);
}

#[test]
fn a_component_imported_from_a_saved_file_keeps_the_reference() {
    let mut source = model_with_oak(&cache_file());
    let face = square(&mut source, 0.0);
    paint_face(&mut source, face, MaterialId(0));
    let saved = from_text(&to_text(&source).unwrap()).unwrap();

    let mut target = Model::new();
    let mut undo = UndoStack::new();
    import_component(&mut target, &saved, "Board", &mut undo, "Import").unwrap();
    let got = materials_by_name(&target);
    assert_eq!(got["Oak"], (library_oak(""), Some(oak_source())));
}

// ---- editing a library material ----

#[test]
fn an_edit_that_leaves_the_image_alone_keeps_the_reference() {
    let before = library_oak(&cache_file());
    // The material editor rebuilds the texture from its path and size fields.
    let mut after = Material::new("Red oak", [0.8, 0.4, 0.2, 0.5]);
    after.texture = Some(Texture::new(&cache_file(), DVec2::new(1.2, 0.6)));
    after.keep_library_texture(&before);
    assert_eq!(after.name, "Red oak");
    assert_eq!(after.color, [0.8, 0.4, 0.2, 0.5]);
    let texture = after.texture.unwrap();
    assert_eq!(texture.blob, Some(oak_blob()));
    assert_eq!(texture.path, cache_file());
    assert_eq!(texture.size, DVec2::new(1.2, 0.6));
}

#[test]
fn a_library_texture_without_a_local_file_survives_a_blank_texture_field() {
    let before = library_oak("");
    let mut after = Material::new("Oak", [0.8, 0.4, 0.2, 1.0]);
    after.keep_library_texture(&before);
    assert_eq!(after.texture, before.texture);
    assert_eq!(after.color, [0.8, 0.4, 0.2, 1.0]);
}

#[test]
fn an_edit_that_changes_the_image_drops_the_reference() {
    let before = library_oak(&cache_file());

    // Another file: the user's own texture now.
    let mut after = Material::new("Oak", OAK_COLOR);
    after.texture = Some(Texture::new("my/oak.png", DVec2::ONE));
    let expected = after.clone();
    after.keep_library_texture(&before);
    assert_eq!(after, expected);

    // The texture field cleared while there was a local file: no texture.
    let mut after = Material::new("Oak", OAK_COLOR);
    after.keep_library_texture(&before);
    assert_eq!(after.texture, None);

    // Already a library texture: left alone.
    let mut after = Material::new("Oak", OAK_COLOR);
    after.texture = Some(Texture::library(
        TextureBlob::new(SHA2, "w.png"),
        DVec2::ONE,
    ));
    let expected = after.clone();
    after.keep_library_texture(&before);
    assert_eq!(after, expected);

    // Before was the user's own texture: nothing to keep.
    let mut own = Material::new("Oak", OAK_COLOR);
    own.texture = Some(Texture::new(&cache_file(), DVec2::ONE));
    let mut after = own.clone();
    after.color = [0.1, 0.1, 0.1, 1.0];
    let expected = after.clone();
    after.keep_library_texture(&own);
    assert_eq!(after, expected);
    let mut after = Material::new("Oak", OAK_COLOR);
    after.keep_library_texture(&own);
    assert_eq!(after.texture, None);
}

// ---- properties ----

fn hex_sha() -> impl Strategy<Value = String> {
    "[0-9a-f]{64}"
}

fn file_name() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9 ._/\"\\\\é-]{1,40}"
}

fn size() -> impl Strategy<Value = DVec2> {
    (1e-6f64..1e4, 1e-6f64..1e4).prop_map(|(x, y)| DVec2::new(x, y))
}

#[derive(Clone, Debug)]
enum Look {
    Plain,
    Own(String, DVec2),
    Library(String, String, String, DVec2),
}

fn look() -> impl Strategy<Value = Look> {
    prop_oneof![
        Just(Look::Plain),
        ("[a-z]{1,8}\\.png", size()).prop_map(|(p, s)| Look::Own(p, s)),
        (hex_sha(), file_name(), "(/tmp/[a-z]{1,8}\\.png)?", size())
            .prop_map(|(h, f, p, s)| Look::Library(h, f, p, s)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn library_textures_round_trip(looks in proptest::collection::vec((look(), any::<bool>()), 0..6)) {
        let mut model = Model::new();
        let mut any_blob = false;
        for (i, (look, sourced)) in looks.iter().enumerate() {
            let mut material = Material::new(&format!("M{i}"), [0.5, 0.25, 0.125, 1.0]);
            material.texture = match look {
                Look::Plain => None,
                Look::Own(path, size) => Some(Texture::new(path, *size)),
                Look::Library(sha, file, path, size) => {
                    any_blob = true;
                    let mut t = Texture::library(TextureBlob::new(sha, file), *size);
                    t.path = path.clone();
                    Some(t)
                }
            };
            let id = add(&mut model, material);
            if *sourced {
                give_source(&mut model, id, Source::new("official", &format!("item-{i}"), "1"));
            }
        }
        let text = to_text(&model).unwrap();
        prop_assert_eq!(header(&text) == "drydock-model 11", any_blob);
        prop_assert!(!text.contains("/tmp/"));
        let back = from_text(&text).unwrap();
        prop_assert_eq!(&back, &without_local_files(&model));
        prop_assert_eq!(to_text(&back).unwrap(), text);
    }
}
