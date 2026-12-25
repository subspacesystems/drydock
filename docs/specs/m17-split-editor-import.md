# m17-split-editor-import: clipboard, import, library, stock and Board/Panel code move out of `editor.rs`

A pure move. No behaviour, message, label or public path changes, and no rewriting on the way:
function bodies and doc comments move as they are. Follow the layout already under
`app/crates/drydock/src/editor/`. This task runs after `m17-split-editor-content`.

## New modules

All under `app/crates/drydock/src/editor/`, declared in `editor.rs` with `mod name;`. Each starts
with the usual two SPDX/copyright lines and holds a further `impl Editor` block, plus the free
functions listed for it.

| Module | Methods | Free functions |
| --- | --- | --- |
| `clipboard_ops` | `clipboard`, `copy`, `cut`, `paste`, `pasting`, `paste_anchor`, `paste_offset`, `paste_preview`, `click_paste` | |
| `import_ops` | `import_component`, `import_component_sourced`, `import_groups` | |
| `library_ops` | `add_library_material`, `apply_library_material`, `add_library_stock_with_material`, `add_library_stock` | `existing_library_material` |
| `stock_ops` | `add_stock_item`, `set_stock_item`, `remove_stock_item`, `set_made_from`, `set_board_params` | |
| `board_draw` | `board_stock`, `set_board_stock`, `board_orientation`, `set_board_orientation`, `board_start`, `board_hint`, `panel_stock`, `set_panel_stock`, `panel_start`, `panel_hint`, `add_board_between`, `click_panel`, `add_panel_between`, `click_board`, `enter_board`, `enter_panel` | |

## Stays in `editor.rs`

- The `Editor` struct, its state structs (`PasteState` included) and public types.
- The shared dispatch (`set_tool`, `pointer_move`, `click`, `key`, `erase_selection`). Their
  per-tool code stays where it is.
- Shared helpers, among them `fail`, `body`, `prune`, `idle_edit`, `merge_undo_since`,
  `box_edges`, `face_under`, `infer_move_at`.

## Rules

- `crate::editor::existing_library_material` is used by `library_panel.rs`: keep that path with
  `pub use library_ops::existing_library_material;` in `editor.rs`.
- A private method that code outside its new module calls becomes `pub(super)`; one already `pub`
  stays `pub`. Nothing else gets wider visibility.
- A child module sees the parent's private items and imports, so `use super::*;` plus what is
  still missing is fine. Remove the imports `editor.rs` no longer uses. Clippy must be clean.
- The module names matter: `editor.rs` already imports `drydock_kernel::copy` and
  `crate::board_tool`, so no child may be called `copy` or `board_tool`.
- `editor.rs` ends under 2,500 lines.

## Tests

- `tests/editor_import_layout.rs` fails until the functions are in their modules.
- `tests/editor_import_behaviour.rs` passes before the move and must still pass after it.
- Every existing test stays green.

## Where to look

- `app/crates/drydock/src/editor.rs`: read each method above with `show Editor::<method>`, and
  `show existing_library_material`. `outline` the file once for where they sit; there is no need
  to read the whole file.
- `show Editor::click`, `show Editor::key`: callers that stay.
- `app/crates/drydock/src/editor/`: the modules from the earlier splits, as the pattern.
