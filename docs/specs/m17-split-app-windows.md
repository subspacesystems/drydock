# m17-split-app-windows: move the window and dialog code out of `app.rs`

A pure move: behaviour, wording, window order and file formats stay exactly as they are.
It has two parts. The logic behind the tool windows goes into the library module
`drydock::tool_windows` (skeleton with every public signature; fill it in and remove its
`#![allow]`). The `App` glue and the dialogs go into a new child module of the binary's
`app`: `src/app/windows.rs`, declared in `app.rs` with `mod windows;`.

## `src/tool_windows.rs`

Each body is today's code from `app.rs`:

| `tool_windows` | from `App` |
| --- | --- |
| `cut_list_scope`, `cut_list_table`, `cut_list_window` | methods of the same names |
| `stock_window` | `stock_window` |
| `board_options_window`, `panel_options_window` | methods of the same names |
| `apply_library_replies` | the two `apply_fetched` / `apply_batch` blocks of `library_window` |
| `PrintSetup::new` | the print setup part of `App::new` (texts from the settings) |
| `PrintSetup::report`, `sync_report` | `current_print_report`, `sync_print_report` |
| `PrintSetup::window` | the first half of `print_setup_window` (it syncs, builds the view, shows) |
| `PrintSetup::apply` | the `match event` of `print_setup_window`, with `run_print_fit` and `save_print_settings` |

- The undo state of a report is `editor.undo_stack().state()`, or 0 without an editor.
- `apply` returns what the app must still do: `dirty` (bed, bed outline, and a new overhang
  angle that needs an upload), `reupload` (that angle), `refresh` (Drop to Bed moved
  something). Check fit sets none of them.
- `App` replaces its five fields `print_setup_open`, `print_settings`, `print_setup_file`,
  `print_setup_texts` and `print_report` with one `print_setup: PrintSetup`. Loading the
  settings at start stays as it is; `new_document` and `show_document` call
  `clear_report`; the status bar uses `report`.

## `src/app/windows.rs`

An `impl App` block (a child module sees `App`'s private fields and methods; items
`app.rs` calls are `pub(super)`). It holds:

- the glue around `tool_windows`: the print setup, cut list, stock, board and panel
  windows (refresh, reupload and dirty as before), and the CSV pair
  `open_csv_save_dialog` / `write_cut_list_csv`;
- `library_window`, `open_library`, `library_sources`, and the free functions
  `library_transport`, `make_library_source`, `update_ui_for_new`, `update_transport`,
  `backend_label`, `device_type_label`;
- every window and prompt that `App::ui` draws inline after the central panel, as methods:
  About, Customize Toolbars, the reset confirmation, the freeform question, Model Info,
  the name prompt, the picker poll, the built-in open and save dialogs, the units, 3D Text
  and export prompts, the unsaved-changes prompt and the update windows. One method (for
  example `show_windows`) calls all of them and the tool windows **in today's order**;
  `ui` calls it after the central panel. It needs `modal_open` for the picker poll.

The sun windows, the library hint, the toolbars, the panels and the status bar stay in
`app.rs` (the panel code moves in a later task). `show_scene` stays in `app.rs`
(`tests/fit_check.rs` reads it there). The update key's `include_str!` path gains one
`../` in the new file.

## Tests

- `tests/tool_windows.rs`: the behaviour of the library module.
- `tests/app_windows_layout.rs`: what left `app.rs`, and file sizes (`app.rs` at most
  3,450 lines).
- Every existing test stays green, including the real-window ones.

## Where to look

`App::print_setup_window`, `App::run_print_fit`, `App::current_print_report`,
`App::cut_list_window`, `App::write_cut_list_csv`, `App::stock_window`,
`App::library_window`, `App::open_library`, `App::library_sources`,
`App::board_options_window`, `App::panel_options_window`, `App::ui`, `App::new`,
`App::undo_state`, `make_library_source`, `update_ui_for_new`, `PrintSetupTexts`,
`PrintSetupView`, `apply_fetched`, `apply_batch`, `batch_summary`.
