# m14-library-insert-unwrap: a library component inserts as its own definition, once

Milestone M14 (sign-off fix). Kernel `copy.rs` plus one editor method.

## The problem

A library component's `model.drydock` is a model whose root holds **one instance of the
item's definition** (`docs/library-protocol.md`, "What each kind carries"; the example
server's `sample.rs` builds exactly that). Today `Editor::import_component_sourced` calls
`Editor::import_component`, which wraps the fetched model's whole root in a **new**
definition named after the title and puts the `source` record on that wrapper. So inserting
"Round leg" gives:

- definition "Round leg" (the wrapper, with the source) holding one instance of
- definition "Round leg 2" (the actual geometry, no source).

The cut list names the part "Round leg 2". Inserting the same item again makes "Round leg 3"
holding "Round leg 4": nothing is reused, so N inserts give N cut-list rows instead of one row
with quantity N.

## What to build

### Kernel: `drydock_kernel::copy` (skeletons on this branch)

`sole_definition(source: &Model) -> Option<DefinitionId>`

- `Some(d)` when `source`'s root has **no edges and no faces** and **exactly one instance**,
  and that instance's definition `d` is a component (`DefinitionInfo::group == false`).
- `None` otherwise: empty root, any loose edge or face at the root, two or more instances
  (of the same or different definitions), or one instance of a group.
- The instance's transform doesn't matter.

`import_library_item(model, source, name, undo, label) -> Result<DefinitionId, CopyError>`

- When `sole_definition(source)` is `Some(d)`:
  - `d` itself becomes the new component definition in `model`. No wrapper.
  - Its name is `name` (the item's title, not `d`'s own name in the fetched model), made
    unique with `unique_definition_name(model, name, false)`; blank is "Component".
  - Its body is a copy of `d`'s body: geometry, face materials and nested instances.
  - Every definition, material and stock item `d` reaches comes along, exactly as
    `import_component` brings them for nested definitions (same naming, same maps).
  - `d`'s own metadata stays on the new definition, as for any copied definition
    (`carry_definition_meta`, `carry_definition_stock`): its `source`, its attributes, its
    "made from" stock item and its board parameters.
  - The root instance is not copied, and its transform is dropped: the new definition's
    points are `d`'s own coordinates. No instance is placed.
  - `Err(CopyError::Empty)` when `d`'s body has no edge, face or instance.
  - As in `import_component`, only violations the import itself adds refuse it.
- Every other `source` goes to `import_component(model, source, name, undo, label)`
  unchanged: same result, same ids, same undo stack.
- One undo step labelled `label`. On any error the model and the undo stack are unchanged.
  `source` is never changed.

Suggested shape: move `import_component`'s body into a private function that takes the
definition to unwrap (or `None`). With `Some`, it skips the wrapper definition, names the clip
definition the root instance points at after `name` instead of its own name, skips copying the
clip's root, and returns that definition's new id from the definition map. `extract` keeps the
source's definition ids in the clipboard model, so the root instance's `definition` in
`clipboard.model()` names the item.

### Editor: `Editor::import_component_sourced` (`crates/drydock/src/editor.rs`)

The order is:

1. **Bad source:** a `from` that `source_is_good` refuses is the same error as today, with
   nothing changed. This check comes first, before any reuse.
2. **Reuse:** when a component definition (not a group) of `model` already has the source
   `from` (equal library, item and version; look through `model.sources()` for
   `SourceTarget::Definition`):
   - nothing is added and no undo step is pushed;
   - start placing that definition (`place_definition`) and return `Ok` with its id;
   - the editor's message is cleared, as after a normal insert.

   This applies whatever shape the fetched model has, wrapped items included. It mirrors
   `Editor::add_library_material`, which already reuses a material with the same source.
3. **Import:** otherwise import with `copy::import_library_item` instead of
   `copy::import_component`, in one undo step "Import Component":
   - errors map to messages exactly as `Editor::import_component` maps them ("Nothing to
     import"; otherwise `model_source::import_failure_message`);
   - start placing the new definition;
   - set its source to `from` in the same undo step (`UndoStack::extend_last`), as today.

`Editor::import_component` (used by the Components panel for local files) is unchanged.

Consequences the tests check:

- **Insert, place, insert again, place again:** one definition with the source and two root
  instances of it. The cut list has one row named after the item with quantity 2.
- **Undo after that:** the first undo removes only the second instance ("Place Component"),
  the next removes the first instance, and the third removes the definition ("Import
  Component").
- **New definitions:** another version, or another item, is a new definition. A definition
  that has no source (or a different one) is never reused, even when its name matches.
- **Wrapping:** a fetched root with loose geometry is still wrapped, with the source only on
  the wrapper.

The library panel's insert flow (`library_panel::apply_fetched` → `import_component_sourced`:
the component follows the cursor, a click places it) needs no change.

## Tests (frozen)

- `crates/drydock-kernel/tests/import_library_item.rs`: `sole_definition` cases;
  unwrapping, naming, transform dropped, source and attributes kept, nested definitions,
  "made from" kept, empty item; other roots identical to `import_component`.
- `crates/drydock/tests/library_insert_unwrap.rs`: the editor with real placing clicks:
  - reuse, and undo order;
  - versions;
  - definitions without the source;
  - wrapping, and reuse of a wrapped item;
  - a bad source refused before reuse.
- `crates/drydock/tests/library_source.rs`: `importing_twice_reuses_the_definition_with_that_source`
  replaces the old test that expected two definitions.

Run: `run-tests -p drydock-kernel --test import_library_item`, then
`run-tests -p drydock --test library_insert_unwrap --test library_source --test library_panel`.

## Where to look

- `drydock_kernel::copy::import_component`, `extract`, `Clipboard::model`, `definition_order`,
  `carry_definition_meta`, `carry_definition_stock`, `copy_body_into`, `map_materials`,
  `map_stock_items`, `rollback`
- `drydock_kernel::copy::sole_definition`, `import_library_item` (skeletons)
- `drydock_kernel::component::unique_definition_name`
- `drydock_kernel::meta::Source`, `SourceTarget`, `Model::sources`, `Model::set_source`,
  `source_is_good`
- `Editor::import_component_sourced`, `Editor::import_component`, `Editor::place_definition`,
  `Editor::add_library_material` (the material reuse to mirror)
- `UndoStack::extend_last`
- `drydock::model_source::import_failure_message`
