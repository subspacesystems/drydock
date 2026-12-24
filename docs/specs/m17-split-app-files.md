# m17-split-app-files: file handling moves into the library

A tech-debt task: behaviour, messages, file format and UI stay exactly as they are. The file
handling in `app/crates/drydock/src/app.rs` moves into the new library module
`src/files.rs`, where it is tested without a window. The skeleton there has every public
signature and doc comment; fill it in from the code `app.rs` has today and remove the
`#![allow(..)]` line at its top.

## What moves

| In `app.rs` now | In `drydock::files` |
| --- | --- |
| `file_name` (free function) | `file_name` |
| `Loading`, the threads of `start_loading` and `start_loading_mesh`, the receive in `poll_loading` | `Loading::start`, `path`, `poll` |
| `UnitsPrompt`, `UnitsPurpose`, the two `needs_units` checks in `finish_open` and `perform` | `UnitsPrompt::needed`, `UnitsPurpose` |
| `open_folder`, and the same folder rule in the three save-dialog methods | `start_folder` |
| the request built in `open_save_dialog`, `open_export_save_dialog`, `open_csv_save_dialog` | `save_model_request`, `export_request`, `csv_request` |
| the document work in `save` and in `finish_save`'s `SaveMode::Model` arm | `save`, `save_as` |
| the work in `export_to` | `export` |
| the write in `write_cut_list_csv` | `write_csv` |
| `import_component_file`, `import_mesh_file` up to the redraw | `import_component`, `import_meshes` |
| `remember_recent`, the `Effect::OpenRecent` arm of `apply` | `remember_recent`, `pick_recent` |

## What stays in `app.rs`

The dialogs and picker queue, the window title, the redraw, the `error`, `saved` and
`export_note` fields, the unsaved-changes flow (`request`, `perform`, `save_before`,
`after_save`) and every method that needs `eframe` or `egui`. Those methods become short:
call `files`, then do the window part. `app.rs` must not keep a second copy of anything in
the table. Do not move the library, print, cut list or panel code; later tasks do.

## Details

- `Loading::start` takes the waker as `done`; `app.rs` passes
  `move || ctx.request_repaint()`. A send to a dropped receiver is ignored. A thread that
  ends without a result gives `"<file name>: loading failed"`.
- `save` and `save_as` return `Document`'s own error messages unchanged. `app.rs` still
  returns early while loading or without a document, clears `error` and `saved`, opens the
  save dialog on `Saved::NeedsName`, and on an error calls `abandon_after_save`.
- `export`, `write_csv`: `app.rs` puts `Ok` in `export_note` and clears `error`; on `Err`
  it clears `export_note` and sets `error`. A document without a model gives
  `"<file name>: no model"` (as now, `export_note` may be cleared here too).
- `import_component`, `import_meshes`: without an editor or document,
  `"<file name>: no open model"`; with a document that has no kernel model, its
  `kernel_error`, else `"<file name>: no model"`.
- `export_request` asks for a folder only for STL with one file per object.
- `tests/fit_check.rs` reads `app.rs` and counts its calls of `display_scene` and
  `gpu.renderer.upload`; leave `show_scene` where it is.

## Tests

- `tests/files.rs`: the module's behaviour.
- `tests/files_split_layout.rs`: `app.rs` no longer holds the moved code (fails until then).
- `tests/files_window_x11.rs`: in the real window, open at startup, the recent list and
  Ctrl+S. It passes before and after the move (it runs where `DRYDOCK_GUI_TESTS` is set).

## Where to look

In `app.rs`: `App::start_loading`, `App::start_loading_mesh`, `App::poll_loading`,
`App::remember_recent`, `App::open_folder`, `App::import_component_file`,
`App::import_mesh_file`, `App::open_save_dialog`, `App::open_export_save_dialog`,
`App::export_to`, `App::finish_open`, `App::finish_save`, `App::save`, `App::perform`,
`App::open_csv_save_dialog`, `App::write_cut_list_csv`, `App::apply` (only its
`Effect::OpenRecent` arm), `file_name`. In the library: `Document::save`,
`Document::save_as`, `Document::mark_saved_at`, `PickRequest::save`, `RecentFiles`.
