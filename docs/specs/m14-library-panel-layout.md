# m14-library-panel-layout: the Library window reads at a glance

## Problem
Tyrel's try of M14 (#59): the Library window is "fairly clunky": it is not clear that the list on
the left is categories and the list on the right is items. Today `library_ui` shows an unlabeled
category list, rows of a 40 px picture, a title and tags, and the buttons under both lists.

## Layout (top to bottom)
1. **Library line:** a strong label `Library: <title>` (the library's own title from its
   handshake; just `Library` while unknown). The window's own title stays `LIBRARY_TITLE`
   (`Library`): its viewport id and repaint code depend on it.
2. **Tab row** and **search row**: unchanged (labels `Components`, `Materials`, `Stock`,
   `Search`, the `Search` button, spinner and `Getting <title>...` / `Searching...`).
3. **Three framed panes side by side**, each in a `Frame` with a visible stroke, each
   `LIBRARY_PANE_HEIGHT` (320) points tall inside, with a fixed height so the dialog's fit loop
   (`dialog_window_impl`, `m14-dialog-fit-scroll`) never sees a list grow with its content: give
   each `ScrollArea` `.max_height(LIBRARY_PANE_HEIGHT)` and `.auto_shrink([false, false])` (or an
   equivalent that keeps the height fixed even when the ui offers 10000 points).
   - **Categories** (about 170 wide): a strong label `Categories`, a separator, then the list as
     today (`All`, then `<name> (<count>)` indented by depth; same labels, same clicks).
   - **Results** (takes the remaining width): a strong header label from `results_header`, a
     separator, then a wrapping grid of **cards**. The offline, truncated and `No items found`
     messages and the error line (with `Nothing for this search is stored on this computer.`)
     show in this pane under the header, not under the window. The "no source" error `The
     library is not available` shows here too.
   - **Details** (about 240 wide): a strong label `Details`, a separator, then either
     `Select an item to see its details.` or the selected item's details (below), and the
     item's action buttons at the bottom of the pane.
4. **Status line** (`panel.status`, e.g. `Inserted Euro hinge 35 mm`) under the panes.
5. The window size in `library_window` becomes 900 x 560 (the fit loop adjusts the height).

Resizable split panes are not needed; fixed widths are fine.

## Cards
- A card is one interactive widget (`Sense::click()`) about `CARD_THUMB + 16` points wide whose
  accesskit label is the entry's title (`WidgetInfo::labeled(.., title)`; one node per card with
  exactly that label; the title is painted, not a second label widget). It holds a
  96 x 96 point picture area and the title under it (wrapped to at most two lines, then
  clipped). Tags are not shown on the card (they are in the details).
- The picture area keeps the existing accessibility labels exactly: `Thumbnail: <title>` once the
  texture is there, `No thumbnail: <title>` (a framed placeholder) before, both on a
  96 x 96 rect. The picture is scaled to fit the square, keeping its aspect ratio (small
  pictures are enlarged). The request for the texture
  (`panel.thumbs.request(..)` when `ui.is_rect_visible(rect)`) stays as it is.
- The selected card is drawn with the selection background and stroke; hover is highlighted.
- A click selects (`LibraryPanel::select`). A **double-click on a component card** also fetches
  it (`panel.fetch(ctx, index, false)`, as Insert does). Double-clicking a material or stock card
  only selects.

