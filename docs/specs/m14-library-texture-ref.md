# m14-library-texture-ref: library textures saved as blob references (native format v11)

## Problem
When a library material is added (Library window: Add to Model or Apply), `LibrarySource::fetch_material`
writes the texture image into this computer's library folder (`<library root>/files/textures/<sha256>.<ext>`)
and sets the material's `Texture::path` to that file. Saving makes it a path relative to the model file,
e.g. `../home/worker/.cache/drydock/library/files/textures/<sha256>.png`. On another computer that path
leads nowhere, so a model sent to someone else loses its library textures.

Decision (M14): a material's texture is either the user's own image (a path, unchanged) or a **library
texture**: a reference to the library blob (the image's SHA-256 and its file name) plus its size in meters.
The library and item it came from are the material's existing `source` record
(`docs/specs/m14-format-source-attr.md`). In memory the texture also remembers where this computer has
the image (`Texture::path`), but that is never saved. Fetching a missing image is the next task
(`m14-library-texture-fetch`); in this task the app keeps showing the files it already has.

## Change

### Kernel model (`drydock-kernel/src/model.rs`; skeleton on the branch)
- `Texture` has a new field `blob: Option<TextureBlob>`; `None` is the user's own texture.
  `Texture::new` and `From<&str>` make own textures (done); `Texture::library(blob, size)` makes a library
  texture with an empty `path` (done); `Texture::local_file()` is `None` for an empty `path` (done).
- `TextureBlob { sha256, file }` (done), with `MAX_TEXTURE_FILE = 256`. Write `TextureBlob::is_good`:
  `sha256` is exactly 64 characters, each `0-9` or `a-f` (lowercase only); `file` is not empty, at most
  `MAX_TEXTURE_FILE` bytes, and has no control character (`char::is_control`).
- A material whose texture has a blob that isn't good is refused with `ModelError::BadTexture`: in
  `Model::apply` for `AddMaterial` and `SetMaterial`, and in `paint::create_material` and
  `paint::edit_material` (as `PaintError::Model(ModelError::BadTexture)`). Extending
  `texture_size_is_good` (or a renamed check used in the same four places) does it. The size rules are
  unchanged and apply to library textures too. An empty `path` is fine for a library texture.
- The kernel does not require a `source` for a library texture.

### Editing a library material (`Material::keep_library_texture`, skeleton on the branch)
The material editor rebuilds the texture from its file and size fields, which know nothing of blobs.
`after.keep_library_texture(&before)` repairs that. When `before`'s texture has a blob:
1. `after`'s texture is `Some` without a blob and its `path` equals `before`'s `path`: give it
   `before`'s blob (keep `after`'s size).
2. `after` has no texture and `before`'s `path` is empty (the editor showed a blank file field because
   this computer has no file yet): `after.texture = before.texture.clone()`.
3. Anything else (another file chosen, the field cleared while there was a file, `after` already has a
   blob): leave `after` alone.
When `before` has no library texture, nothing changes. Name and color are never touched.
`Editor::edit_material` (in `drydock/src/editor.rs`) calls it with the model's current material before
calling `paint::edit_material`.

### Native format version 11 (`drydock-kernel/src/format.rs`)
- `FORMAT_VERSION` becomes 11.
- **Record.** In version 11 a material with a library texture is written with 12 tokens:
  `material <id> <r> <g> <b> <a> <name> library <sha256> <file> <width> <height>`, where `library` is the
  bare word, `sha256` and `file` are quoted strings, and width and height are as for other textures.
  Example: `material 0 0.75 0.5 0.25 1 "Oak" library "0123…cdef" "oak.png" 0.6 0.3`. The path is never
  written. Own textures and `-` keep their 8- and 10-token forms.
- **Reading.** In version 11 a material record has 8, 10 or 12 tokens. The 12-token form needs the bare
  word `library`, then two quoted strings and two reals; the blob must be good (`TextureBlob::is_good`).
  Anything else is `BadField`, including an unquoted hash or file name, and a hash that is not 64
  lowercase hex digits. A size the model refuses is `Rejected(BadTexture)`, as for own textures. The
  texture is read with an empty `path`. In versions 1 to 10 a 12-token material record is `BadField`,
  as it is today.
- **Version choice.** The header is `11` when any material's texture has a blob; otherwise the same
  rules as before (a library texture with a 1 x 1 size and no source still makes 11).
