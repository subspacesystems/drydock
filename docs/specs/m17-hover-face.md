# m17-hover-face: the face under the cursor from inference's cached copy

A speed task. Behaviour does not change: the same face and the same distance, to the last bit.
Runs after `m17-hover-camera`.

## Problem

Push/Pull, Offset, the shape tools, Panel, Rotate and 3D text ask `infer::ray_face` which face is
under the cursor. It tests every face of the open body, on every pointer move: 6 ms on the speed
example's stack of 10,800 faces. Inference already keeps a flattened copy of the model with a box
tree over its faces (`cached_flat_in`), where the same question takes microseconds.

## What to build

### 1. `ray_face_in` (`crates/drydock-kernel/src/infer.rs`; the skeleton is there)

The answer is `ray_face`'s on the open body's `Context`. Points to get right:

- **Own faces only.** The copy also holds the faces inside instances and, with `rest`, the rest
  of the model. The open body's own faces are those with `context == 0`. Skip the others inside
  the walk, before the polygon test, and leave the limit as it is. Finding the nearest face of all
  and then checking whose it is gives wrong answers: a nearer foreign face would hide an own one.
  Compare the context, never the `FaceId`: another instance of the same component has the same ids.
- **One walk.** Let `flat_ray_face` serve both uses (for example with a flag or a filter), rather
  than writing its search and tie rule a second time. Its present callers keep their answers.
- **The ray as given.** Hand `dir` on unchanged. The walk makes it a unit vector once, as
  `ray_face` does; doing that twice can change the last bit.
- **When there is no copy.** `cached_flat_in` gives `None` when the open body's place can't be
  inverted. If the path resolves, answer with `ray_face` on the open body then. Don't use
  `open_transform` here: it refuses places where `ray_face` answers. If the path doesn't resolve,
  the answer is `None`.
- `ray_face` itself stays as it is: it is the reference, and the fallback.

### 2. The app asks for it in one place (`crates/drydock/src`)

Add one private helper on `Editor` in `editor.rs` that calls
`infer::ray_face_in(model, &self.path, !self.hide_rest, origin, dir)`. The cache has one slot and
`rest` is part of its key: a value other than the one `infer_with` passes makes the copy twice per
move. Use the helper in all five places that call `infer::ray_face` today:

- the 3D text branch of `Editor::pointer_move`, `face_under` and `picked_plane` (`editor.rs`)
- `move_push` (`editor/pushpull_tool.rs`) and `move_offset` (`editor/offset_tool.rs`)

`face_under` and `picked_plane` still read the plane from the open body's `Context`. Nothing else
in them changes.

### 3. The speed example and the record

`main.rs` already has the group `face`. Write `face_timings` (`examples/speed/cases.rs`, skeleton
at the end of the file) with four cases, in this order:

| Case | Model and open path | Before each sample |
| --- | --- | --- |
| `face stacked` | `stacked`, the root | a clone, asked once untimed |
| `face stacked first` | the same | a fresh clone, so making the copy is timed too |
| `face placed` | `placed`, its first instance open | a clone, asked once untimed |
| `face placed first` | the same | a fresh clone |

Each times one `ray_face_in` with `rest` true and the origin and direction of
`probe(Hover::Face, size)`. The first copy isn't moved, so the ray fits its coordinates too.

**Before:** time the cases with `ray_face` on the open body's `Context` in place of
`ray_face_in`. **After:** the finished code. Both on the same machine, from `app/`:

```sh
cargo run --release -p drydock --example speed -- face
```

In `docs/performance.md`:

- Write the usage as `[infer|face|draw|scene]`, and mention face hover in the first paragraph.
- Add a section `` ## After `m17-hover-face` `` at the end: the date, one table
  `| Case | Before (ms) | After (ms) |` with the four cases (medians), and a line saying that the
  first move after an edit makes the copy, which inference then shares.

Record what you measured. A trial of this spec got:

| Case | Before (ms) | After (ms) |
| --- | --: | --: |
| face stacked | 6.1 | 0.006 |
| face stacked first | 6.3 | 10.4 |
| face placed | 5.8 | 0.006 |
| face placed first | 6.1 | 25.5 |

The first move being slower is expected: it happens once after an edit, and the next few moves
earn it back. If your other numbers are far from these, find out why.

## Not in this task

- No change to the cache, its key, the flattening or the box tree.
- `material_in` stays as it is; it runs on clicks only.

## Acceptance

- `drydock-kernel/tests/ray_face_in.rs`: foreign faces in front, in the same place or alone; places
  that can't be inverted; bad rays and paths; thousands of moves, alone and mixed with `infer_in`.
- `drydock-kernel/tests/infer_speed_props.rs`: `ray_face_in` against `ray_face` on generated
  models, in every open path, after edits, undo and hiding.
- `drydock/tests/editor_face_hover.rs`: each tool in an open component under a face of the root
  (these pass today and must stay green), thousands of moves on a large model, and one caller.
- `drydock/tests/face_speed_bench.rs`: the cases and their record.
- All other tests stay green and unchanged.

The speed tests take seconds in a debug build when the work is right. When one runs into its
minute, the code is reading every face, or making the copy again, on each move.

## Where to look

- `ray_face`, `ray_face_in`, `flat_ray_face`, `cached_flat_in`, `flatten_in`, `FlatFace`, `Flat`,
  `infer_in`, `open_transform` (`crates/drydock-kernel/src/infer.rs`)
- `BoxTree::along_ray` (`crates/drydock-kernel/src/boxtree.rs`)
- `EditPath::body`, `EditPath::open` (`crates/drydock-kernel/src/editpath.rs`)
- `Editor::infer_with`, `Editor::pointer_move`, `Editor::face_under`, `Editor::picked_plane`
  (`crates/drydock/src/editor.rs`)
- `Editor::move_push` (`editor/pushpull_tool.rs`), `Editor::move_offset` (`editor/offset_tool.rs`)
- `infer_timings`, `measure`, `face_timings` (`examples/speed/cases.rs`), `probe`, `Hover`,
  `placed`, `stacked` (`examples/speed/models.rs`)
