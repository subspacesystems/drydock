# m14-part-stock-material: A part shows its stock item's material

## Problem
A board made from an "Oak 1x4" stock item whose material is Oak (textured) is drawn in the default
material; the same for plywood panels of a Birch ply item. `StockItem::material` ("the material
parts made from it get when they have none of their own") is read only by the cut list, never when
the scene is built for drawing.

## The rule
The material an instance gives its faces and what it contains is, in order:
1. its own `Instance::material`;
2. else the material of the stock item its definition is made from (`Model::made_from`);
3. else the material inherited from the instance it sits in.

A face with a material of its own (front or back) keeps it; that is applied where faces are
resolved, as today. The result of step 1-3 is what the instance passes down as "inherited" to what it
contains, so a group made from an Oak item shows Oak on its unpainted, un-stocked children, and a
child made from a Birch item shows Birch.

## Change
- Kernel (`stock_items.rs`): two methods on `Model` (skeleton on the branch, bodies
  `unimplemented!`): `stock_material(definition) -> Option<MaterialId>` (the material of the item the
  definition is made from; `None` when made from nothing, the item has no material or the
  definition doesn't exist) and `effective_material(&Instance, inherited) -> Option<MaterialId>`
  (the rule above). Every place below calls these; nothing else re-implements the rule.
- Cut list (`cutlist.rs`, `visit` and `part`): compute the instance's material with
  `effective_material` and pass that down as `inherited`; `part`'s final
  `.or_else(|| item.material)` goes (the helper covers it). Faces still win, as in `most_material`.
  Existing cut-list tests stay green.
- Scene (`drydock-dae/src/scene.rs`, `Draw::walk`'s instance collection, ~line 273):
  `self.material(model.effective_material(instance, inherited_id))`. `inherited` there is an
  index into the scene's materials; keep the walk's types, but resolve the rule on `MaterialId`s (for
  example carry the inherited `MaterialId` next to the index, or map the index back). Both
  `kernel_scene` and `kernel_scene_editing` (including the instances along the open edit path,
  wherever the edit path's inherited material is computed) must follow it.
- Eyedropper (`infer.rs`, `MaterialWalk::faces/body/rest` and the path prefix in the function that
  seeds `inherited` from `path.steps`): `instance.material.or(inherited)` becomes
  `model.effective_material(instance, inherited)`. A face that shows Oak because of its stock item
  is sampled as Oak.
- Explode (`explode.rs`, ~341, `material: instance.material.or(material)`): the exploded
  instance's effective material, so the pieces look as they did before exploding.
- Print/export mesh (`drydock-mesh/src/print_mesh.rs`, `walk`, `instance.material.or(inherited)`):
  same helper, so 3MF colors match the viewport. No DAE writer exists; nothing else writes
  instance materials.
- No UI code needs to change: changing a stock item's material or a part's "Made from" already
  ends in `refresh_document`, which rebuilds the scene with `kernel_scene`/`kernel_scene_editing`.
  Check that this is true for the stock window's edit and for Entity Info's Made from (they call
  `refresh_document`); if one path only redraws, make it rebuild the scene.
- Paint and copy keep treating a stock item's material as "in use".

## Tests (already on the branch; do not edit)
- `drydock-kernel/tests/part_stock_material.rs`: `stock_material`, `effective_material` (own
  material wins, stock before inherited, inherited passes when no stock material, nested), and
  the cut list for a stocked part inside a painted group.
- `drydock-dae/tests/part_stock_scene.rs`: a board of an Oak item lands in Oak's batch with Oak's
  texture; a Birch ply panel in Birch's; an item without a material draws in the default batch; own
  instance material wins; stock beats the group's material; changing the item's material moves its
  boards to the new batch (and to the default one when it is cleared); the edit view draws stock
  materials too.

## Where to look
`Model::made_from`, `Model::stock_item`, `StockItem::material`, new `Model::stock_material` and
`Model::effective_material` (stock_items.rs); `visit`, `part`, `most_material` (cutlist.rs);
`kernel_scene`, `kernel_scene_editing`, `Draw::walk`, `Draw::material` (drydock-dae/src/scene.rs);
`MaterialWalk` and the material-sampling function taking `(model, path, rest, probe)` (infer.rs);
`explode` instance copying (explode.rs); `walk` (print_mesh.rs); tests: `board`, `place`,
`definition`, `material` in tests/cutlist_common, `world`, `batch_names` in part_stock_scene.rs.