- **Version 10 files: cache paths become references.** After a version 10 file is read (and only
  then, not for 11), convert every material that has a `source material` record (anywhere in the file)
  and an own texture whose path ends in a library texture file:
  - split the path on both `/` and `\`; its last four parts are `library`, `files`, `textures` and
    `<hash>.<ext>`, where `<hash>` is 64 lowercase hex digits and `<ext>` is exactly `png`, `jpg` or
    `jpeg` (a single dot: `<hash>.png.png` does not count);
  - the texture gets `blob = TextureBlob { sha256: <hash>, file: "<hash>.<ext>" }`; its `path` stays as
    read (the app resolves it against the file's folder as before, so the same computer still finds the
    image) and its size is unchanged.
  Every other texture stays as it was. Saving the converted model writes version 11 without the path.

### Copies (`drydock-kernel/src/copy.rs`)
`Material::clone` already carries the blob through `extract`, `insert`, `copy_selection`,
`import_component` and `import_library_item`, and `carry_material_source` carries the source. One change
in `map_materials`: two materials match (both the same-id check and the search) when they are equal
except for the `path` of textures that have a blob, i.e. compare with library textures' paths cleared.
The material already in the model is the one reused, its `path` unchanged. Own textures still match only
with the same path, and a library texture never matches an own texture (blobs differ).

### App
- `drydock/src/library_source.rs`, `fetch_material`: the texture keeps its local file as today and gets
  `blob: Some(TextureBlob::new(hash.as_str(), &name))`, where `name` is the item's `texture` attribute
  (the file name in the item, e.g. `oak.png`).
- `drydock/src/document.rs`, `map_texture_paths`: leave textures without a local file (empty `path`)
  alone, both when opening (no joining onto the folder) and when saving.
- `drydock-dae/src/scene.rs`, `build_scene`: a material's scene texture comes from
  `Texture::local_file()`, so a library texture without a file draws in the material's color.
- `drydock/src/materials_panel.rs`: the swatch and tooltip use `Texture::local_file()` too (no image
  load is tried for an empty path).
- `drydock/src/library_panel.rs`: `Reply::Fetch` now boxes its result (done on the branch: the bigger
  `Texture` tripped clippy's `large_enum_variant`).
- No exporter writes textures today (STL and 3MF write colors only; there is no DAE writer), so nothing
  else changes.

### `docs/format.md`
Update it to match:
- the title becomes version 11;
- in the records table, add a row after the version 3 material row:
  `material <id> <r> <g> <b> <a> <name> library <sha256> <file> <width> <height>` | (version 11) a library
  texture (`drydock_kernel::model::TextureBlob`, `docs/specs/m14-library-texture-ref.md`): the SHA-256 of
  the image (64 lowercase hex digits) and its file name in the library item (not empty, at most 256
  bytes, no control characters), both quoted strings, then the size as for other textures; the library
  and item are the material's `source material` record; this computer's copy of the image is not saved;
- in the paragraph on material token counts: version 11 also allows the 12-token `library` form, with
  the rules above (`BadField` otherwise; a refused size is rejected);
- in "What writers produce": `11` when a material's texture is a library texture, before the rule
  for `10`;
- a paragraph after the material token counts: how a version 10 file's library cache paths are
  converted (the rule above);
- in "Versions": `- 11 (M14): adds library textures (the library form of the material record); version 10
  files' library cache paths are read as library textures.`

## Tests (on the branch)
- `drydock-kernel/tests/library_texture.rs`: blob rules, model refusals, writing and reading v11, the
  version choice, malformed records, the v10 conversion and the paths that are not converted, copies
  and paste matching, component import from a saved file, `keep_library_texture`, and a round-trip
  property.
- `drydock-kernel/tests/meta_format.rs`: the version tests no longer pin 10 and 11.
- `drydock/tests/library_texture_ref.rs`: `fetch_material` carries the blob; saving a model with a
  library material writes no cache path; opening a v11 file gives a library texture without a file (and
  the scene has no texture for it); a v10 file with a cache path opens as a reference that still shows
  the local image, and saves as v11; own textures still save relative; the material editor keeps the
  reference when the color changes (with and without a local file) and drops it for another file.
- `drydock/tests/library_items.rs`: the save-and-reload test expects the library texture back without
  its local file.
- `drydock-dae/tests/library_texture_scene.rs`: `kernel_scene` gives no texture for an empty path.

Run `run-tests -p drydock-kernel`, `-p drydock-dae` and `-p drydock`. (`sweep_face_props`'s
`a_centred_profile_sweeps_area_times_length` can fail on some random cases on main too; it is not part
of this task.)

## Where to look
- `Texture`, `TextureBlob`, `Texture::library`, `Texture::local_file`, `Material::keep_library_texture`,
  `texture_size_is_good`, `Model::apply` (`AddMaterial`, `SetMaterial` arms) in `drydock-kernel/src/model.rs`
- `paint::create_material`, `paint::edit_material`
- `format::to_text` (version choice, `material` records), `format::apply_line` (`"material"` arm),
  `format::from_text` (the place for the v10 pass after the lines are read), `quoted`, `parse_f64`,
  `push_quoted`, `FORMAT_VERSION`
- `Model::source`, `SourceTarget::Material` (`drydock-kernel/src/meta.rs`)
- `copy::map_materials`, `copy::carry_material_source`
- `LibrarySource::fetch_material` (`drydock/src/library_source.rs`), `BlobHash::of`, `BlobHash::as_str`
- `map_texture_paths`, `model_for_file`, `Document::open` (`drydock/src/document.rs`)
- `Editor::edit_material` (`drydock/src/editor.rs`)
- `build_scene` (`drydock-dae/src/scene.rs`)
- `material_entries`, `material_tile`, `material_row` (`drydock/src/materials_panel.rs`)
- Test helpers: `library_common::world`, `World::entry`, `png` (`drydock/tests/library_common/mod.rs`)
