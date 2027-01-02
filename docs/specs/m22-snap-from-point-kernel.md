# m22-snap-from-point-kernel: the axes through a reference point

## Why

You often want a line to end level with a corner somewhere else in the drawing: straight across
from it, or straight above it. The Line and Move tools will take the point you hovered as the
reference (`m22-snap-hover-point`). This task is the kernel part: the caller passes the point, and
inference offers the three axis lines through it.

It builds on `m22-snap-parallel-kernel`, which added `infer_with_reference` and the lines of a
reference edge. Read that spec first. Here, "the edge's lines" are those.

## What changes

The skeleton in `infer.rs` has the new fields. Nothing sets them yet.

- `Reference::point`: the reference point `Q`, in the open body's coordinates. It can be any
  point; the kernel doesn't look for it in the model.
- `Reference::point_lock`: an index `i` into `Probe::axes`. The answer stays on the line through
  `Q` along that axis.
- `Inference::from_point`: the axis whose line through `Q` the answer is on. The tool labels it
  "From point" and draws a guide line from `Q` to the answer.

Without a point, or with one that isn't finite, the answer is exactly that of
`m22-snap-parallel-kernel`, and `point_lock` is ignored. `infer`, `infer_model`, `infer_in` and
the `pick` functions don't change, and always give `from_point: None`.

An answer is only a point and names. Store nothing about the reference point anywhere.

## The lines and where they meet

```text
on_line(p, o, u) = |(p - o) × u| <= TOL  and  |p - o| > TOL

meeting(o, u, o2, u2):                the point of the first line, or none
  p = o + u * line_param(o, u, o2, u2)
  p, if |p - o| > TOL and on_line(p, o2, u2)
```

- **From-lines**: the line through `Q` along `a = probe.axes[i]`, for `i` = 0, 1, 2. With an
  anchor, leave out an `i` with `|(Q - anchor) × a| <= TOL`: the anchor's own axis is that line
  and names it. `axes` already follows a turned component; use it as it is.
- **Anchor lines**: with an anchor, its three axes in order, then the edge's lines in order.

Lines that only look like they cross don't meet. Do the arithmetic as written, in `f64`:
`infer_speed_props.rs` compares bit for bit with `Scene::infer_with_reference` in
`tests/infer_reference/mod.rs`.

## Without a lock

The order of the kinds stays. The new lines join the same two kinds as the edge's lines:

| Kind | Candidates, in this order |
|---|---|
| Endpoint, Midpoint, Center, Intersection | as before |
| Crossings | 1. an axis of the anchor crosses an edge, 2. a line of the edge does, **3. an anchor line meets a from-line, 4. a from-line crosses an edge** |
| OnEdge | as before |
| On a line | 1. the anchor's axes, 2. the edge's lines, **3. the from-lines** |
| OnFace, Ground | as before |

- **Nearest on screen wins, as with the edge's lines**: a later candidate replaces the best so far
  only if its `screen` is less by more than 0.01 px, or if there is none so far.
- **3, a meeting**: for each anchor line `u`, for each from-line `a`, the point
  `meeting(anchor, u, Q, a)`. Its snap is that of the anchor line: `OnAxis(j)` with `axis:
  Some(j)`, or `Along` with the line's `relation`.
- **4, an edge**: `OnEdge(e)` at `axis_crossing(e.a, e.b, Q, a)`. Take the best of each from-line,
  then compare those in order.
- **On a from-line**: `Along` at `p = Q + a * line_param(Q, a, probe.origin, d)`. Skip it unless
  `on_line(p, Q, a)`, so never `Q` itself.
- **A line that points at the viewer** (`|d × line| < 1e-9`) gives no candidates of its own: skip
  that anchor line in 3, and that from-line in 4 and on a line. In 3 a from-line may point at the
  viewer: seen from above, a point below the red axis still marks a place on it.
- Like the other candidates: `depth > 0`, `in_range`, not hidden. A meeting and a point on a line
  touch no face.

Without an anchor there are no anchor lines. The from-lines work all the same.

A from-line that passes through a face doesn't end there without a lock. The axes don't either.

## Locked from the anchor

`Probe::lock` with an anchor, as in `m22-snap-lock-meets`, with one addition. In its step "a
crossing with an edge within the radius", start with the best edge. Then go through the points
`meeting(anchor, lock direction, Q, a)` of the from-lines in order, each with snap `Along` and by
the same 0.01 px rule. Only if there is neither do faces count. All other steps stay, and so does
`relation`.

## Locked through the point

With `point_lock: Some(i)` and no active `Probe::lock`, the locked line runs through `Q` along
`unit(probe.axes[i])`. An `i` over 2 is ignored. It works with and without an anchor, and also when
the anchor is on that line.

- It works as any lock does, with `Q` in place of the anchor: points are projected onto the line,
  then come the steps of `m22-snap-lock-meets` (`flat_lock_meeting` with `Q`). So the faces that
  don't count are those whose plane holds `Q`.
- The addition above applies here too, with the **anchor lines** as the ones to meet:
  `meeting(Q, locked direction, anchor, u)`.
- `axis` and `relation` still come from the real anchor, by the rules without a lock.

If both locks are set, `Probe::lock` counts when there is an anchor; `point_lock` does nothing.

## What the answer says

- `from_point`, for every answer, locked or not: the first from-line with
  `on_line(point, Q, a)`, else `None`. So "Endpoint" can also be from the point. This is a
  distance, not the angle test of `axis_for`: a guide line is drawn here, and it has to be right.
- `axis` and `relation` of a hit on a from-line: as for any answer that isn't on an anchor line
  (`axis_for`, then the first of the edge's lines it runs along).

There is no new `Snap` variant.

## Notes

- Ask each kind once: this runs on every mouse move. Don't work out the answer without the point
  first.
- The edge scan for one direction that `m22-snap-parallel-kernel` split off takes any point and
  direction: use it with `Q`.
- `docs/specs/m2-inference.md`, `infer(ctx, probe)`: one line that `infer_with_reference` also
  adds the axes through a reference point, with the name of this spec.

## Tests

- `tests/infer_from_point.rs` (new): cases and properties.
- `tests/infer_speed_props.rs` and `tests/infer_reference/mod.rs`: about half the questions also
  have a reference point.
- `tests/infer_speed.rs`: `moves_with_a_reference`, over a model of 44,000 edges.

Run `run-tests -p drydock-kernel --test it infer`, then `run-tests -p drydock --test it editor`.

## Out of scope

- The tools, the hint text, the guide line, the guide and the README: `m22-snap-hover-point`.
- Ending level with the point where its axes don't meet the line from the anchor. Under a lock,
  pointing at the point itself does that already.

## Where to look

- `app/crates/drydock-kernel/src/infer.rs`: `Reference`, `Inference`, `infer_with_reference`,
  `inference`, `axis_for`, `line_param`, `axis_crossing`, `flat_crossing_best`,
  `flat_on_axis_best`, `flat_point_categories`, `flat_lock_meeting`, `flat_lock_meeting_best`,
  `first_visible`, `Hit`, and what `m22-snap-parallel-kernel` added: search for
  `Relation::Parallel`.
- `tests/infer_reference/mod.rs`: `Scene::infer_with_reference`, `Scene::lines_through_point`,
  `line_meeting`, `on_line`, `Scene::lock_meeting`, `Scene::take_if_clearly_nearer`.
- `tests/infer_from_point.rs`: `top`, `front`, `iso`, `from`, `held`, `ask`, `said`,
  `assert_on_line`, `assert_plain`, `opened`.
