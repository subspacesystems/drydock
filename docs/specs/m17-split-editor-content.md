# m17-split-editor-content: components, paint, texture and tags move out of `editor.rs`

A pure move. No behaviour, message, label or public path changes, and no rewriting on the way:
function bodies and doc comments move as they are. Follow the layout that
`m17-split-editor-transform` set up under `app/crates/drydock/src/editor/`.

## New modules

All under `app/crates/drydock/src/editor/`, declared in `editor.rs` with `mod name;`. Each starts
with the usual two SPDX/copyright lines and holds a further `impl Editor` block, plus the free
functions only it uses.

| Module | Methods | Free functions |
| --- | --- | --- |
| `component_ops` | `place_definition`, `add_component_sourced`, `placing`, `place_preview`, `click_place`, `path`, `open_instance`, `close_path`, `hide_rest`, `set_hide_rest`, `make_component`, `rename_definition`, `rename_instance`, `explode_selection`, `offset_instances`, `repair_instance` | |
| `paint_tool` | `create_material`, `edit_material`, `purge_materials`, `material`, `set_material`, `arm_eyedropper`, `disarm_eyedropper`, `eyedropper_armed`, `seen_side`, `material_at`, `click_eyedropper`, `click_paint` | |
| `texture_tool` | `position_texture`, `textured_size`, `texture_tile`, `texture_loops`, `texture_grip_at`, `held_texture_op`, `preview_texture_op`, `click_texture_handles`, `start_texture_handles`, `end_texture_handles`, `texture_handles` | `face_basis`, `texture_linear`, `rigid_turn_affine` |
| `tag_ops` | `add_tag`, `assign_selection_tag`, `rename_tag`, `set_tag_visible`, `remove_tag` | |

## Stays in `editor.rs`

- The `Editor` struct, its state structs (`PlaceState`, `TextureHandleState`) and the public
  `TextureOp` enum.
- The shared dispatch: `set_tool`, `pointer_move`, `click`, `key`, `erase_selection`. Their
  per-tool code stays where it is.
- Shared helpers: `fail`, `unit_or`, `recompute_transforms`, `refresh_path`, `merge_undo_since`,
  `pick_at`, `to_world`, `body`.
- Library, stock, board, import, clipboard and paste code (including `existing_library_material`,
  `add_library_material`, `apply_library_material`, `import_component`,
  `import_component_sourced`, `set_made_from`, `set_board_params`). A later task moves it.

## Rules

- A method that code outside its new module calls becomes `pub(super)`; one already `pub` stays
  `pub`. Nothing else gets wider visibility.
- A child module sees the parent's private items and imports, so `use super::*;` plus what is
  still missing is fine. Remove the imports `editor.rs` no longer uses. Clippy must be clean.
- The module names matter: `crate::texture_handles` already exists, so no child of `editor`
  may be called `texture_handles`.

## Tests

- `tests/editor_content_layout.rs` fails until the functions are in their modules.
- `tests/editor_content_behaviour.rs` passes before the move and must still pass after it.
- Every existing test stays green.

## Where to look

- `app/crates/drydock/src/editor.rs`: read by name with `show Editor::<method>` for the methods
  above, and `show <name>` for the free functions. `outline` the file once for where they sit.
  There is no need to read the whole file.
- `show Editor::set_tool`, `show Editor::pointer_move`, `show Editor::click`, `show Editor::key`:
  callers that stay.
- `app/crates/drydock/src/editor/`: the modules from the transform split, as the pattern.