## Details pane
For the selected entry (`panel.selected`):
- the title (strong), then the picture at about 96 x 96 (same texture and labels as the card's
  picture is not required; a second picture with its own label is fine, but do not reuse the
  `Thumbnail:` / `No thumbnail:` labels, the card's picture keeps them unambiguous), then
- the tags joined with `, ` as one weak label (nothing when there are none),
- once `panel.details()` has arrived: the description as a wrapped label (nothing when empty) and
  each row of `ItemDetails::rows` as a pair of labels: the name (weak) then the value, one pair
  per line (a two-column `Grid` is fine),
- the actions as today, same labels and meaning: Components `Insert`; Materials `Apply` and
  `Add to Model`; Stock `Add to Model`. They are always shown (disabled while nothing is
  selected or `panel.busy()`), in this pane.
While the details are loading, or when loading failed, the pane shows the title, picture, tags and
actions only (a failed details load is silent; it never sets `panel.error`).

## `results_header(tab, category, query, count) -> String`
`query` is trimmed. Items: `1 item`, otherwise `N items` (also `0 items`).
- no category, no query: `All components: N items` / `All materials: ..` / `All stock items: ..`
- category only: the path with `/` shown as ` > `: `Furniture > Legs: 2 items`
- query only: `Search "square": 1 item`
- both: `Search "white" in Wood > Oak: 3 items`

`LibraryPanel::header()` is `results_header` for the **listing the panel holds**: the tab,
category and query it was searched with (remember them when `search` starts; typing in the
Search field without searching changes nothing), and `listing.entries.len()`. `None` before the
first listing and after a failed search. The results pane shows it above the cards.

## Library title
- `LibrarySource::title() -> Option<String>`: the stored handshake's title, no request. Add
  a small accessor to `CachedClient` (`crates/drydock-library/src/cache.rs`, next to
  `stored_handshake`, e.g. `pub fn library_title(&self) -> Option<String>`) and use it.
- `Listing::title` is set from it by the search worker (after the search and the category call,
  so the handshake has been stored); `LibraryPanel::library_title()` returns the newest
  listing's title. A fresh panel with no listing: `None`.

## Details data
- `format_length(meters) -> String`: 1 m or more: meters rounded to 2 decimals, trailing zeros
  and a bare point dropped (`2.44 m`, `3 m`); less than 1 m: millimeters rounded to 1 decimal,
  same trimming (`38.1 mm`, `600 mm`).
- `item_rows(kind, attributes) -> Vec<(String, String)>`, in this order, leaving out anything
  missing or of the wrong type (never an error, never a panic):
  - Component: no rows.
  - Material: `Texture size` = `texture_size_m` pair as `<a> x <b>` through `format_length`
    (`600 mm x 300 mm`; an ASCII `x`); when there is no usable size, `Texture` = `None`. Then
    `Species` (`wood.species`), `Cut` (`wood.cut`), `Finish` (`finish`), each when a string.
  - Stock: `Nominal` (`nominal`, string), `Thickness` (`thickness_m`), `Width` (`width_m`, boards
    only), `Lengths` (`lengths_m` list as `2.44 m, 3.05 m`, only when non-empty), `Sheet size`
    (`sheet_size_m` pair as above), `Grain`: `length` -> `Along the length`, `width` ->
    `Across the width`, `none` -> `None` (an unknown value: no row).
  The values are metric on purpose (the library's own units); showing them in the model's units
  is a later change.
- `LibrarySource::details(entry) -> Result<ItemDetails, String>`: the item's `description`
  (`CachedClient::item` for the entry's item id; the item, not the version) and `item_rows` of
  the version the entry names (`read_version`, kind checked as for fetching). `Err` is one line
  starting with the entry's title, as `fetch_material` does.
- `LibraryPanel::select(ctx, Some(i))`: sets `selected`, drops the old details and starts a worker
  that calls `details`; a reply for a selection that is no longer current is dropped (keep a
  serial like `search` does). It calls `request_library_repaint` when done; `poll` takes the reply
  and `details()` returns it. The job does **not** count in `busy()` (the actions stay enabled).
  `select(ctx, None)` clears `selected` and the details. Selecting the already selected entry
  does nothing. `search` and `set_tab` clear the details together with `selected`.
  `library_ui` uses `select` instead of assigning `selected`.
- No source (`LibraryPanel::new(None)`): `select` sets `selected` and starts nothing.

## Guide
Update `docs/guide/library.md`: describe the three panes (Categories, results with its header
and cards, Details with the actions), selecting a card, double-clicking a component to insert it,
and what the details show for each kind. Keep the existing facts: `Tools > Library`, the
`thumbnail` sentence with a grey square under `## Searching` (a test requires "thumbnail" and
"grey"/"gray" there), `Insert`, `Apply`, `Add to Model`, the offline section. Our own words.

## Tests (already on the branch; do not edit)
- New `tests/library_layout.rs`: `format_length`, `results_header`, `item_rows` for each kind,
  `LibrarySource::{details, title}`, the panel's `header`, `library_title`, `select`, `details`,
  and kittest checks of the panes' headings, the header text, 96 pt thumbnails with the title
  below, details for a component, a material and a stock item, double-click insert, bounded pane
  height in a 4000-point-tall window.
- The existing library test harnesses were widened from 760 x 560 to 1100 x 700 (the cards need
  room and every card must be visible so its thumbnail is requested). Their label lookups did not
  change: `Search`, `All`, `<name> (<count>)`, `Insert`, `Apply`, `Add to Model`,
  `Thumbnail: <title>`, `No thumbnail: <title>`, `Offline...`, `No items found`.
- Cards use `Sense::click()`, so in the tests' tree the title label is the card's node.
  Existing tests that did `get_by_label(<title>)` on a selectable row still find one node, as
  long as the details pane is not showing that title yet (it is after a selection; the new
  tests use the first match for that reason).
- Run in the worker image: `run-tests -p drydock --test library_layout`, then the other
  `library_*` tests (`library_panel`, `library_thumbs`, `library_thumb_request`,
  `library_repaint`, `library_insert_unwrap`) and the `drydock-guide` and `guide_coverage` tests.

## Where to look
`library_ui`, `LibraryPanel` (`search`, `set_tab`, `set_category`, `fetch`, `poll`), `Listing`,
`Reply`, `request_library_repaint`, `library_window`, `LIBRARY_TITLE`, `LIBRARY_PANE_HEIGHT`,
`results_header` (skeleton) in `crates/drydock/src/library_panel.rs`; `LibraryEntry`,
`LibrarySource::{read_version, fetch_material, fetch_stock, details, title}`, `present`,
`parse_positive_pair`, `ItemDetails`, `format_length`, `item_rows` (skeletons) in
`library_source.rs`; `ThumbCache::{request, poll, texture}` (`library_thumbs.rs`);
`CachedClient::{item, stored_handshake}` (`drydock-library/src/cache.rs`),
`Handshake::title`, `Version::attributes`, `Item::description` (`drydock-library/src/types.rs`);
`dialog_window`, `DialogWindow` (`dialog.rs`); test helpers `world`, `World::{entry, at,
fresh_source}` in `tests/library_common`, `harness`, `pump`, `card` in `tests/library_layout.rs`.
