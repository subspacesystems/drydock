# m17-split-editor-transform: the transform tools move out of `editor.rs`

A pure move. No behaviour, message, label or public path changes, and no rewriting on the way:
method bodies and doc comments move as they are.

## New modules

All under `app/crates/drydock/src/editor/`, declared in `editor.rs` with `mod name;`. Each starts
with the usual two SPDX/copyright lines and holds a further `impl Editor` block, plus the free
functions only it uses.

| Module | Methods | Free functions |
| --- | --- | --- |
| `pushpull_tool` | `pushpull_face`, `pushpull_distance`, `move_push`, `click_push`, `enter_push`, `commit_push` | `closest_on_line` |
| `offset_tool` | `offset_face`, `offset_distance`, `idle_offset`, `move_offset`, `click_offset`, `commit_offset`, `enter_offset` | `offset_error_message` |
| `rotate_tool` | `rotate_tool`, `move_rotate`, `click_rotate`, `enter_rotate`, `idle_rotate`, `pick_rotate_plane`, `rotate_input_point`, `infer_rotate_at` | `free_point`, `rotate_error_message` |
| `move_tool` | `move_tool`, `move_copy`, `set_move_copy`, `move_move`, `click_move`, `enter_move`, `idle_move` | `move_error_message`, `copied_selection` |
| `scale_tool` | `scale_tool`, `scale_hover`, `flip`, `move_scale`, `click_scale`, `enter_scale`, `idle_scale`, `hovered_handle`, `infer_scale_at` | `scale_error_message`, `format_factors` |
| `tape_tool` | `tape_tool`, `set_point_guides`, `move_tape`, `click_tape`, `enter_tape`, `idle_tape`, `refresh_hover_edge`, `infer_tape_at` | `tape_error_message` |

## Stays in `editor.rs`

- The `Editor` struct and its state structs (`PushState`, `LastPush`, `OffsetState`).
- The shared dispatch: `set_tool`, `pointer_move`, `click`, `key`, `measurement`, `preview_body`.
  Their per-tool arms stay where they are.
- `collect_rotate_segments` (used by Rotate, Move and Scale) and every helper that other tools
  also use (`face_under`, `picked_plane`, `plane_input_point`, `infer_move_at`, `infer_at`,
  `infer_with`, `pick_at`, `prune`, `error_message`, `box_edges`).

## Rules

- A method that code outside its new module calls becomes `pub(super)`; one already `pub` stays
  `pub`. Nothing else gets wider visibility.
- A child module sees the parent's private items and imports, so `use super::*;` plus what is
  still missing is fine. Remove the imports `editor.rs` no longer uses. Clippy must be clean.

## Tests

- `tests/editor_split_layout.rs` fails until the methods are in their modules.
- `tests/editor_split_behaviour.rs` passes before the move and must still pass after it.
- Every existing test stays green.

## Where to look

- `app/crates/drydock/src/editor.rs`: read by name with `show Editor::<method>` for the methods
  above, and `show <name>` for the free functions. `outline` the file once for where they sit.
  There is no need to read the whole file.
- `show Editor::set_tool`, `show Editor::key`, `show Editor::measurement`: callers that stay.
