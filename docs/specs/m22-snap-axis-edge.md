# m22-snap-axis-edge: snap where an axis from the anchor crosses an edge

## Why

Drawing or moving along an axis up to an edge works today only when the cursor is on the exact
pixel: a plain `OnEdge` snap wins everywhere near the edge, and it reports an axis only if its
point happens to lie on one. The point where the axis crosses the edge must be a snap of its
own, with the normal radius.

## What changes

`infer`, `infer_model` and `infer_in` get one more category, the **crossing**:

1. Endpoint, Midpoint, Center (unchanged)
2. **Crossing of an axis with an edge** (new)
3. OnEdge, OnAxis, OnFace, Ground (unchanged)

It is looked for only with an `anchor` and without an active lock. With an active lock nothing
changes (that is a later task), and a zero or non-finite lock is no lock, as today.
`pick`, `pick_model` and `pick_in` don't change: keep this out of `flat_on_edge_best`, which
they use.

The result for axis `i` and edge `e` is `Inference { point, snap: Snap::OnEdge(e), axis: Some(i) }`.
There is no new `Snap` variant: the app already labels this "On Edge on Blue Axis" and draws the
axis guide. Set `axis` directly. Don't get it from `axis_for`, which can miss it near the anchor.

A snap is only this point. Store nothing about the edge or the axis anywhere.

## The crossing

For axis `u` = `probe.axes[i]` and an edge with ends `a`, `b` (in the open body's coordinates, as
`FlatEdge` has them), with `TOL` = `geom::LINEAR_TOL`:

```text
across(p) = (p - anchor) - u * ((p - anchor) · u)      the part of p - anchor square to the axis
ra = across(a),  rb = across(b)
skip if |ra| <= TOL and |rb| <= TOL                    the edge runs along the axis
run = rb - ra
s = clamp(-(ra · run) / (run · run), 0, 1)
skip if s is not finite                                parallel to the axis, beside it
skip if |ra + run * s| > TOL                           passes the axis, or stops short of it
along = (a + (b - a) * s - anchor) · u
skip if |along| <= TOL                                 the crossing is the anchor itself
point = anchor + u * along
```

- So two lines that miss each other by up to `TOL` cross, and more than that they don't, however
  close they look on screen. The point is the one on the axis, so a line drawn to it is exactly
  along the axis.
- **Do the arithmetic in this order**, in `f64`, with glam's `dot`, `length` and operators as
  written. `infer_speed_props.rs` compares the answer with the reference bit for bit. The same
  steps are in `axis_crossing` in `tests/infer_reference/mod.rs`.
- Skip axis `i` when it points at the viewer: `|d × u| < 1e-9`, the same test as in
  `flat_on_axis_best`.

## Choosing one

A crossing is a candidate like the others: `depth > 0`, in range by its own point's screen
distance (`in_range`), and not hidden. The edge's own faces don't hide it, and everything else
does, as for `OnEdge` (`first_visible` does this for a `Hit` whose snap is `OnEdge`).

The best is chosen over all axes and edges together by `better` (screen, depth, owner, context,
id). If the same edge ties with itself on two axes, the lowest axis index wins. Trying the next
candidate when one is hidden goes over all axes too: a hidden crossing on one axis doesn't keep
a visible one on another from being found.

Loose edges, edges in components at any depth and, for `rest`, the edges around the open body all
count; hidden tags are already left out. `Flat.edges` has all of this, so there is nothing to add
there. Call `project` only for real crossings. Don't skip edges by ray, cone or screen position
before the test above (`docs/specs/m17-infer-speed.md`).

## Guide

`docs/guide/drawing.md`, the paragraph on snaps in the Line section: add a sentence or two saying
that where an axis from the last point crosses an edge, also an edge inside a component, the
cursor snaps to the crossing, and that the hint then reads, for example, "On Edge on Blue Axis".
Update the doc comments on `Snap::OnEdge` and `Inference::axis` if they no longer say it all.

## Tests

- `tests/infer_axis_edge.rs` (new): cases and properties.
- `tests/infer_speed_props.rs` and `tests/infer_reference/mod.rs`: the reference has the new
  category, and a third of the looks aim at a crossing.
- `tests/infer.rs`, `edge_and_midpoint_beat_axis`: the plain on-edge case moved out of reach of
  the crossing.

Run `run-tests -p drydock-kernel --test it infer`, then the app's tests, which draw with anchors.

## Out of scope

Crossings of two edges, a locked direction meeting edges, and crossings with faces. They are
separate tasks.

## Where to look

- `src/infer.rs`: `infer_flat` (the order of the categories), `flat_on_axis_best` and
  `flat_on_edge_best` (the pattern to follow), `Hit`, `better`, `first_visible`,
  `touching_faces`, `in_range`, `depth`, `FlatEdge`, `Flat::owner`, `Inference`.
- `tests/infer_reference/mod.rs`: `axis_crossing`, `Scene::crossing_snap`, `Scene::infer`.
- `tests/infer_axis_edge.rs`: `top`, `iso`, `one`, `nested`, `assert_crossing`.
