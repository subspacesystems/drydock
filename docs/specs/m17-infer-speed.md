# m17-infer-speed: faster inference on large models

Speed only. `infer_in`, `pick_in`, `infer_model`, `pick_model`, `infer`, `pick`, `ray_face` and
`material_in` answer exactly what they answer today: the same snap, the same ids, the same point
to the last bit, the same winner of a tie. Their signatures stay.

Paths are in `app/crates/drydock-kernel/src` unless they say otherwise.

## Why it is slow

- Every candidate within the snap radius is tested against every face (`is_hidden`), also the
  candidates that can't win.
- Every face test projects the whole face to 2D, also when the ray passes far from it.
- A root without instances takes a second copy of the code, which looks every point up in the
  `Context` and fits every plane again on each call. That copy has no cache.
- Making the flattened copy builds a `BTreeSet` of faces for each vertex and edge, and reads a
  component again for each of its instances.

## What to change

### 1. A box tree: new private module `boxtree.rs`

A tree over axis-aligned boxes in one flat `Vec` of nodes. Up to 4 boxes to a leaf; split at the
median of the box centers along their widest axis (`select_nth_unstable_by`, `total_cmp`). An
empty tree is allowed.

One query: `along_ray(origin, dir, limit, visit)`. It calls `visit` with the index of every box
that the ray may pass at some `0 <= t <= limit`. `visit` returns the new limit or stops the
search (`std::ops::ControlFlow`). A box too many is fine; a box too few is a wrong answer:

- Grow each box in the test by `1e-9 * (1 + largest coordinate in the tree + largest coordinate
  of the origin)`.
- Where a component of `dir` is below `1e-12`, don't divide: check that the origin is between the
  two sides on that axis.
- Skip a box only when it starts strictly after `limit`. Faces at exactly the same distance must
  all be visited, because ids decide between them.

### 2. One flattened copy for everything (`infer.rs`)

Delete the `Context` versions of the search (`is_hidden`, `endpoint_best`, `midpoint_best`,
`center_best`, `on_edge_best`, `on_axis_best`, `point_categories`). Everything asks the `Flat`:

- `infer` and `pick` on a bare `Context` flatten it with the identity transform, without a cache.
- `infer_model` and `pick_model` always use the cached copy, also without instances.
- `infer_model` and `infer_in` share one body, and so do `pick_model` and `pick_in`. One
  thread-local cache is enough: the key of `CachedFlatIn`, with an empty path for the root.

Making the copy:

- Read each body once per flattening (ids, positions, loops as ranges into one `Vec` of points)
  and transform that for each instance.
- Fit the plane to the **transformed** outer points, as today. Skip faces without a plane.
- Number the contexts in the same order as today: they decide ties. Keep a table from the
  context number to its owner and `BodyId`; items then hold only the number.
- Drop the `touching` sets. Look the touching faces up when a candidate is tested
  (`edges_of_vertex`, `faces_of_edge` on the body's `Context`, or on the bare one). The cache key
  guarantees that the model is still the one that was flattened.
- Give each face the box around its **outer** points, grown by `LINEAR_TOL` plus the largest
  distance of an outer point from the face's plane. A face whose corners don't lie in one plane
  is hit outside the box of its corners. Build the tree over these boxes.

### 3. Searching

- **Candidates:** collect those in front and within the radius, sort them by the rules of
  `better` (screen distance, depth, owner, context, id), and return the first that isn't hidden.
  Call `project` for every point, as today: the kernel can't know which points it maps near the
  cursor, so don't skip points by ray or cone.
- **Hidden:** walk the tree with `length - TOL` as the limit. Skip the candidate's own faces,
  matched by context **and** id. Stop at the first face with `t < limit`.
- **First face:** walk the tree and lower the limit to the best `t` so far. Ties go to the lowest
  owner, context, id.
- The test of one ray and one polygon keeps its steps and tolerances. Write it once, for
  `flat_face_t` and `face_t`. `face_t` (used by `ray_face` and `material_in`) then reads the
  outer points once instead of twice. Leave the rest of `material_in` alone.

### 4. The speed example (`app/crates/drydock/examples/speed/cases.rs`)

`infer_timings` warms the cache for the `placed` cases only. Warm it for the `stacked` cases too,
and add the case `infer stacked first` after `infer stacked ground`: a fresh clone, as for
`infer placed first`. One loop over the two models is enough.

## The record

Do part 4 first and run the infer group on today's kernel. Run it again at the end, on the same
machine, both in a release build:

```sh
cargo run --release -p drydock --example speed -- infer
```

In `docs/performance.md`, add a section "After `m17-infer-speed`" at the end of the file: the
date and one table with the ten infer cases, before (ms) and after (ms), medians of these two
runs. Leave the other sections as they are. Paste real numbers. A trial of this spec got:

| Case | Before (ms) | After (ms) |
| --- | --: | --: |
| infer stacked corner | 63 | 0.2 |
| infer stacked edge | 68 | 1.5 |
| infer stacked first | 62 | 15 |
| infer placed corner | 9 | 0.8 |
| infer placed edge | 13 | 6 |
| infer placed first | 91 | 22 |

If yours is far from that, find out why.

## Tests

- `tests/infer_speed_props.rs` compares every answer with `tests/infer_reference/mod.rs`, a plain
  search without cache or tree. It passes today and must stay green after every step. When it
  fails, the kernel is wrong, not the reference.
- `tests/infer_speed.rs` asks about 10,800 faces with thousands of points in reach, and moves 500
  times over loose geometry. Its four tests fail today, each after a minute. They take about
  5 seconds together in a debug build once the work is done.
- `app/crates/drydock/tests/speed_bench.rs`: the new case, and its row in `docs/performance.md`.
- All other tests stay green and unchanged.

Suggested order: part 4 and the "before" run; one flattened copy (part 2, without the tree);
sorted candidates; then the tree. Run `infer_speed_props`, `infer`, `infer_model`, `infer_cache`
and `edit_path` after each.

## Not in this task

- The app calls `ray_face` on the bare `Context` for some tools, and its `project` works out the
  camera again for each point. Both are a later task.

## Where to look

- `Probe`, `Snap`, `Hit`, `Owner`, `better`, `Flat`, `flatten`, `flatten_in`, `gather_flat_body`,
  `gather_flat_rest`, `cached_flat_in`, `flat_face_t`, `flat_is_hidden`, `flat_ray_face`,
  `face_t`, `infer_in`, `pick_in`, `open_transform`, `MaterialWalk` (`infer.rs`)
- `EdgeTree` (`topology.rs`): a small box tree in the same style
- `Context::loop_points`, `Context::edges_of_vertex`, `Context::faces_of_edge` (`topology.rs`)
- `fit_plane`, `Plane::signed_distance`, `to_plane_2d`, `point_in_polygon_2d`, `LINEAR_TOL`
  (`geom.rs`)
- `Model::cache_key` (`model.rs`), `Model::visible_instances` (`tags.rs`), `EditPath`
  (`editpath.rs`)
- `infer_timings`, `measure` (`app/crates/drydock/examples/speed/cases.rs`)
