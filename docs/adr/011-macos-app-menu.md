# ADR-011: the macOS app menu through `muda`

Status: Accepted, 2026-12-10

## Context
On a Mac the first menu belongs to the application: About, Settings, Hide, Quit. winit builds a default one whose Quit terminates the process without asking about unsaved changes, so we need our own (`docs/specs/m15-mac-app-menu.md`). Options: winit's hooks (only switch the default menu on or off), `objc2-app-kit` directly (all `unsafe`, needs an exception like ADR-009), or `muda` (the menu crate of the Tauri project).

## Decision
- Use `muda` 0.17 (Apache-2.0 OR MIT), `default-features = false`, in a `cfg(target_os = "macos")` dependency of the `drydock` crate. Its new transitive crates (`keyboard-types`, `crossbeam-channel`, `windows-sys` variants for the lock file only) are MIT or Apache-2.0 or both; `objc2` and `objc2-app-kit` were already in the lock through winit.
- Our code stays safe: `unsafe_code = "forbid"` is not relaxed and no new ADR-009-style exception is made.
- Quit and About are custom menu items, not muda's predefined ones, so they run our `Action`s (the unsaved-changes prompt, our About window). Hide is the predefined one (the OS does it).
- What each item does is decided in `src/app_menu.rs`, which has no platform code and is tested on Linux.

## Consequences
- Linux and Windows builds do not compile `muda` (lock-file entries only).
- The real behavior is checked by the macOS CI job and later on a real Mac.
