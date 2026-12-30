# Part names on narrow boards; title capitalization (M20)

Two user reports about the cut layout and the app's window titles.

## 1. Narrow boards show their part names

A 2x4 on a 16 ft scale is about 10 points tall, too low for a line of text, so no part has a
name. Board diagrams get a least height; sheets stay to scale.

`GroupView::board` (already set by `layout_view`) says which groups are boards.

- **Window** (`cutplan_ui.rs`): the scale along the board (x) is the one computed today. In a
  board group, a piece whose height at that scale is below `MIN_BOARD_HEIGHT` is drawn
  `MIN_BOARD_HEIGHT` tall: its y scale is `MIN_BOARD_HEIGHT / piece.size.y`. The diagram,
  every part's rectangle on it (position and size), its hover area and its painted name all
  use the two scales. Taller boards and all sheets use one scale, as now.
- **Saved page** (`cutplan_html.rs`): the same rule with `MIN_BOARD_HEIGHT_MM`, applied to the
  `<svg>` size and `viewBox`, the stock rectangle, the part rectangles, and the height given to
  `fitted_text`.
- A part too short or too narrow for its name stays without one (hover and the list under the
  saved diagram still name it). The fitting rules do not change.

## 2. Window titles use title capitalization

Change these titles, everywhere the title is written (window, embedded dialog and native file
picker), including doc comments that quote them:

| Now | New |
| --- | --- |
| Cut layout | Cut Layout |
| Save cut layout | Save Cut Layout |
| Save cut list | Save Cut List |
| Save model | Save Model |
| Open model | Open Model |
| Import component | Import Component |
| Import into model | Import into Model |
| Export {format} to folder | Export {format} to Folder |
| Unsaved changes | Unsaved Changes |
| Mesh units | Mesh Units |
| Update available | Update Available |
| Update ready | Update Ready |

The saved page's `<title>` and `<h1>` become `Cut Layout: NAME`.

Buttons, menu items, labels, headings inside a window and messages stay as they are (the button
is still `Cut layout...`).

## Guide

In `docs/guide/cut-list.md`, write the window's name as `Cut Layout window` wherever the window
is meant (keep the heading `## Cut layout` and the button name `Cut layout...`), and say that
narrow boards are drawn wider than to scale so that part names can be read; lengths along the
board and whole sheets are to scale.

## Tests

`tests/cutplan_ui.rs`, `tests/cutplan_html.rs`, and the new titles in
`tests/picker_requests.rs`, `tests/modal_file_dialogs.rs`, `tests/modal_prompts.rs` and
`tests/unsaved_save_x11.rs`.

## Where to look

- `layout_contents`, `draw_diagram`, `paint_fitted_text`, `cut_layout_window`, `GroupView`
- `write_group`, `write_figure`, `fitted_text`, `cut_layout_html`
- Titles: `PickRequest` builders in `picker.rs`, `SaveDialog` and `OpenMode` titles in
  `file_dialogs.rs`, `prompts.rs`, `update_ui.rs`
- Test helpers: `harness`, `view_of`, `painted_text`, `close`, `parts_of` (cutplan_ui tests);
  `view`, `part`, `blocks`, `number`, `rect` (cutplan_html tests)
