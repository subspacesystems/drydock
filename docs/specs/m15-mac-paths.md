# m15-mac-paths: macOS folders under ~/Library

Drydock keeps settings and the recent-files list in a config folder, and the library client will keep
downloaded blobs in a cache folder. On macOS both belong under `~/Library`. No migration: the Mac build has
never shipped. Everything is pure (the OS is a parameter and variables are read through a function), so the
tests run on Linux.

## Config folder (`winpaths::config_dir_on`)
Order is unchanged: a non-empty `DRYDOCK_CONFIG_DIR` first. Then, per OS:
- **Windows, Linux:** unchanged.
- **macOS (`Os::Mac`):** `$HOME/Library/Application Support/Drydock`. `XDG_CONFIG_HOME` is ignored. `None` when `HOME` is unset or empty.
- Split the current `Os::Linux | Os::Mac` arm so Mac has its own. `recent::config_dir` and `recent::recent_file` already go through this function; do not change them.

## Cache folder (new `winpaths::cache_dir_on`)
Same signature as `config_dir_on`. A non-empty `DRYDOCK_CACHE_DIR` first (it does not read `DRYDOCK_CONFIG_DIR`). Then:
- **macOS:** `$HOME/Library/Caches/Drydock`; `XDG_CACHE_HOME` ignored; `None` without a non-empty `HOME`.
- **Linux:** a non-empty, absolute `XDG_CACHE_HOME` joined with `drydock`; otherwise `$HOME/.cache/drydock`; `None` without `HOME`.
- **Windows:** non-empty `LOCALAPPDATA` joined with `Drydock` then `Cache`; otherwise `USERPROFILE` joined with `AppData`, `Local`, `Drydock`, `Cache`; otherwise `None`.

Nothing calls `cache_dir_on` yet; the library cache will. Do not add other callers, and do not create folders here.

Tests: `app/crates/drydock/tests/mac_paths.rs` (frozen). Existing tests in `recent.rs` and `win_exe.rs` must keep passing.

## Where to look
- `winpaths::config_dir_on` (`show config_dir_on`): the function to split; `cache_dir_on` is a skeleton below it.
- `look::Os` (`Os::Mac`, `Os::current`).
- `recent::config_dir`, `recent::recent_file`: callers, unchanged.
- Test helper `env(&[(name, value)])` in `tests/mac_paths.rs`, same as in `tests/win_exe.rs`.
