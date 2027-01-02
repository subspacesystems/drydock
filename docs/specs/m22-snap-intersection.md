# m22-snap-intersection: snap where two edges cross

## Why

A line you drew and a line inside a component often cross without sharing a vertex: geometry in
different bodies is never split. Today nothing snaps to that point.

## What changes

`infer`, `infer_model` and `infer_in` get one more point category, the **intersection**. The
order is now:

1. Endpoint, Midpoint, Center (unchanged)
2. **Intersection** (new)
3. Crossing of an axis with an edge (`m22-snap-axis-edge`), OnEdge, OnAxis, OnFace, Ground

It comes after Endpoint and Midpoint so that no snap that exists today moves, and because where
a crossing is also an end or a middle, that name says more. It comes before the axis crossing
because it is one fixed point of the drawing, as the other point snaps are.

Add it at the end of `flat_point_categories`. It then also works under a direction lock, like the
other points: the result is its projection on the lock line, with its snap.
`pick`, `pick_model` and `pick_in` don't change.

The skeleton has the variant `Snap::Intersection(EdgeId, EdgeId)` and its label and color in
`hints.rs`. Move the variant below `Center`: the enum lists the kinds by priority.
A snap is only this point: store nothing about the edges anywhere.

## Which points

For every pair of edges in `Flat::edges`, `i < j`, `e` = edge `i` and `f` = edge `j`:

```text
geom::segment_intersection(e.a, e.b, f.a, f.b, LINEAR_TOL)
keep only Point { ta, tb } with 0 < ta < 1 and 0 < tb < 1
point = e.a + (e.b - e.a) * ta
snap  = Intersection(e.id, f.id)
```

- **Do the arithmetic as written**: `infer_speed_props.rs` compares with the reference bit for
  bit. The same steps are in `edge_crossing` in `tests/infer_reference/mod.rs`.
- `segment_intersection` already gives exactly 0 or 1 within the tolerance of an end. So an end
  that lies on another edge is no intersection (it is an Endpoint), nor are edges that meet at a
  corner, or that run along each other.
- The lower index comes first. `Flat::edges` starts with the open body's own edges, so the point
  lies on the open body's edge when there is one. Lines may miss each other by up to the
  tolerance.
- All bodies count: loose edges, components at any depth, two places of one component, the edges
  around an open body with `rest`, and unsplit edges within one body (an import can have them).
  Hidden tags are already left out of `Flat`.

## Choosing one

An intersection is a candidate like the others: `depth > 0`, `in_range` by its own point, not
hidden, best by `better`. Its owner, context and id are those of edge `e`. When all of that ties,
the lower context and then the lower id of `f` wins: many edges can lie on each other.

**Hidden.** The faces of both edges don't hide it. They can be in two contexts, and
`flat_is_hidden` knows only one. Let `touching_faces` return pairs of context and `FaceId`, and
let `flat_is_hidden` look the pair up instead of taking a `context`. `touching_faces` ends in a
`_` arm that would silently give no faces: list the variants there instead.

## Speed

- **Find the pairs once per `Flat`**, on first use, in a `std::cell::OnceCell` field. `Flat` is
  cached until the model changes, so a mouse move only walks the list of crossings, as it does
  the vertices. Most answers are an endpoint or a midpoint and never need the list.
- **Never try all pairs.** A model has 100,000 edges. Give each edge the box around its ends,
  grown by `LINEAR_TOL`, put the boxes in a `BoxTree`, and add a method there that calls a
  closure with every pair of overlapping boxes, each pair once: for a node, the pairs within its
  left child, within its right child, and between the two; "between" stops when the two nodes'
  boxes don't overlap.
- Skip a pair whose edges have an equal end (`==`) before calling `segment_intersection`. Most
  pairs are neighbors in a mesh, and those can't cross.
- Don't choose edges by the cursor, the ray or the screen. In a perspective view the point of an
  edge nearest to the ray can be out of reach while a crossing on it is in reach, and the kernel
  can't assume that `project` and the ray agree (`docs/specs/m17-infer-speed.md`).

A trial in a release build, on 89,000 edges in four copies: about 85 ms once after an edit, and
no measurable change on later moves.

Add a unit test in `boxtree.rs` that compares the pairs with a plain double loop.

## App

Nothing in the app needs an edge id from a snap. Three tools accept only some point snaps and
must also accept `Snap::Intersection(..)`:

- `editor/pushpull_tool.rs`, `move_push`
- `editor/offset_tool.rs`, next to the same `matches!`
- `editor/resize_tool.rs`, `resize_pointer`

## Docs

- `docs/guide/drawing.md`, Line section: add "intersections" to the list of places the cursor
  snaps to, and a sentence: where two edges cross, also a line you drew and an edge inside a
  component, the cursor snaps to the crossing and the hint reads "Intersection".
- `docs/guide/stock.md`, the Scale paragraph ("the end snaps to corners, midpoints and edges"):
  add intersections.
- `docs/specs/m2-inference.md`, "`infer(ctx, probe)`": one line that intersections come between
  Center and the axis crossing, also under a lock.

## Tests

- `tests/infer_intersection.rs` (new): cases and properties.
- `tests/infer_speed.rs`, `moves_over_thousands_of_crossings`: over 40,000 crossings. It takes
  over a minute, and fails, if all pairs are tried or the list is made again on every move.
- `tests/infer_speed_props.rs` and `tests/infer_reference/mod.rs`: the reference has the new
  category, and a third of the looks aim at an intersection.
- App: `hints.rs`, and one test each in `editor_instances.rs` (Line), `editor_pushpull.rs`,
  `editor_offset.rs` and `editor_resize.rs`.

Run `run-tests -p drydock-kernel --test it infer`, then `run-tests -p drydock --test it editor`.

## Out of scope

Crossings of an edge with a face, a locked direction meeting edges, and a marker of its own.

## Where to look

- `app/crates/drydock-kernel/src/infer.rs`: `flat_point_categories`, `flat_midpoint_best` (the
  pattern to follow), `Hit`, `hit_order`, `first_visible`, `touching_faces`, `flat_is_hidden`,
  `Flat`, `FlatEdge`, `Flattener::finish`.
- `app/crates/drydock-kernel/src/boxtree.rs`: `BoxTree`, `BoxTree::new`, `BoxTree::along_ray`.
- `app/crates/drydock-kernel/src/geom.rs`: `segment_intersection`, `SegmentHit`, `LINEAR_TOL`.
- `tests/infer_reference/mod.rs`: `edge_crossing`, `Scene::find_intersections`.
- `tests/infer_intersection.rs`: `top`, `iso`, `raw`, `plain`, `loose_and_inside`, `assert_cross`.
- App: `move_push`, `resize_pointer`, `snap_name`.
