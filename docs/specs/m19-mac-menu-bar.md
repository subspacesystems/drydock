# m19-mac-menu-bar: the menus in the Mac's menu bar

On macOS every menu goes into the system menu bar at the top of the screen and the in-window menu
bar is not drawn. Linux and Windows do not change. Builds on `m19-menu-model`.

The logic is in `src/native_menu.rs` (platform-free; the skeleton holds types and signatures;
`tests/native_menu.rs` tests it). `src/app_menu_mac.rs` only turns a `NativeMenuBar` into `muda`
objects and reports clicks. It is compiled on macOS only: the `macclippy` gate and the macOS CI job
check it, so keep every decision out of it.

## What the bar holds (`native_menus`)

- First the application menu, id `app`, title `Drydock`, from `app_menu::entries(has_settings)`
  with its labels, shortcuts and ids `drydock.about`, `.settings`, `.hide`, `.quit` (Hide is
  `NativeEntry::Hide`). Then every menu of the model in order, submenus included, with its ids,
  titles, separators and items. Callers pass a model built with `app_menu_installed: true`, so
  File > Exit and Help > About are not in it.
- Items keep the model's `checked`. Icons and hover text are dropped.

## Shortcuts, and one keypress running once

- `chord` gives a key equivalent only for shortcuts with `Ctrl` (shown as ⌘) and for function
  keys `F1`..`F12`. Such an item's label is the model's label.
- Every other shortcut (tool letters, Space, Delete, Shift+letter) is **not** claimed by the menu,
  so it cannot take typing from a text field or the measurements box. It is written after the
  label: `format!("{label} ({})", shortcut_text(Os::Mac, shortcut))`, e.g. `Erase (Delete)`.
- A chord is claimed by the first item that has it (menu order). A later item (Tools > Library)
  writes it in its label the same way.
- `unowned_events(bar, events)` drops every pressed `Event::Key` whose key (egui's `Key::name`,
  `,` being `Key::Comma`) and `command`/shift/alt modifiers equal an accelerator of `bar`, enabled
  or not, and drops `Event::Copy`, `Cut` and `Paste` when `bar` has ⌘C, ⌘X or ⌘V. The system menu
  runs those keys. With the menu installed, `App::global_input` passes its events through this
  before `clipboard_actions` and the key loop (`track_move_copy_modifier` keeps all events).

## Blocking (`native_menus` and `choose` must agree)

In this order, for each item:

1. `text_focus` and the item is `edit.undo`, `redo`, `cut`, `copy` or `paste`: enabled whatever
   the model says; `choose` gives `Choice::Text`.
2. `modal`: disabled, About, Settings and Quit included. Hide stays.
3. `typing`: cut, copy and paste disabled; undo and redo enabled (the keys reach the editor while
   typing today).
4. Otherwise the model's `enabled` (application items: enabled).

`choose(id, ..)` gives `Nothing` for an unknown or disabled item and for Hide; else
`Command(..)` with the model item's command, or `Action(app_menu::action(..))` for application
items.

## Text fields, in any window

Dialogs and torn-off panels are windows of their own, and egui keeps focus per viewport.

- `viewport_pass(ctx)`: (a) takes a text command queued for `ctx.viewport_id()`, once: Undo and
  Redo are pushed into this pass's input events as a pressed `Z` / `Y` with `Modifiers::COMMAND`;
  Cut, Copy and Paste are sent as `ViewportCommand::RequestCut` / `RequestCopy` / `RequestPaste`.
  (b) Unless this viewport's `focused` is `Some(false)`, records its id and
  `ctx.text_edit_focused()` in egui data shared by all viewports.
- `text_focus` reads that record; `queue_text_command` queues for the recorded viewport (the root
  one if none) and requests its repaint.
- Call `viewport_pass` first in `App`'s ui pass and first inside each of the three
  `show_viewport_immediate` closures (`dialog.rs`, `popup.rs`, `floating.rs`).

## Updating

`changes(old, new)` is `None` when anything but the label, enabled or checked state of items
differs (rows added or removed, recent files, accelerators, menu titles); else the changed items
in menu order. The app builds the bar once per frame, after the frame's state changes, and calls
the Mac side's `sync`, which does nothing for an equal bar, updates items in place for
`Some(changes)`, and rebuilds for `None`. `muda` flips a check item's tick when it is clicked, so
after a click on a checkable item put its tick back from the model even if the model did not
change (e.g. choosing the current tool).

## App and Mac side

- `menu_panel(ui, state, toolbars)`: when `app_menu::installed(ctx)` is false, the
  `Panel::top("menu")` with `menu_bar_with_toolbars` as `app.rs` draws it today; true: no panel,
  default outcome. `app.rs` uses it. The row holds only the five menus, so nothing else needs a
  new place. Hide it by this run-time flag, never by `cfg`.
- `NativeAppMenu::install` still installs the application menu at start-up (so ⌘Q works from the
  first moment). Add `sync(&mut self, bar)`; `poll` returns the chosen ids, oldest first, and the
  event handler queues every id. Accelerators: `cmd` is `Modifiers::SUPER`; support `,`, the
  letters and `F1`..`F12`. The Help menu is registered with `set_as_help_menu_for_nsapp`. No
  `unsafe`, no predefined Quit or About (`docs/adr/011-macos-app-menu.md`).
- For each polled id the app calls `choose` with the current model and
  `NativeContext { modal: self.modal_open() || self.picker.is_busy(), text_focus, typing }`
  (`typing`: `!editor.typed().is_empty()`). `Text` goes to `queue_text_command`; `Command` goes
  through `menu_model::apply` and is handled exactly like the in-window bar's outcome (toolbar
  save, customize, reset confirm, `apply`): share that code.

## Docs

`docs/guide/window.md` ("Menus") says that on a Mac the menus are in the menu bar at the top of
the screen, not in the window, and that Exit and About are in the Drydock menu.
`docs/guide/shortcuts.md` ("On a Mac") says tool keys are written after the name in the menus.
`README.md` says the same about where the menus are on a Mac. Both texts use the words
"top of the screen". Keep `tests/guide_coverage.rs` passing.

`screenshots.rs` (`mac_shots`) draws the in-window bar without the flag and stays as it is.

## Where to look

`MenuModel`, `MenuModel::item`, `menu_model`, `apply`, `MenuPlatform` (`src/menu_model.rs`);
`entries`, `label`, `shortcut`, `action`, `installed` (`src/app_menu.rs`); `NativeAppMenu`,
`install` (`src/app_menu_mac.rs`); `shortcut_text`, `shortcut_modifiers` (`src/shortcuts.rs`);
`key` (`src/input.rs`); `clipboard_actions` (`src/chrome.rs`); `App::global_input`,
`App::menu_state`, `App::modal_open`, and the `Panel::top("menu")` block and `native_menu` uses in
`src/app.rs`; `dialog_window_impl` (`src/dialog.rs`).
