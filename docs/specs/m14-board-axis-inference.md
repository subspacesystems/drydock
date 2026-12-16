# m14-board-axis-inference: the Board tool infers from its start point

Tyrel tried the Board tool (#59): it gives no way to line a board up with the axes. It lands on the
ground at whatever angle the pointer gives. It should behave like the Line tool, and the options
should say which way the board lies (Flat or On edge).

## Cause

`Editor::infer_at` passes `self.line.anchor()` as the inference anchor. While the Board tool is
current, `self.line` is idle, so the anchor is always `None`: the Board tool gets point snaps but no
on-axis snapping, no dotted guide, no arrow-key locks and no Shift lock. The Panel tool already
anchors on its own first corner (`shape_anchor`), so it needs no change.

## What to build

### 1. Inference from the start point

- One helper on `Editor` (say `inference_anchor`): the Board tool's start point (`self.board.start`)
  while the tool is Board, else `self.line.anchor()`. Use it in `infer_at`, in `update_shift_lock`
  (which reads the anchor itself) and in `pick_with`. Do not write a second lock mechanism: the
  Board tool uses the same `arrow_lock`, `shift_lock` and `lock_body` as the Line tool.
- Once the start point is placed, the Board tool's pointer move, click and typed length get the same
  inferences the Line tool gets: a pointer within the snap radius of a red, green or blue line
  through the start snaps onto it (`Inference::axis` is `Some(0|1|2)`, the guide shows), and the
  point is exactly on that line.
- Arrow keys: `EditKey::Lock(i)` toggles `arrow_lock` for the Board tool as it does for the Line
  tool (the same key again unlocks). Shift locks the current direction as for the Line tool.
- `board.toward` is already the inferred point, so the preview, the measurement box and a typed
  length (`enter_board`) follow the snapped or locked direction with no further change. Check that
  they do.
- Drop `arrow_lock` and `shift_lock` when a board is placed (click or typed length), on Esc
  (`EditKey::Cancel`) and on `set_tool`, as the Line tool does.
- Before the start point is placed nothing is locked: Shift locks nothing without an anchor.

### 2. Flat or On edge

- `BoardOrientation { Flat (default), OnEdge }` in `board_tool.rs` (declared in the skeleton).
- `board_transform_oriented(start, end, face_normal, orientation)`: `Flat` is exactly
  `board_transform`'s frame (thickness along the face normal, or blue on the ground). `OnEdge` keeps
  the length axis x and the reference direction `r` = the flat frame's z axis, but makes `r` the
  width axis: y = r, z = x cross y. So with no face the width stands up and the thickness extends to
  the right of the line (z = -y of the flat frame); on a face the width stands out of the face and
  the thickness lies in it. Always a right-handed rotation at `start`; `None` for a zero-length line
  as before. Keep `board_transform` as it is (the existing tests call it).
- The tool uses `board_transform_oriented` with its remembered orientation in `add_board_between`
  and in the preview (`Editor::preview`, Board arm). The board definition is the same as for a flat
  board (same stock, length, cross-section); only the instance's transform differs.
- `BoardTool::orientation` stays between boards (`reset` leaves it alone; it already exists with
  `Editor::board_orientation` and `set_board_orientation`).
- `board_orientation_ui(ui, &mut orientation) -> bool`: two radio buttons labelled `Flat` and
  `On edge` (`ui.radio_value` gives the `RadioButton` role), the current one checked; clicking the
  other sets it and returns true. `App::board_options_window` (app.rs, the "Board" window) draws it
  under the stock combo box and calls `set_board_orientation` on change.

### 3. Guide

`docs/guide/stock.md`, "The Board tool": the end point (and the first click's start) now snaps to
the red, green and blue axes from the start point like the Line tool, with arrow keys and Shift
locks; describe Flat and On edge (what each puts up) and that the choice stays between boards. Keep
the existing orientation text accurate: it describes Flat.

## Tests

`tests/board_axis.rs` (written; do not edit): Editor-level tests like `tests/board_tool.rs`
(start at the origin, pointer 3 px off red -> board exactly along +x; arrow lock to green with the
pointer anywhere -> along y; a typed length goes along the snapped or locked direction; Shift keeps
the direction; locks end with the board) plus the Flat vs On edge frames, the preview, a face start,
and the options window. The existing `tests/board_tool.rs` and the Line tests must keep passing.

## Where to look

- `Editor::infer_at`, `Editor::infer_with`, `Editor::update_shift_lock`, `Editor::lock_body`,
  `Editor::pick_with` (editor.rs); the `EditKey::Lock(i)` arm of `Editor::key`.
- Board hover (`Editor::pointer_move`, `Tool::Board` arm), `Editor::click_board`,
  `Editor::enter_board`, `Editor::add_board_between`, `Editor::preview` (Board arm),
  `Editor::shape_anchor` (the Panel tool's anchor, for comparison).
- `BoardTool`, `BoardOrientation`, `board_transform`, `board_transform_oriented`,
  `board_orientation_ui`, `board_options_ui` (board_tool.rs); `App::board_options_window` (app.rs).
- Tests: `World` and `view` helpers in `tests/board_axis.rs`; `Harness::new_ui_state` options
  harness as in `tests/board_tool.rs`.
