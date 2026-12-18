# m15-mac-compile: macOS branches for the platform code

Drydock must compile for macOS and behave sensibly there. Nobody on the project has a Mac and Apple's SDK is
never used on Linux, so this task is checked on Linux: a type-check for the macOS target, plus tests of the
decisions that do not need a Mac. The macOS CI job (`m15-mac-ci`) runs the real tests later.

## Starting point (already checked)

`cargo clippy --target aarch64-apple-darwin --workspace --all-targets -- -D warnings` already type-checks
the workspace on Linux without any SDK (check needs no linker and no dependency compiles C for the target).
Keep it that way: it is this task's acceptance (below). So the work is making each macOS branch correct, not
making it compile.

## Changes

1. **`crates/drydock/Cargo.toml`**: add a third per-OS entry next to the Linux and Windows ones:
   `[target.'cfg(target_os = "macos")'.dependencies]` with `winit = { version = "0.30", default-features = false }`
   and a one-line comment saying why (the same winit that egui-winit uses; no Linux features). Do not touch
   the other two entries. Keep `Cargo.lock` consistent (`cargo update -w --offline` or just building updates
   it; no new crates should appear, since the winit patch in `vendor/winit` is shared).
2. **`picker.rs`**: implement `system_picker_available_on(os, probe)` (skeleton on the branch): `Os::Windows`
   and `Os::Mac` are `true` and never call `probe`; `Os::Linux` returns `probe()`. Rewrite
   `system_picker_available()` to call it with `Os::current()` and the existing Linux probe (the probe is
   `system_picker_available_linux` on Linux and `|| false` elsewhere, cfg-gated; no unused-function
   warnings on any target). Update the doc comments of `system_picker_available` and `Backend::System` (the
   native open and save panels through `rfd` on macOS) so none says "other systems: false". Mac then picks
   `Backend::System` by default and still honors `DRYDOCK_FILE_PICKER=builtin`.
3. **`vendor/winit/PATCHES.md`**: in the dialog parents section add a macOS line: `with_transient_parent` is
   accepted and ignored on macOS (the field exists on every platform's `WindowAttributes`; the macOS backend
   never reads it), so `egui-winit` calls it unchanged. The line must name `with_transient_parent` and say
   "macOS" and "ignored". Do not change winit source unless the macOS type-check says it must.
4. **Audit the rest** of the `cfg` blocks (the spec's check command is the judge) and fix only what is wrong
   for macOS: `portal.rs` (Linux-only gdbus; off Linux `read_scheme` is `None` and `watch` does nothing; fine),
   `desktop_entry.rs` (no-op off Linux; fine), `main.rs` `dialog_hook_lock`, `app.rs`/`update_ui.rs`
   `update_transport` and `ProcessLauncher` (macOS behaves like Linux: the offline transport, updates
   unsupported, `cfg!(windows) || FORCED_SUPPORTED` stays), `guide_help.rs` (`Os::Mac` already runs `open`),
   `drydock-update`, `drydock-release`, `drydock-kernel` `format.rs` (`cfg(unix)` is true on macOS). Update a
   comment that wrongly says "Linux" where macOS is meant. Do not add Mac paths, shortcuts or an app menu
   (own tasks), and do not touch `.github/` (`m15-mac-ci`).
5. **Real-window tests**: the X11/xdotool tests already skip unless `DRYDOCK_GUI_TESTS` is set, and the macOS
   job never sets it; leave them (they are frozen files). Do not add Linux-only code to the `egui_kittest`
   tests.

## Acceptance

- `cargo test -p drydock --test mac_platform` passes (new tests in `crates/drydock/tests/mac_platform.rs`).
- The usual gates pass on Linux (fmt, clippy `-D warnings`, tests, the Windows clippy gate).
- If the macOS target is installed (`rustup target add aarch64-apple-darwin`; the worker image may not have
  it yet): `cargo clippy --target aarch64-apple-darwin --workspace --all-targets -- -D warnings` passes
  (the `drydock` test `guide_help`/`guide_dev` need the guide built by `build.rs`, which works in a full
  checkout). If the target is not installed, say so in the commit message and rely on the above.

## Where to look

- `picker::system_picker_available`, `system_picker_available_linux`, `choose_backend`, `Backend`,
  `Picker::start` (the `rfd::FileDialog` path), `enable_main_window`.
- `look::Os` (`Os::current`), `winpaths::config_dir_on` (the pattern: a function taking `Os`, tested on Linux).
- `portal::read_scheme`, `portal::watch`; `desktop_entry::install_for_current_user`.
- `update_ui::ProcessLauncher`, `update_ui::supported`-style check at `cfg!(windows) || FORCED_SUPPORTED`,
  `app::update_transport`.
- `drydock-update`: `default_publisher_check` in `updater.rs`, the `#[cfg(windows)]` modules in `lib.rs`.
- `guide_help::browser_command`, `main::dialog_hook_lock`.
- `crates/drydock/Cargo.toml` target sections; `vendor/winit/PATCHES.md` (dialog parents section);
  `vendor/egui-winit/src/lib.rs` where `with_transient_parent` is called.
- Test helpers: `Cell` probes in `tests/mac_platform.rs`; nothing else needed.
