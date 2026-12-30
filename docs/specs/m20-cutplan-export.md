# m20-cutplan-export: save the cut layout as a printable file

A "Save as HTML..." button in the Cut layout window writes one self-contained HTML page: the
same lines as the window, each board and sheet as an inline SVG diagram, and the allowances used.
The user prints it from a browser. No new dependency.

Builds on `m20-cutplan-ui` (`docs/specs/m20-cutplan-ui.md`): `LayoutView` is what the window
shows, and the page is made from it.

## The button
- `cutplan_ui::cut_layout_window`: a button `Save as HTML...` next to the `Saw kerf` and
  `Edge trim` boxes. Disabled when the view has no groups and nothing unplaced. A click sets
  `dialog.save_clicked` (already declared). No signature changes.

## The file dialog
Like the Cut List's CSV (`files::csv_request`, `SaveMode::Csv`), with a new `SaveMode` variant.
- `files::cut_layout_request(path)` (skeleton): starts in the model's folder, suggests
  `STEM-cut-layout.html` (stem as `csv_request`), title `Save cut layout`, one filter `HTML` with
  `["html"]`.
- `.html` is added when the chosen name has no extension (`picker::finish_path` and our own
  `SaveDialog`). `SaveDialog` uses the same title, lists `.html` files, and its button says `Save`.
- `app/windows.rs`: after the layout window, take `cut_layout.save_clicked` (reset it) and queue
  the request. A method `write_cut_layout_html(path)` there, called from `App::finish_save` in
  `app.rs`, builds the view for the window's scope, `model.length_format()` and
  `cut_layout.settings`, and writes `cut_layout_html(...)` with the document's file stem as
  `name` (else `model`). Report success and failure as `write_cut_list_csv` does
  (`files::write_csv` writes any string). No window or writing code in `app.rs`
  (`tests/app_windows_layout.rs`).

## The page (`cutplan_html::cut_layout_html`)
Pure: a string from its arguments. Every string from `view`, `name` and `field_text` is escaped
everywhere it is written (`& < > " '` as `&amp; &lt; &gt; &quot; &#39;`). Nothing external: no script, link,
image, URL or `@import`; inline SVG needs no `xmlns`. The tags below are written exactly, with
those class names and no other attributes where none are shown.

- `<!DOCTYPE html>` ... `</html>`, `<meta charset="utf-8">`, `<title>Cut layout: NAME</title>`,
  `<h1>Cut layout: NAME</h1>`.
- `<p>Saw kerf: K</p>` and `<p>Edge trim: T</p>`, with `cutplan_ui::field_text`.
- With no groups and nothing unplaced: `<p>No parts</p>`.
- Per group, `<section class="group">`: `<h2>NAME</h2>`, a `<p>` per `buy` line, `<p>` with
  `waste`, then per piece:
  - `<figure>`, `<figcaption>TITLE</figcaption>`, the `<svg>`, then `<ol class="parts">` with a
    `<li>LABEL</li>` for each part in order, `</figure>`. No `<figure>` or `<section>` nesting.
- If `unplaced` isn't empty, after the groups: `<section class="unplaced">` with
  `<h2>Not placed</h2>` and a `<ul>` of `<li>LINE</li>`.
- A `<style>` with `@page { size: landscape; margin: 10mm; }`, `break-before: page` for every
  group section after the first, and `break-inside: avoid` for figures. Black on white, whatever
  the app's theme.

### Diagrams
- One scale per group, in millimetres per meter:
  `min(PAGE_WIDTH_MM / longest piece x, PAGE_HEIGHT_MM / widest piece y)`.
- `<svg width="Wmm" height="Hmm" viewBox="0 0 W H">` with `W, H = piece.size * scale`, so one
  user unit is a printed millimetre. Write numbers with at least 3 decimals of precision.
- First `<rect class="stock" x="0" y="0" width=".." height=".." .../>`, then per part, in order:
  `<g class="part">` holding a `<rect x y width height>` (`at * scale`, `size * scale`) with a
  `<title>LABEL</title>` (inside the rect element or beside it), and at most one `<text>`.
  Parts have a light fill and a dark outline; the stock is white with an outline, so offcuts and
  kerf show. Fill and stroke may be attributes or CSS. Attributes are written `name="value"`.
- The text is, the first that fits: `N: LABEL`, `N: NAME`, `N`, where `N` counts from 1 in the
  piece (the number of the list entry) and `NAME` is the label up to its last `": "`. A text of
  `c` characters fits when `0.6 * FONT_MM * c + 1 <= width` and `1.2 * FONT_MM <= height` (the
  rect, mm). If none fits, no `<text>`. Font size `FONT_MM` (user units). `<g class="part">` has no
  nested `<g>`.

## Documents
- `docs/guide/cut-list.md`, in `## Cut layout`: the `Save as HTML...` button, that the file opens
  and prints in a browser (choose landscape), and what is on it.
- `README.md`: the "Woodworking and building" bullet says the cut layout is printable (the word
  `printable`).

## Not in scope
PDF, printing from the app, overall totals across stock items.

## Tests
`run-tests -p drydock --test it t_cutplan_html` (`tests/cutplan_html.rs`, already in
`tests/it.rs`).

## Where to look
- `cutplan_html.rs` (skeleton)
- `cutplan_ui.rs`: `LayoutView`, `GroupView`, `PieceView`, `PartView`, `CutLayoutDialog`,
  `cut_layout_window`, `layout_view`, `CutLayoutCache::get`, `field_text`
- `files.rs`: `cut_layout_request`, `csv_request`, `write_csv`
- `file_dialogs.rs`: `SaveMode`, `csv_path`, `SaveDialog::target`, `SaveDialog::show`,
  `SaveDialog::enter`
- `picker.rs`: `PickRequest::save`, `finish_path`
- `app.rs`: `finish_save`; `app/windows.rs`: `open_csv_save_dialog`, `write_cut_list_csv`,
  `show_windows`
- `tool_windows.rs`: `cut_list_scope`, `cut_layout_window`
