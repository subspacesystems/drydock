# m15-mac-app-menu: the macOS application menu

On a Mac the first menu in the menu bar is the application's: **About Drydock**, **Settings…**, **Hide Drydock**, **Quit Drydock**. winit builds a default one, but its Quit ends the process without the unsaved-changes prompt, so Drydock installs its own. Nobody on the project has a Mac: the logic lives in a platform-free module with Linux tests, and the native part is a thin macOS-only layer checked by the macOS CI job (and by its screenshot, if the job can capture the menu bar). **Linux and Windows behavior must not change.**

Needs `m15-mac-shortcuts` only for the guide section it adds. The in-window hiding keys on whether the native menu is installed, which happens only on a Mac, so no OS parameter is needed.

## Decisions

| Question | Decision |
| --- | --- |
| How | `muda` 0.17, as `docs/adr/011-macos-app-menu.md` records (already in `Cargo.toml` and `Cargo.lock` on this branch, `cfg(target_os = "macos")` only). No `unsafe`; `unsafe_code = "forbid"` stays. |
| About, Quit | Custom `muda::MenuItem`s, not the predefined ones, so they run our `Action`s: About opens our About window (`Action::About`); Quit is `Action::Exit`, which sends the window Close command, so a modified document gets its "save changes?" prompt. Never use `PredefinedMenuItem::quit` (it terminates without asking). |
| Hide | `PredefinedMenuItem::hide` with our label, so the OS hides the app (⌘H). No `Action`. |
| Settings… (⌘,) | The app has no preferences window. Its only app-wide setting is the update setting in the Updates window (Help > Check for Updates...), so Settings… does `Action::CheckForUpdates`, and the item exists only when `update_ui::supported()` (false on a Mac until M16: then the menu has no Settings… row). `app_menu::entries(has_settings)` takes that flag. When a real preferences window exists, a later task repoints it. |
| Keys | ⌘, ⌘H ⌘Q as muda accelerators (`Modifiers::SUPER` with `Code::Comma`, `KeyH`, `KeyQ`). The native menu consumes them, so egui never sees ⌘Q. |
| In-window menus | On a Mac whose native menu installed, File > Exit and Help > About Drydock... are hidden (Mac convention); everything else stays, including Help > Check for Updates.... If the install fails, both stay, so the user can still quit. Linux and Windows are untouched. Hiding is `app_menu::show_in_window(app_menu::installed(ctx), item)`; hide File's separator above Exit with it too (no dangling separator). |
| Texts | `app_menu::label` and `shortcut`; the native menu uses the labels, the shortcut table is for tests and any future in-window display. Only the name "Drydock" appears in menu text and in any bundle or menu id (clean room: no other product's names). |
| Default menu | Switch winit's default menu off so ours is the only one: eframe `NativeOptions::event_loop_builder` with winit's macOS `EventLoopBuilderExtMacOS::with_default_menu(false)` (check the vendored winit with `show`; if the hook is absent in this winit, install ours on the first frame instead, which replaces winit's). |

## Changes

1. **`src/app_menu.rs`** (skeleton on the branch; its doc comments are the contract): implement `entries`, `label`, `shortcut`, `action`, `show_in_window`, `set_installed` and `installed` (a temp value in the context's data, default false).
2. **`src/app_menu_mac.rs`** (macOS only; skeleton on the branch): `install(ctx, has_settings)` builds a `muda::Menu` with one `Submenu` whose rows come from `app_menu::entries`, calls `init_for_nsapp()`, and sets a `MenuEvent` handler that maps each clicked id back to its `AppMenuItem` (a `Mutex<Vec<_>>` or channel in `NativeAppMenu`) and calls `ctx.request_repaint()`. It must run on the main thread: call it from `App::new` (eframe's creation closure runs there). `poll` drains the queue. Return `None` rather than panic if anything fails. Keep all `unsafe` out; use muda's safe API only.
3. **`app.rs`**: on macOS, `App` holds `Option<NativeAppMenu>`, created in `App::new`; when it is `Some`, call `app_menu::set_installed(ctx, true)`. Each frame, for every polled item, `self.apply(app_menu::action(item)?, ctx, frame)` (the same path the in-window menu uses). Nothing of this compiles on Linux (`#[cfg(target_os = "macos")]` on the field, the setup and the poll); the Linux build must not change.
4. **`chrome.rs`**: gate the `Exit` row (with its separator) and the `About Drydock...` row on `app_menu::show_in_window(app_menu::installed(ui.ctx()), item)`.
5. **`main.rs`**: the `event_loop_builder` hook above, `#[cfg(target_os = "macos")]` only.
6. **Guide**: `docs/guide/shortcuts.md` has a section "On a Mac" (from `m15-mac-shortcuts`): add one sentence there that on a Mac, About, Hide and Quit (⌘Q) are in the Drydock menu in the menu bar, and Quit still asks about unsaved changes. Our own words; touch nothing else in the guide.

## Acceptance

- `cargo test -p drydock --test mac_app_menu` passes (frozen).
- Existing tests still pass, notably `menus`, `menus_items`, `guide_coverage`.
- Linux and Windows menus, keys and behavior are unchanged; the Linux and `winclippy` builds do not compile `app_menu_mac.rs`.
- The macOS CI job builds it (`cargo build` for both Mac targets). Whether the menu really appears with the right rows, and Quit prompts about unsaved changes, is looked at in the macOS screenshots (`m15-mac-screenshots`) and on a real Mac later; say in the commit message what could not be verified here.

## Where to look

- `app_menu.rs` skeleton (`AppMenuItem`, `Entry`, `entries`, `label`, `shortcut`, `action`, `show_in_window`, `set_installed`, `installed`) and `app_menu_mac.rs` (`NativeAppMenu`, `install`, `poll`).
- `chrome::menu_bar_inner` (the File menu's Exit row and the Help menu's About row, around `Action::Exit` and `Action::About`), `chrome::menu_item`.
- `App::apply`, `App::new`, `Effect::Exit` (sends `ViewportCommand::Close`; the close-request handler asks about unsaved changes), `Effect::About`, `Effect::CheckForUpdates`, `update_ui::supported`.
- `main.rs` (`eframe::NativeOptions`).
- `muda`: `Menu`, `Submenu`, `MenuItem`, `PredefinedMenuItem::hide`, `MenuItem::new`, `Accelerator`, `MenuEvent::set_event_handler`, `Menu::init_for_nsapp` (read with `show <name> muda`).
- Tests: `tests/mac_app_menu.rs`, `tests/menus.rs` (`Seen`, `harness`, `open`).
