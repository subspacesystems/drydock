# m17-dedup-kernel: one copy of the helpers repeated in the kernel

A refactor. Behaviour, file format and public API stay exactly as they are.

Paths are in `app/crates/drydock-kernel/src`.

## What

Keep one `pub(crate)` copy of each helper in the file given, delete the others (inline ones
too) and make every caller use it. Move the existing body; do not rewrite it.

| Shared helper | Lives in | Replaces |
| --- | --- | --- |
| `Loop::reversed(&self) -> Loop` | `topology.rs` | `reverse_loop` (`faceoffset.rs`, `sweepface.rs`, `pushpull.rs`; and the by-value one in `faces.rs`), `reversed_loop` (`transform.rs`, `movemerge.rs`, `explode.rs`), `turn_loop` (`repair.rs`) |
| `Face::reversed(&self) -> Face` | `topology.rs` | `reversed_face` (`transform.rs`, `movemerge.rs`, `explode.rs`) |
| `face_loops(&Face) -> Vec<Loop>` | `topology.rs` | the copies in `faceoffset.rs` and `pushpull.rs` |
| `bad_matrix(&DMat4) -> bool` | `geom.rs` | the copies in `transform.rs`, `movemerge.rs` and `copy.rs` |
| `has_entity(&Body, Entity) -> bool` | `model.rs` | `has_entity` (`transform.rs`, `movemerge.rs`, `copy.rs`) and the same `match` written inline in `component.rs` (`make_component`), `paint.rs` and `erase.rs` |
| `copy_loop`, `copy_face` | `copy.rs` | the copies in `component.rs` |

`has_entity` takes the body. The `transform.rs` and `movemerge.rs` callers look the body up
first; a missing body counts as "not there", as today.

## Similar but different: leave these alone

- `turn_face` (`repair.rs`) reverses each loop but keeps the **order** of the holes.
  `Face::reversed` also reverses the order of the holes. Keep `turn_face`; it only calls
  `Loop::reversed`. The same goes for any other place that reverses loops one by one.
- `bad_transform` (`explode.rs`): another limit and no affine check.
- `mapped_face` (`explode.rs`): skips edges it cannot map, where `copy_face` panics.
- `loops` (`solid.rs`, `cutlist.rs`): iterators over borrowed loops.

Keep the order of the checks in every caller. In particular `transform_sticky` still tests
whether the geometry stays in place before anything looks at the matrix.

## Tests

`tests/dedup.rs` (new): what the callers do with holed faces (mirror, explode, repair,
push, paste), bad and barely good matrices, missing entities of each kind, and a check
that each helper is defined once, in the file above. The existing tests stay green and
unchanged.

## Where to look

- `reverse_loop`, `reversed_loop`, `turn_loop`, `reversed_face`, `turn_face`, `face_loops`
- `bad_matrix`, `has_entity`, `copy_loop`, `copy_face`
- `make_component`, `paint`, `erase`, `transform`, `transform_attached`, `extract`
- `Loop`, `Face`, `EdgeUse` (`topology.rs`), `Body` (`model.rs`), `Entity` (`select.rs`)
