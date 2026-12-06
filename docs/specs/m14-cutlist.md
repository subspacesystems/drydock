# m14-cutlist: cut list parts and rows (kernel)

Implement `parts` and `cut_list` in `app/crates/drydock-kernel/src/cutlist.rs` (skeleton on
main: the types `Scope`, `Part` and `CutRow` are final; fill in the two functions and add
private helpers in that file only). Tests: `app/crates/drydock-kernel/tests/cutlist.rs`,
`tests/cutlist_props.rs`, fixtures in `tests/cutlist_common/mod.rs`.

A woodworker models a piece of furniture as components and groups, one per board or panel.
The cut list names every part, gives its length, width and thickness, and counts identical
parts on one row. Read `docs/specs/m4-make-component.md` for what definitions, instances and
groups are, and `docs/specs/m4-paint.md` for face materials and instance materials.

## Terms

- **Instance** (`model::Instance`) places a definition's body inside a containing body.
  `Instance.transform` maps the definition's coordinates into the containing body's.
  Groups are instances too (`DefinitionInfo.group == true`); treat them exactly like
  components.
- **Own faces** of a definition: the faces of its body's geometry
  (`model.body(BodyId::Definition(d))?.geometry().faces()`), not those inside its instances.
  Loose edges, curves and guides never count.
- **Part**: an instance whose definition has at least one own face.
- **Assembly**: a definition with no own faces; its instances make no part themselves.
  A definition with own faces *and* instances is a part, and its instances are walked too.

## `parts(model, scope) -> Vec<Part>`

### Which instances

Start from the root body's instances, in ascending id order:

- `Scope::Model`: all of them.
- `Scope::Instances(ids)`: only those whose id is in `ids`. Ids that are not instances of the
  root body (nested instances, unknown ids) are ignored; a repeated id counts once; the order
  of `ids` doesn't matter (the walk still goes in ascending id order).

Only visible instances are walked: use `Model::visible_instances(body)` at every level, so an
instance on a hidden tag is left out together with everything inside it.

### The walk

Depth first, pre-order. For each instance `I` reached, with `parent` the accumulated
transform of its container (identity at the root) and `inherited` the material of the
nearest enclosing painted instance (`None` at the root):

1. If `I.definition` already appears on the current chain of definitions, skip `I`
   (a guard; a valid model has no such loop).
2. `A = parent * I.transform` (outer times inner). If any entry of `A` is not finite, skip `I`
   and everything inside it.
3. `mat = I.material.or(inherited)`.
4. If the definition has own faces, push a `Part` (below).
5. Walk the definition body's visible instances in ascending id order with `parent = A`,
   `inherited = mat`.

`Part.path` is the chain of instance ids from the root-level instance down to `I` (last).
`Part.definition` is `I.definition`.

### Name

`I.name` when it is not empty, else the definition's `DefinitionInfo.name`.

### Size

1. Take every point of every loop (outer and inner) of the definition's own faces, in the
   definition's coordinates, and their axis-aligned box: extents `e = max - min`.
2. Per-axis factors `s.x`, `s.y`, `s.z`: the lengths of the first three basis columns of `A`
   (`A.x_axis.truncate().length()` and so on). This handles non-uniform scale and mirroring;
   rotation and shear don't change it.
3. `d = (e.x * s.x, e.y * s.y, e.z * s.z)`, sorted descending into `size`, so
   `size.x >= size.y >= size.z` (length, width, thickness), in meters.

### Material

The material covering the most of the part's own face area, counting the **front** side
only:

- A face's front material is `body.face_materials(face).front.or(mat)`. Back sides never
  count. `None` (the default material) is a candidate like any other.
- A face's area is measured **after** the transform: transform each loop's points by `A`,
  sum `geom::area_vector` over the face's loops (holes run the other way, so they subtract)
  and take the length of the sum.
- Sum the areas per material; the largest sum wins. Two sums within `1e-9` m² of each other
  are a tie: a material beats `None`, and between two materials the lower `MaterialId` wins.

## `cut_list(model, scope) -> Vec<CutRow>`

1. **Group.** Go through `parts(model, scope)` in order. A part joins the first existing row
   with the same name, the same material, and every size component within
   `geom::LINEAR_TOL` (`<=`) of the row's size; otherwise it starts a new row with its own
   name, material and size and quantity 1. Joining adds 1 to the quantity; a row keeps the
   size of the part that started it. Different definitions may share a row.
2. **Order** the rows (a stable sort, so rows equal on every key keep the order their first
   parts had):
   1. by material: rows with a material first, ordered by the material's name (`String`
      order), then by `MaterialId` for equal names; rows with `None` last;
   2. thickness (`size.z`) descending;
   3. width (`size.y`) descending;
   4. length (`size.x`) descending;
   5. name ascending (`String` order).

Sizes compare exactly in the sort (they were already grouped with the tolerance).

## Notes

- Nothing changes the model; both functions are pure reads.
- Faces in the root body are never parts.
- The properties in `cutlist_props.rs` check that turning and moving an instance doesn't
  change its size, that one more copy adds one to its row, and that wrapping parts in an
  assembly and exploding it again leaves the rows as they were.

## Where to look

- `cutlist::Scope`, `cutlist::Part`, `cutlist::CutRow` (the skeleton).
- `model::Model::visible_instances` (in `tags.rs`), `Model::body`, `Model::definition`,
  `Model::material`, `Model::root`.
- `model::Instance`, `model::DefinitionInfo`, `model::Body::geometry`,
  `model::Body::face_materials`, `model::FaceMaterials`.
- `topology::Context::faces`, `topology::Context::loop_points`, `topology::Face`
  (`outer`, `inner`).
- `geom::area_vector`, `geom::LINEAR_TOL`.
- For comparison: `solid.rs` `face_area` (sum of `area_vector` over a face's loops) and
  `infer.rs` `MaterialWalk::body` (the same material inheritance down nested instances).
- Test fixtures: `board`, `box_in`, `place`, `place_root`, `definition`, `paint_front`,
  `hide` in `tests/cutlist_common/mod.rs`.
