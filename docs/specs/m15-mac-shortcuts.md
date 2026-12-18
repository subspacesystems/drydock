# m15-mac-shortcuts: ⌘ instead of Ctrl on macOS

On a Mac the shortcut key is ⌘ (Command), and menus write shortcuts as symbols. Nobody on the project has
a Mac, so the OS is a parameter and the tests run on Linux. **Linux and Windows behavior must not change**:
same menu text, same keys, same tool modifiers (sign-off checks the Ctrl shortcuts in the real window).

## What is already right

egui's `command` modifier is Ctrl on Linux and Windows and ⌘ on Mac. The app already turns it into its own
`Modifiers::ctrl` (`app::to_modifiers`), so every shortcut that goes through `input::key` (New, Open, Save, Save
As, Undo, Redo) already answers to ⌘ on a Mac, and egui turns ⌘X/C/V into `Event::Cut/Copy/Paste`
(`chrome::clipboard_actions` stays as it is; do not change it). Wheel-through (`command` + wheel in the viewport)
also stays ⌘ on Mac. What is wrong on a Mac: the menus and hints say `Ctrl`, and the tool modifiers below
use ⌘, which Mac users expect to be ⌥ (Option).

## Decisions, one per case

| Where | Linux and Windows | macOS |
| --- | --- | --- |
| File and Edit shortcuts (New, Open, Save, Save As, Undo, Redo, Cut, Copy, Paste) | Ctrl | ⌘ (unchanged logic) |
| Selection toggle (click with the modifier, any selection tool) | Ctrl | ⌘ |
| Selection remove, Paint sampling | Alt | ⌥ (unchanged) |
| Wheel through surfaces | Ctrl + wheel | ⌘ + wheel (unchanged) |
| Move: tap the modifier to switch copy mode | Ctrl | ⌥ |
| Scale: scale about the center | Ctrl | ⌥ |
| Tape Measure: point guides | Ctrl | ⌥ |
| Push/Pull | no modifier today | nothing to map |

On a Mac, in Move, Scale and Tape Measure, ⌘ does nothing as a tool modifier (its keyboard shortcuts still
work: ⌘S saves while the Move tool is active), and the Control key does nothing anywhere (egui reports it as
`ctrl` without `command` on a Mac).

## Changes

Skeleton on the branch: `src/shortcuts.rs` (`pub mod shortcuts;` in `lib.rs`). Its doc comments are the
contract; implement every function.

1. **`shortcuts.rs`**: the pure functions. `os(ctx)` returns what `set_os` stored in the context's data
   (`Id`-keyed temp or persisted value, your choice) and else `Os::current()`; `shortcut_text` converts the
   Linux-written text; `shortcut_modifiers` and `tool_modifiers` are the two modifier maps; `LoneModifier::feed`
   is the existing copy-toggle tracking moved out of `App::track_move_copy_modifier`, with the OS's tool modifier
   in place of `command`: it follows the same rules as today (a modifier-change event that raises the modifier
   starts a tap, "lone" only if not typing and the tool is Move; any non-modifier key press or pointer press
   ends the tap's loneness; the tap counts when the modifier drops while still lone and not typing and the tool
   is Move). The tool modifier is `command` on Linux and Windows and `alt` on Mac. The modifier keys themselves
   (`Key::ControlLeft` and the like) do not end a tap, as now.
2. **`chrome.rs`**: `menu_item` shows `shortcuts::shortcut_text(shortcuts::os(ui.ctx()), shortcut)` instead of
   the raw `shortcut` text, for the width and the painted label alike (so every menu row picks it up; the call
   sites keep passing the Linux-written text). Check `menu_item_layout` and the menu width code: a Mac row must
   be wide enough for its symbols.
3. **`app.rs`**: use `shortcuts::os(ctx)` (the context's default is `Os::current()`):
   - keyboard shortcuts and the `!mods.ctrl && !mods.alt` text-typing gate: `shortcut_modifiers`;
   - the viewport pointer path (`to_modifiers` at the `ui.input(...)` that feeds `editor_click`, `input::drag`
     and `set_point_guides`): `tool_modifiers(os, current_tool, i.modifiers)`;
   - the copy toggle: a `LoneModifier` field replaces `ctrl_down` and `ctrl_lone`; `track_move_copy_modifier`
     calls `feed` and toggles `Editor::set_move_copy` for each count;
   - the strings "Ctrl: copy" (status bar) becomes `format!("{}: copy", tool_modifier_name(os))` and
     "No model - Ctrl+O to open" uses `shortcut_text`;
   - delete `to_modifiers` once nothing uses it.
4. **Hints**: grep `src/` for any other `Ctrl` string shown to the user (tooltips, hints, `hints.rs`, prompts) and
   route it through `shortcut_text` or `tool_modifier_name`. Doc comments and test names may keep saying Ctrl.
5. **Guide**: `docs/guide/shortcuts.md` is hand-written, not generated; keep every `Ctrl` there (the guide
   tests read those strings) and add a short section "On a Mac" saying: `Ctrl` in this guide is ⌘ on a Mac
   and `Alt` in selection and Paint is ⌥; Move's copy toggle, Scale's about-center and Tape Measure's point
   guide use ⌥ instead of `Ctrl`; menus show ⌘, ⇧ and ⌥. Plain words, our own. Do not touch other guide
   pages. There are no keyboard-shortcut settings in the app, so nothing else to change.
6. **Fonts**: the symbols ⌘ ⇧ ⌥ must render. The test `the_app_glyphs_exist_in_the_loaded_fonts` checks the
   loaded fonts. If it fails, do not add a font (licenses, size): report it, and the fallback is
   `shortcut_text` on Mac writing `Cmd+`, `Shift+`, `Option+` words (`Cmd+Shift+S`) and `tool_modifier_name` on
   Mac returning `Option`; then update the Mac expectations in the tests in `mac_shortcuts.rs` accordingly in a
   follow-up question to the orchestrator (the tests are frozen; ask rather than edit them).

## Acceptance

- `cargo test -p drydock --test mac_shortcuts` passes (frozen).
- All existing tests still pass, notably `menus*`, `guide_coverage`, `clipboard_keys`, `editor_move_copy`.
- No change to Linux/Windows menu text, shortcut behavior or tool modifiers.
- Behavior beyond these tests (⌘ in the real Mac window) is checked by the macOS CI screenshots (`m15-mac-screenshots`)
  and on a real Mac later; do not add macOS-only code paths: the OS is data.

## Where to look

- `app::to_modifiers`, `App::track_move_copy_modifier`, `App::global_input`, the viewport pointer code that calls
  `to_modifiers(i.modifiers)` before `editor_click`, and the `ctrl_down`/`ctrl_lone` fields.
- `chrome::menu_item`, `chrome::menu_item_layout`, `chrome::clipboard_actions` (unchanged), `chrome::tool_shortcut`.
- `input::key`, `input::Modifiers`, `input::Tool`; `look::Os`.
- `shortcuts.rs` skeleton (`os`, `set_os`, `shortcut_text`, `shortcut_modifiers`, `tool_modifiers`, `uses_option`,
  `tool_modifier_name`, `LoneModifier`).
- Tests: `tests/mac_shortcuts.rs` (the helpers `CTRL_KEY`, `CMD_KEY`, `OPTION`, `menu_harness`), `tests/menus_items.rs`
  (label queries on shortcuts), `tests/editor_move_copy.rs`, `tests/clipboard_keys.rs`.
