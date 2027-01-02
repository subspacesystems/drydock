# m22-snap-parallel-kernel: parallel and perpendicular to a reference edge

## Why

You often want a line parallel to another one, or square to it, and edges that aren't along an
axis give no help with that. The Line and Move tools will take the edge you hovered as the
reference (`m22-snap-hover-tools`). This task is the kernel part: the caller passes the edge, and
inference offers the lines through the anchor that it gives.

## What changes

The skeleton in `infer.rs` has the types and the two functions. Nothing calls them yet.

- `edge_under(model, path, rest, probe) -> Option<[DVec3; 2]>`: the ends (`FlatEdge::a`, `b`) of
  the edge that `flat_on_edge_best` finds. At any depth in components, and with `rest` also in
  the rest of the model. `None` when there is none, or for a path or probe that `infer_in`
  refuses.
- `infer_with_reference(model, path, rest, probe, &Reference)`: `infer_in` plus the lines below.
- `Inference::relation`: `Parallel`, `Perpendicular` or `None`.

Without a reference edge, without an anchor, or when the edge has no direction (`unit` gives
`None`), the answer is exactly that of `infer_in`. `infer`, `infer_model`, `infer_in` and the
`pick` functions don't change, and always give `relation: None`.

An answer is only a point and a name. Store nothing about the reference edge anywhere.

## The lines

All lines run through the anchor, both ways. `M` is the linear part of the open body's world
transform (`DMat3::from_mat4` of what `open_transform` gives). Right angles are measured in the
world, because that is what shows: an open component can be stretched.

```text
r  = unit(M * (edge[1] - edge[0]))
up = unit(M * probe.axes[2])
runs_along(u, v) = |u · v| >= 1 - 1e-9        (the test axis_for uses)

Parallel:       edge[1] - edge[0]
Perpendicular:  M.inverse() * p, for each p of the first of these that applies
  1. On a face:  p = n × r
  2. Otherwise:  p = level = up × r,  and  p = upright = r × level
  3. r runs along up:  w = M * (edge[0] - anchor),  p = w - r * w.dot(r)
```

1. **On a face**: the first face the ray hits (`flat_ray_face`, `own_only` false) has the anchor
   in its plane (`|signed_distance| <= TOL`), so that plane is what you are drawing on.
   `n = unit(M.inverse().transpose() * plane.normal)`. It doesn't apply when `n` runs along `r`.
2. **Otherwise** there is a level perpendicular, and one in the upright plane through the edge:
   square to a rafter, in the plane of the truss.
3. **An upright edge**: straight from the anchor to the edge. None when `|p| <= TOL`, which means
   that the anchor is on the edge's line. The axes serve there.

Then make each direction a unit vector with `unit`, and drop the ones that run along one of
`probe.axes`: the axis already gives that line and its name. At most three lines are left, in the
order parallel, then the perpendiculars as listed.

Do the arithmetic as written, in `f64`. `infer_speed_props.rs` compares with the reference in
`tests/infer_reference/mod.rs` bit for bit (`Scene::lines`, `Scene::perpendiculars`).

## Without a lock

The order of the kinds stays. The lines join two of them:

| Kind | With a reference edge |
|---|---|
| Endpoint, Midpoint, Center, Intersection | as before |
| An axis crosses an edge | **or a line does**: `OnEdge(e)` at `axis_crossing(e.a, e.b, anchor, line)` |
| OnEdge | as before |
| OnAxis | **or on a line**: `Along` at `anchor + line * line_param(anchor, line, probe.origin, d)` |
| OnFace, Ground | as before |

- Candidates are like the others: `depth > 0`, `in_range`, not hidden, best by `better`. Skip a
  line with `|d × line| < 1e-9`, as for an axis. The one on a line touches no face.
- **Between the axes and the lines, the nearest on screen wins.** Start with the best of the axes,
  as found today. Go through the lines in order, and take the best hit of a line only if its
  `screen` is less than that of the best so far **minus 0.01 px**, or if there is none so far.
- The 0.01 px matters. From above or from the front, different lines can look exactly the same,
  and without it rounding would choose between a level line and one that climbs. So the axis wins,
  then the parallel.
- **`relation` and `axis`.** A hit on a line has that line's relation and `axis: None`. Any other
  answer has its `axis` as before. If that is `None` and `|point - anchor| > TOL`, its `relation`
  is that of the first line that `unit(point - anchor)` runs along. So "Endpoint" can also be
  parallel.

There is no new `Snap` variant: `Along` now means on the lock line or on one of these lines.

A line that passes through a face doesn't end there without a lock. The axes don't either.

## With a lock

The tool locks the direction it was given, from the anchor to the point. What a locked line meets
(points, edges, faces) is then worked out as for any lock, by the steps of `m22-snap-lock-meets`,
with no change. Only `relation` is new. It is `None` if `axis` is not, or if the point is within
`TOL` of the anchor. Otherwise, with `a` = the lock normalized:

```text
c = unit(M * a) · r
Parallel        if |c| >= 1 - 1e-9
Perpendicular   if c * c <= 2e-9
```

That is any perpendicular, not only the ones offered: the face that gave it may not be under the
cursor any more.

## Notes

- Ask each kind once. Don't work out the plain answer first and then the one with lines: this runs
  on every mouse move. One `infer_flat` that takes the reference as an option is fine.
- `flat_lock_meeting_best` already scans the edges for one direction. Give that scan its own
  function and use it for the lines too.
- **A leftover to fix here:** `Flattener::finish` builds `Flat::edge_tree` after every edit, but
  only `Flat::intersections` uses it. Build it there, inside the `get_or_init`, and remove the
  field.
- `docs/specs/m2-inference.md`, `infer(ctx, probe)`: one line that `infer_with_reference` adds
  the lines of a reference edge, with the name of this spec.

## Tests

- `tests/infer_parallel.rs` (new): cases and properties.
- `tests/infer_speed_props.rs` and `tests/infer_reference/mod.rs`: about half the questions also
  have a reference edge.
- `tests/infer_speed.rs`: only a comment changes.

Run `run-tests -p drydock-kernel --test it infer`, then `run-tests -p drydock --test it editor`.

## Out of scope

The tools, the hint text, the guide line, the guide and the README: `m22-snap-hover-tools`. The
axes through another point: `m22-snap-from-point-kernel`, which adds a field to `Reference`.

## Where to look

- `app/crates/drydock-kernel/src/infer.rs`: `Reference`, `Relation`, `infer_with_reference`,
  `edge_under`, `infer_at`, `open_transform`, `infer_flat`, `inference`, `axis_for`,
  `flat_crossing_best`, `flat_on_axis_best`, `flat_on_edge_best`, `flat_lock_meeting_best`,
  `axis_crossing`, `line_param`, `flat_ray_face`, `first_visible`, `Hit`, `Flat::intersections`,
  `Flattener::finish`.
- `app/crates/drydock-kernel/src/boxtree.rs`: `BoxTree::new`, `BoxTree::overlapping_pairs`.
- `tests/infer_reference/mod.rs`: `Scene::infer_with_edge`, `Scene::lines`,
  `Scene::perpendiculars`, `Scene::edge_under`.
- `tests/infer_parallel.rs`: `top`, `front`, `iso`, `ask`, `assert_line`, `opened`, `roof`.
