# m22-snap-hover-point: Line and Move offer the axes from a hovered point

## Why

You often want a line, or a moved object, to end level with a corner somewhere else: straight
across from it, or straight above it. Hovering that corner is enough to offer those lines. This
is the last snapping task, so it also brings the user guide and the README up to date.

## What changes

The kernel part exists (`m22-snap-from-point-kernel`): `Reference::point`,
`Reference::point_lock` and `Inference::from_point`. Read that spec. The edge reference is
`m22-snap-hover-tools`: keep both references in the same place (`editor/edge_reference.rs`).

### The reference point

- Only the Line and Move tools have one, **with or without an anchor**: before the first click it
  lets a line start level with a point. Not during paste or component placing.
- A hover sets it when the answer is `Endpoint`, `Midpoint`, `Center` or `Intersection` and no
  lock is active (`Editor::is_locked()` is false). It is the answer's `point`, in the open body's
  coordinates, at any depth in a component. A new one replaces it. No other answer changes it.
- A point equal to the anchor (within `1e-6`) doesn't replace it.
- It is independent of the edge reference: a midpoint sets both.
- It **stays** through the click that sets the first anchor.
- It is dropped when the anchor goes away or moves to a new point (a placed segment, a finished
  move or copy, by click or typed value), on Esc (with or without an anchor), undo, redo, a tool
  change, and when a component is opened or closed. A dropped point doesn't come back.
- Every Line and Move inference, hover and click alike, passes it. Other tools pass none.
- A hover on an edge that gives `from_point: Some` doesn't change the edge reference, as a hit on
  an axis doesn't.
- Nothing is stored in the model. Hovering never changes an object's own snap or insertion point,
  and no grip moves one.

### Shift

- Shift pressed on an answer with `snap: Along`, `from_point: Some(i)`, `axis: None` and
  `relation: None` locks through the point: pass `point_lock: Some(i)`, and don't set the
  anchor-to-hint lock. It works with and without an anchor. Every other answer locks as today.
- Like the other Shift lock it holds while Shift is down and is kept, not recomputed. While it
  holds, no hover changes either reference.
- Releasing Shift, an arrow key (which then locks from the anchor as today) and everything that
  clears `shift_lock` clear it. `update_shift_lock` returns early today without an anchor; the
  point lock must not.
- `Editor::is_locked()` is true for it too; `app/overlays.rs` writes `Locked: ` by `is_locked()`.

### Hint and guide line

`hints.rs`, `hint_label`, when `from_point` is `Some(i)`:

| The answer otherwise | Text | Color |
|---|---|---|
| `Along`, no `axis`, no `relation` | `From Point` | `axis_color(theme, i)` |
| anything else | the usual text, then `, From Point` (e.g. `On Red Axis, From Point`) | as usual |

`Editor::from_point_guide()` (skeleton) gives `[reference point, hint point]` in **world**
coordinates when the hint has `from_point`, else `None`. `app/overlays.rs` draws it as a plain
line in `axis_color(theme, i)`, in addition to the guide line from the anchor. Text and a plain
line only: no angle, no distance, no marker or menu at the reference point.

Add the text to `docs/specs/m2-hints.md`.

### User guide and README

Plain words for a user, no code names.

- `docs/guide/drawing.md`:
  - The app has no center snap: take "centers" out of the list of things the cursor snaps to.
  - Keep what it says about intersections and about an axis from the last point crossing an edge.
  - Add parallel and perpendicular: trace over an edge, then move away; Line and Move only.
  - Add "From Point": hover an endpoint, midpoint or intersection, then move level with it; also
    before the first click.
  - Under "Locking a direction": Shift also holds a parallel, perpendicular or from-point line
    while a second snap sets the length, for example a parallel that ends on a third line.
- `docs/guide/modify.md`, Move: one or two sentences saying that Move snaps as Line does, with
  arrow and Shift locks, parallel and perpendicular, and From Point, with a link to drawing.md.
- `docs/guide/shortcuts.md`: nothing new is needed unless a line there becomes wrong.
- `README.md`, "What it does", Drawing: name the snapping to intersections, parallel and
  perpendicular, and in line with another point, briefly.

## Patent limits (ADR-005, "Checked for M23")

A snap only gives the point for the current click: store no relation, change no object's snap
point, and show only text and plain guide lines.

## Tests

- `tests/editor_point_reference.rs` and `tests/point_reference_guide.rs` (new, modules of `it`).
- `tests/editor_edge_reference.rs`, `inference()`: now built from a real answer, so that it
  doesn't list the fields of `Inference`.

Run `run-tests -p drydock --test it reference`, then `run-tests -p drydock --test it`. An older
test that now gets a `From Point` answer after hovering a point is a sign that the point isn't
dropped where it should be.

## Where to look

- `editor/edge_reference.rs` (from `m22-snap-hover-tools`): the stored reference,
  `reference_anchor`, `reference`, `remember_edge`.
- `editor.rs`: `infer_with`, `pointer_move`, `click`, `set_tool`, `key`, `hint`, `is_locked`,
  `from_point_guide`, `lock_body`, `update_shift_lock`, `inference_anchor`, `to_world`.
  The file has a line limit (`tests/editor_import_layout.rs`): keep new code in the module.
- `editor/move_tool.rs`: `move_move`, `click_move`, `enter_move`.
- `editor/component_ops.rs`: `open_instance`, `close_path`.
- `hints.rs`: `hint_label`, `axis_color`, `shows_guide`. `app/overlays.rs`: `paint_overlays`.
- Kernel `infer.rs`: `Reference`, `Inference`, `infer_with_reference`.
- `tests/editor_point_reference.rs`: `World`, `moving_with_p`.
