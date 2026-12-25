# m17-split-menubar: menu bar and menu pop-up state out of `chrome.rs`

A pure move: no behaviour, UI or public path changes. Do not fix or tidy anything on the way
(function bodies, labels, ids and order stay exactly as they are).

## The two new modules (in `app/crates/drydock/src/`)

Each starts with these two lines, then a `//!` comment saying what it holds:

    // SPDX-License-Identifier: GPL-3.0-or-later
    // Copyright (C) 2026 Subspace Systems

Declare both in `lib.rs` next to `pub mod chrome;`.

- **`menubar.rs`**, the menu bar and its rows: `MenuState`, `recent_labels`, `ItemLayout`,
  `menu_item_layout`, `menu_item`, `menu_check_item`, `toolbars_submenu`, `MenuOutcome`,
  `menu_bar`, `menu_bar_with_toolbars`, `menu_bar_inner`.
- **`menu_popup.rs`**, the state and drawing of the menu and submenu pop-ups: everything from
  `MENU_MARGIN` through `submenu_button` (the string-key constants and `MENU_LABELS`,
  `menu_scroll`, `popup_rows`, `popup_max_height`, the open-menu and open-submenu functions,
  the placement functions, `RootClose`, `FOCUS_GRACE`, `RootInput`, `root_close`,
  `STEP_FOCUS_WINDOW`, `root_close_repaint_after`, `close_menus_from_root`, `MenuSwitch`,
  `menu_switch_step`, `shown_menu`, `request_menu_step`, `top_menu`).

`src/popup.rs` already exists and is something else (the pop-up window mechanism); leave it
where it is. The dialog windows (name prompt, About, Model Info), the toolbar, tool tables,
measurements and status hint stay in `chrome.rs`.

## Public paths

Every item that is `pub` or `pub(crate)` today stays reachable as `chrome::X`: re-export it
from `chrome.rs` with `pub use` (`pub(crate) use` for `MENU_MARGIN`, `popup_rows`,
`popup_max_height`, as far as something outside still names them). No caller or existing test
needs an edit. Items that were private and are now used across the two new modules or by
`chrome.rs` become `pub(crate)`, nothing wider. No `allow(dead_code)` or `allow(unused)`.

## Tests

- `tests/menubar_split_layout.rs` (fails now): the functions are in their module and no longer
  in `chrome.rs`, which drops under 900 lines; each new module is under 1,200.
- `tests/menubar_moved_behaviour.rs` (passes now, must keep passing): Edit and View items,
  the submenu row, the recent-file tooltip.
- All existing tests stay green, unchanged.

## Where to look

`app/crates/drydock/src/chrome.rs`: `MenuState`, `recent_labels`, `menu_item_layout`,
`menu_item`, `menu_check_item`, `menu_scroll`, `popup_rows`, `popup_max_height`,
`clear_submenu`, `close_menus_from_root`, `top_menu`, `submenu_button`, `toolbars_submenu`,
`menu_bar_inner`. Users of the paths: `context_menu.rs`, `popup.rs` (`request_menu_step`),
`toolbars.rs` (`menu_item`, `menu_check_item`).
