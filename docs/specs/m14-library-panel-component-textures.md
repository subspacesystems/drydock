# m14-library-panel-component-textures: the Library window marks component textures

## Problem
`m14-library-component-textures` made `import_library_component` turn a component's textures into
library references (`mark_component_textures`). The Library window never calls it: `fetch_one`
(library_panel.rs, Kind::Component) uses plain `fetch_component`, and both the single insert
(`apply_fetched`) and the multi-add (`apply_batch`) take that model as it is. A component inserted
from the window is saved with a cache path as its texture and no `source material` record, and
shows flat colour on another computer.

## Behavior
- A component fetched by the Library window (single insert and multi-add alike) has its textures
  marked exactly as `import_library_component` marks them: blob reference (sha256 and file name
  from the version's file list), the local `path` kept, and a material `source` naming the
  component item (`LibrarySource::source_of`).
- Do it on the worker thread, in `fetch_one`, so `apply_fetched` and `apply_batch` stay as they
  are. Add one shared helper (for example `LibrarySource::fetch_marked_component(entry)` or a pub
  fn in `library_source.rs`) that fetches, reads the version and folder (`component_version`, make
  it `pub(crate)` or call it from inside the helper), marks, and returns the model, name and
  `Source`; `import_library_component` and `fetch_one` both use it. The existing tests in
  `tests/library_component_textures.rs` keep passing.
- A bad entry id still gives the same errors as before.
- The saved file (`write_native` / `Document::save_as`) then has header `drydock-model 11`, the
  `library "<sha>" "<file>"` texture, a `source material` line, and no cache path.

## Tests
`crates/drydock/tests/library_panel_component_textures.rs` (written; fails now): inserts through
`LibraryPanel::fetch` + `apply_fetched`, and `select_all` + `add_chosen` + `apply_batch`, against
the fake server, and checks the model and the saved text.

## Where to look
`fetch_one`, `apply_fetched`, `apply_batch`, `LibraryPanel::fetch` and `add_chosen` (library_panel.rs);
`LibrarySource::component_version`, `source_of`, `mark_component_textures`,
`import_library_component` (library_source.rs); `model_source::fetch_component`; test helpers in
`tests/library_common/mod.rs` (`make_source`, `temp_dir`, `item`, `version`).
