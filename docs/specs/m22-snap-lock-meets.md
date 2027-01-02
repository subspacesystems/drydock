# m22-snap-lock-meets: a locked direction ends at the edge or face you point at

## Why

With a direction locked, only points (endpoint, midpoint, center, intersection) set the length.
Over an edge or a face the line just follows the cursor, so it can't be ended exactly where it
touches another line or runs into a board.

## What changes

Only `infer`, `infer_model` and `infer_in` with an active lock (an `anchor`, and a `lock` that is
finite and not zero). Without one nothing changes, and neither do `pick`, `pick_model` and
`pick_in`. There is no new `Snap` variant and no app change.

The **lock line** runs through `anchor` along `a` = the lock normalized, both ways. `a` can be any
direction, not only an axis. Take the first of these that gives an answer:

1. **Points**, as today: the best of `flat_point_categories`, projected on the lock line, with
   its own snap.
2. **A meeting near the cursor.** Where the lock line crosses an edge, else where it passes
   through a face. A candidate like the others: `depth > 0`, `in_range` by its own point, not
   hidden, best by `better`. Edges first: a face counts only when no edge does.
3. **The edge pointed at.** The candidates of `flat_on_edge_best`, but only edges that the lock
   line crosses. The answer is that edge's crossing, however far away it is.
4. **The cursor is at the lock line.** Let `along` be today's free point, the point of the lock
   line nearest to the ray. If it has `depth > 0`, is in range and is not hidden, the answer is
   `along`.
5. **The face pointed at.** The first face the ray hits (`flat_ray_face`, `own_only` false). If
   the lock line passes through it, the answer is that point, however far away.
6. Otherwise `along`.

| Step | `snap` |
|---|---|
| 2, 3 on an edge | `OnEdge(e)` |
| 2, 5 on a face | `OnFace(f)` |
| 4, 6 | `Along` |

- So "On Edge" and "On Face" are said only of a point that is on that edge or face. An edge or
  face that the lock line never meets changes nothing: the line follows the cursor, as today.
- Step 4 lets the cursor follow the line freely in front of a wall that the line enters further
  on. Where a face covers the line, the cursor is on the face, and step 5 decides.
- Step 3 comes before step 4: a crossed edge looks close to the line only near the crossing, and
  otherwise there would be a gap around it with no snap.
- In steps 3 and 5 the meeting itself can be hidden, out of view or behind the viewer. The edge
  or the face was pointed at, and that is enough.
- When the lock points at the viewer (`|d × a| < 1e-9`), `along` is the anchor, as today, and
  steps 2 and 4 are skipped: there the cursor says no length of its own.
- `axis` comes from `inference` (`axis_for`), as today.
- A lock still always answers.

A result is only a point. Store nothing about the edge or the face anywhere.

## The arithmetic

`infer_speed_props.rs` compares with the reference in `tests/infer_reference/mod.rs` bit for bit,
so do it as written, in `f64`.

**Edge.** `axis_crossing(edge.a, edge.b, anchor, a)`, unchanged. It gives nothing for an edge
along the lock line or a crossing at the anchor.

**Face**, with `TOL` = `geom::LINEAR_TOL`:

```text
skip if |plane.signed_distance(anchor)| <= TOL
t = flat_face_t(face, anchor, a)     point = anchor + a * t
else
t = flat_face_t(face, anchor, -a)    point = anchor - a * t
```

The skip matters. Lines are often drawn in a face, and the numbers are never exact: without it
the line would "pass through" its own face at some random distance. A line meets a plane once, so
one that starts on a face never ends on it.

**`along`.** As today: `anchor + a * s` with `line_param(anchor, a, probe.origin, d)`, or the
anchor when that is `None` or the lock points at the viewer.

## Notes

- `touching_faces`: an `OnFace` candidate exempts its own face, in its own context. `Along` has
  none.
- Step 2 finds the faces with `flat.tree.along_ray` from the anchor, once along `a` and once
  along `-a`, with an infinite limit. Don't scan all faces. Edges are a plain scan, as in
  `flat_crossing_best`.
- Step 3 and `flat_on_edge_best` need the same candidates: give them one helper, and leave what
  `pick` gets as it is.
- Write the steps as one function that takes `anchor` and `a` and returns the snap and the point.
  Parallel, perpendicular and from-a-point locks will call it with other directions.

## Docs

- `docs/guide/drawing.md`, "Locking a direction": add that while a direction is locked, pointing
  at an edge or a face, also inside a component, ends the line where it meets it, and the hint
  then reads, for example, "Locked: On Edge on Red Axis"; if they don't meet, the line follows
  the cursor.
- `docs/specs/m2-inference.md`, the **Lock.** paragraph: one line that since this task edges and
  faces count too, with the name of this spec.
- Doc comments: `Snap::OnEdge`, `Snap::OnFace` and `Probe::lock`, if they no longer say it all.

## Tests

- `tests/infer_lock_meets.rs` (new): cases and properties.
- `tests/infer_speed_props.rs` and `tests/infer_reference/mod.rs`: the reference has the new
  steps, and more looks have a lock and aim at what it meets.
- `tests/infer.rs`, `tests/infer_axis_edge.rs` and `tests/infer_props.rs`: three tests that said a
  lock ignores edges and faces.

Run `run-tests -p drydock-kernel --test it infer`, then `run-tests -p drydock --test it editor`.

## Out of scope

Locks in tools that have none (Move), locking to a parallel, a perpendicular or an axis through
another point, and ending level with an edge or face that the line doesn't meet.

## Where to look

- `app/crates/drydock-kernel/src/infer.rs`: `infer_flat` (the lock branch), `axis_crossing`,
  `flat_crossing_best` (the pattern for step 2), `flat_on_edge_best`, `flat_ray_face`,
  `flat_face_t`, `first_visible`, `touching_faces`, `Hit`, `FlatFace`, `line_param`.
- `app/crates/drydock-kernel/src/boxtree.rs`: `BoxTree::along_ray`.
- `tests/infer_reference/mod.rs`: `face_meeting`, `Scene::lock_meeting`.
- `tests/infer_lock_meets.rs`: `top`, `iso`, `panel`, `wall`, `slope`, `nested`, `assert_is`.
