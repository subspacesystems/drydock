# m20-cutlayout-on-top: Cut Layout opens above the Cut List

On a Linux desktop, pressing `Cut layout...` can open the Cut Layout window behind the Cut
List. Both are transient for the main window only, so the window manager may stack either on
top. (A display without a window manager does not show this.)

## Behaviour

- The Cut Layout window belongs to the Cut List window: its transient parent (X11, Wayland) or
  owner (Windows) is the Cut List window, not the main window. macOS ignores the parent, as
  before.
- Every press of `Cut layout...` also raises the window: when it is already open,
  `open_cut_layout` sends `ViewportCommand::Focus` to `dialog_viewport_id("Cut Layout")`, or,
  with embedded viewports, calls `move_to_top` on its window layer (as `raise_floating_panel`
  does).
- Closing the Cut List (its close button or Escape) also closes the Cut Layout. Reopening the
  Cut List does not bring the Cut Layout back; `Cut layout...` opens it again, owned by the new
  Cut List window. So the owner of an open Cut Layout never changes, and no window has to be
  re-parented or recreated. (Windows destroys owned windows with their owner, so an open Cut
  Layout must not outlive the Cut List.) This replaces the "even after the Cut List is closed"
  sentence of `m20-cutplan-ui`.
- Other dialogs keep the main window as their parent. Pop-ups behave as before.

## Design

- `tool_windows.rs` already has the two functions as stubs, and `app/windows.rs` already calls
  them: `open_cut_layout` and `cut_layout_follows_cut_list`.
- The library marks the parent itself (in `cutplan_ui::cut_layout_window`, before the dialog is
  shown, with `egui_winit::mark_popup_parent`), so every caller gets it.
- `vendor/egui-winit/src/lib.rs`, `create_window`: the registered parent applies to any
  non-root window whose title has a marked parent, not only to pop-ups, and every titled
  non-root window is registered (the Cut List must be findable by title). Such a window is not
  made a pop-up or modal by this. Keep the existing function names (tests use them).
- Update `vendor/egui-winit/PATCHES.md` to say this.
- The window title is `Cut Layout` (from `m20-cutplan-labels`).
- `docs/guide/cut-list.md`, "Cut layout": add one sentence saying that the window stays above
  the Cut List and closes with it.

## Tests

`app/crates/drydock/tests/cutlayout_on_top_x11.rs`: three tests run headless (open, focus on a
second press, close with the Cut List). The fourth reads `WM_TRANSIENT_FOR` from real X11
windows and runs only with `DRYDOCK_GUI_TESTS=1` and a display.

## Where to look

- `open_cut_layout`, `cut_layout_follows_cut_list`, `cut_layout_window`,
  `raise_floating_panel`, `dialog_viewport_id`
- `cutplan_ui::cut_layout_window`
- `create_window`, `mark_popup_parent`, `popup_parent_title`, `popup_transient_parent`,
  `register_popup_window` (in `egui-winit`)
