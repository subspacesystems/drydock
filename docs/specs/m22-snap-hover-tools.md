# m22-snap-hover-tools: Line and Move offer parallel and perpendicular to a hovered edge

## Why

To draw a line parallel or square to another one, you trace over that edge with the cursor, then
move away: the two directions are then offered. With Shift held, the direction stays while a
second snap sets the length, for example a parallel that ends where it touches a third line.

## What changes

The kernel part exists (`m22-snap-parallel-kernel`): `infer_with_reference`, `edge_under`,
`Reference`, `Inference::relation`. Shift and the arrow keys in Move come from
`m22-snap-move-lock`. This task is the app.

### The reference edge

- Only the Line and Move tools have one, and only while they have an anchor (Line: the start of
  the segment; Move: the From point). Not during paste or component placing.
- A hover sets it when the answer is `OnEdge` or `Midpoint`, with `axis: None`,
  `relation: None` and no lock (`Editor::lock()` is `None`). The edge is what `edge_under` gives
  for the same cursor and the same probe. It may be at any depth in a component.
- A newly hovered edge replaces it, also one along an axis (which then offers no lines of its
  own). No other answer changes it: endpoints, intersections, faces, empty space. There is no
  dwell timer.
- It is dropped when the anchor goes away or moves to a new point (a placed segment, a finished
  move or copy, by click or typed value), on Esc, undo, redo, a tool change, and when the open
  component changes (its coordinates are the open body's). A dropped edge must not come back
  when a later line starts at the same point.
- Every Line and Move inference, hover and click alike, passes it to `infer_with_reference`.
  Other tools pass none, also Board, Push/Pull and Offset, which share `infer_at`.
- Nothing is stored in the model, and no relation between edges is kept.

Shift needs no new lock logic: `update_shift_lock` locks the anchor-to-hint direction, and the
kernel names the relation again under the lock.

`editor.rs` has a line limit (`tests/editor_import_layout.rs`): put the reference code in a new
module, `src/editor/edge_reference.rs`.

### Hint and guide line

`hints.rs`, `hint_label`, when `relation` is set:

| `snap` | Text |
|---|---|
| `Along` | `Parallel to Edge` or `Perpendicular to Edge` |
| any other | the snap name, a comma, then that: `On Edge, Parallel to Edge` |

The color is `[140, 90, 230]`, in both themes. The overlay adds `Locked: ` as before.

`hints::shows_guide(&Inference)` is true when `axis` or `relation` is set. `app/overlays.rs`
draws the guide line from the anchor when it is true (today: `hint.axis.is_some()`).

Text and a plain guide line only: no angle value, no arc, no highlight or menu at the edge.

Add the two texts to `docs/specs/m2-hints.md`.

## Tests

- `tests/editor_edge_reference.rs` (new, module of `it`).
- `tests/edge_reference_x11.rs` (new, real window; skips without `DRYDOCK_GUI_TESTS`).

Run `run-tests -p drydock --test it edge_reference`, then `run-tests -p drydock --test it`.

## Out of scope

The axes through a hovered point, the user guide and the README: `m22-snap-hover-point`.

## Where to look

- `editor.rs`: `struct Editor`, `Editor::new`, `infer_with`, `infer_at`, `pointer_move`,
  `click`, `set_tool`, `key`, `lock`, `lock_body`, `update_shift_lock`, `inference_anchor`,
  `refresh_path`, `idle_edit`, `erase_selection`.
- `editor/move_tool.rs`: `move_move`, `click_move`, `enter_move`, `idle_move`,
  `infer_move_at`.
- `editor/component_ops.rs`: `open_instance`, `close_path`.
- `hints.rs`: `hint_label`, `snap_name`, `shows_guide`. `app/overlays.rs`: `paint_overlays`.
- Kernel `infer.rs`: `Reference`, `Relation`, `infer_with_reference`, `edge_under`.
- `tests/editor_edge_reference.rs`: `World`, `moving_with_r`.
