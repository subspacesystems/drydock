# m14-library-multi-add: add several library items, or a whole category, at once

Milestone M14 (try-it fix, #59). Builds on `m14-library-panel-layout` (results cards, the
details pane with its action buttons, `LibraryPanel::select`); merge main before you start.

## What the user wants

"No easy way to import several things or a whole category." In the Library window:

- Results can be **multi-selected**: Ctrl-click toggles an item, Shift-click chooses a range,
  **Select all** / **Select none** buttons act on the current results (so a whole category when
  a category is selected and the search is blank).
- With more than one item chosen the details pane shows `N selected` and one button
  `Add N to Model` (replacing Insert / Apply / Add to Model; with one or none chosen the pane is
  as the layout task made it).
- The batch is fetched **off the UI thread** with progress (`Adding 3 of 7...`) and a `Cancel`
  button. Everything that arrived goes into the model as **one undo step**. Items that fail are
  named in the status message and the rest still go in. Items already in the model (same
  `source`) are skipped, not duplicated.
- Components go in as definitions **without starting placement**; materials as Add to Model (not
  painted); stock as Add to Model. The single **Insert** keeps placing exactly as today.

Skeletons with `unimplemented!("m14-library-multi-add")` are on this branch; tests are frozen in
`app/crates/drydock/tests/library_multi_add.rs`. Read their doc comments: they are the contract.

## Choosing (`LibraryPanel`, `library_panel.rs`)

- A chosen set of indices into `listing().entries` (`chosen()`, ascending) plus an anchor (the
  last plain or Ctrl-clicked index). `click(ctx, index, modifiers)`: plain = only that item
  (also selects it for the details pane: where `select(ctx, Some(i))` exists use it, otherwise
  set `selected`); `modifiers.command || modifiers.ctrl` = toggle, anchor moves to `index`;
  `modifiers.shift` = replace the set with the range anchor..=index (either direction), the
  anchor stays; Shift with no anchor acts as a plain click. `selected` is the last clicked item
  while it is chosen, else the highest chosen, else `None` (the details pane follows `selected`).
- `select_all(ctx)` chooses every current result (anchor: first); `select_none(ctx)` clears the
  set, the anchor and `selected`.
- `search`, `set_tab` and `set_category` clear the chosen set and anchor with `selected`.
- Window: the result cards call `click` with `ui.input(|i| i.modifiers)`; `Select all` and
  `Select none` buttons sit in the results header (beside the count); chosen cards are drawn
  like the selected card. With two or more chosen the details pane shows the label
  `N selected` and the button `Add N to Model` (no Insert/Apply/Add to Model); no details are
  loaded for several. The button calls `add_chosen`, disabled while `busy()`.
  While a batch runs, the status area shows `Adding {finished + 1} of {total}...` with a spinner
  and a `Cancel` button (`cancel_batch`); the progress text is gone when it is done.

## The batch job (`LibraryPanel`)

- `add_chosen(ctx)`: one worker thread fetches the chosen items one after another, in index
  order, with the same fetch code as `fetch(.., apply = false)` (factor the per-item closure out
  of `fetch`; do not duplicate it). A failed item goes to `failed` as `(title, one-line reason)`
  and the thread goes on. An `AtomicBool` set by `cancel_batch` is checked before each item.
  Progress is sent after each item. `busy()` is true from `add_chosen` until `poll` has seen the
  final reply; a batch and a single fetch never run together (`fetch` is ignored while a batch
  runs, as while another fetch). `poll()` keeps returning only single fetches; the finished
  batch is kept for `take_batch()` (once). Clear `status` and `error` when it starts.
- Repaint requests as the other workers (`request_library_repaint`).
- App (`app.rs`, `library_window`): after `poll`, `take_batch()`; with a result and an open
  model call `apply_batch`, set `library.status` to `batch_summary(&report)` and, when
  `report.failed` is not empty, `library.set_error` to the failure lines
  (`"{title}: {reason}"` joined by newlines); refresh and start the texture fetch when
  `report.added > 0`, as for single items. A cancelled batch applies what arrived.

## Putting the batch in the model

- `Editor::add_component_sourced(model, source, name, from)`: `import_component_sourced` without
  `place_definition`; returns the id and whether it is new. Make `import_component_sourced` call
  it and then place (no behaviour change there).
- `UndoStack::merge_since(count, label)` (kernel `model.rs`) and `Editor::merge_undo_since`:
  join the steps above `count` into one labelled step.
- `apply_batch(editor, model, result) -> BatchReport`: note `editor.undo_stack().undo_count()`,
  then per item: decide `skipped` when the item's source already exists in the model (a
  definition for components, a material, a stock item; repeats inside the batch count too),
  else add through `add_component_sourced` / `add_library_material` / `add_library_stock`;
  an `Err` goes to `failed` as `(title, message)`. After all, `merge_undo_since(before,
  "Add from Library")`. `editor.placing()` must be as before; the Paint Bucket's current
  material may change as `add_library_material` does today. Editor messages left by the
  individual adds are cleared. Report `cancelled` from the result.
- `batch_summary(&report)`: exact strings in the tests.

## Guide

`docs/guide/library.md` already has the new section "Adding several items at once" (on this
branch); keep the window's wording (`Select all`, `Select none`, `Add N to Model`, `Cancel`,
`Adding 3 of 7...`) the same as the page, and change the page if you must.

## Not here

- Applying (painting) several materials, placing several components, other libraries.
- Stock's default material (`m14-library-stock-material`): use whatever `fetch_stock` /
  `add_library_stock` do at the time; do not depend on it.
- No new setting, no change to single Insert / Apply / Add to Model.

## Where to look

`LibraryPanel` (`fetch`, `poll`, `search`, `set_tab`, `set_category`, `busy`, `select` once
merged), `Reply`, `Fetched`, `apply_fetched`, `library_ui`, `library_window`,
`request_library_repaint` in `library_panel.rs`; `library_window` in `app.rs`;
`Editor::{import_component_sourced, place_definition, add_library_material,
add_library_stock, undo_stack}`; `UndoStack::{push, extend_last, undo_count, undo_label}` and
`ModelEdit` in `drydock-kernel/src/model.rs`; `copy::import_library_item`; test helpers `world`,
`World`, `FakeServer` in `tests/library_common/mod.rs`; the kittest `harness` and `pump` helpers
in `tests/library_panel.rs` and `tests/library_multi_add.rs`.
