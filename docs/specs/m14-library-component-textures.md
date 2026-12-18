# m14-library-component-textures: textures inside a library component are library references

## Problem
`m14-library-texture-ref` and `-fetch` made a library *material's* texture a reference to the
library blob (`Texture::blob`), never a path into this computer's cache. A library *component*
still carries cache paths: `LibrarySource::fetch` unpacks every file of the version under
`<files>/components/<library>/<item>/<version>/` and returns `model.drydock` with its `origin`
there, so a textured material inside the component keeps a path into that folder after the
import, and a model saved with it, then opened on another computer, shows no texture.

## Behavior
- **On import.** `import_library_component` (the Library window's insert) turns each material
  texture of the fetched component that is one of the version's files into a library reference
  before the component goes into the model (`Editor::import_component_sourced`). The work is
  `mark_component_textures(component, folder, version, from)`; see its docs. The reference is
  that file's sha-256 from the version's file list and the file's name (last path segment).
  `path` stays, so the texture shows right after the insert.
- **Which library.** No format change. The reference is found through the material's `source`
  record (`docs/format.md`, v11), as for library materials: such a material gets the component's
  own `Source` (library, component item, version), the one the definition gets
  (`LibrarySource::source_of`). A material that already has a `source` keeps it. The blob is
  asked for by hash only, so `texture_fetch` (`missing_textures` / `fetch_textures`) needs no
  change: it already finds the library through the material's source.
- **Saving.** The saved text has the v11 line `material <id> ... "<name>" library "<sha256>"
  "<file>" <w> <h>` and a `source material` record; no cache path and no `textures/...` path.
- **Opening elsewhere.** With an empty cache, `missing_textures` lists the texture under the
  library; `fetch_textures` gets the blob (cache, else download, hash checked) and
  `set_texture_files` fills it in.
- **Reinserting** the same item (library, item, version) still reuses the definition
  (`m14-library-insert-unwrap`); nothing is added, so there is no second material. Another
  version of the item is a new definition with its own material (its source differs).
- **Only the version's files.** A texture that is the user's own, outside the unpacked folder,
  not in the version's file list, not an image name, or `thumb.png` is left exactly as it was.
- **Which version.** `import_library_component` needs the `Version` and the unpacked folder. Add a
  small helper on `LibrarySource` (private or `pub`, your choice) that reads the version of the
  entry (`read_version`, the cache answers it after `fetch`) and computes the folder the way
  `fetch` does; share the folder code with `fetch` instead of copying it.
- Add one sentence to `docs/format.md` (material line, v11 row) saying a library component's
  textures are written the same way, with the material's `source` naming the component item.

## Tests (`drydock/tests/library_component_textures.rs`, given)
- Import a component whose model has a textured material: blob, size, local file, material source.
- Reinsert: same definition, no extra material.
- Save: v11 library line, `source material` line, no cache path.
- Open with an empty cache of another source: `missing_textures`, `fetch_textures`,
  `set_texture_files` give the texture back.
- `mark_component_textures` alone: listed files only, `source` kept or set, idempotent.
`library_common` now exports `item`, `version` and `make_source` as `pub`.

## Where to look
- `drydock/src/library_source.rs`: `mark_component_textures` (skeleton, fill it in),
  `import_library_component`, `LibrarySource::fetch` (folder code), `read_version`,
  `source_of`, `image_extension`, `is_image_name`.
- `drydock-kernel/src/model.rs`: `Texture`, `TextureBlob::new`, `Model::materials`,
  `Model::set_material`, `Model::material`; `drydock-kernel/src/meta.rs`: `Source`,
  `SourceTarget`, `Model::source` / `set_source`.
- `drydock-kernel/src/copy.rs`: `map_materials`, `material_matches`, `carry_material_source`
  (copy keeps the source; do not change).
- `drydock/src/texture_fetch.rs`: `missing_textures`, `fetch_textures`, `set_texture_files`.
- `drydock/tests/library_common/mod.rs`: `item`, `version`, `make_source`, `png`, `temp_dir`;
  `drydock/tests/library_texture_ref.rs` for the save/open pattern.
