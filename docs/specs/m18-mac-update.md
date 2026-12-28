# m18-mac-update: the Mac offers, installs and restarts into an update

On macOS, Drydock checks the Mac manifest, downloads the new `.dmg`, replaces `Drydock.app` with
`drydock_update::install_image` (m18-mac-update-install) and restarts, after the same
unsaved-changes question as on Windows. When it can't, it says why in plain words. Windows and
Linux behave as before.

Out of scope: the user guide, README and `docs/` (m18-mac-docs), and `macinstall.rs`.

The skeleton is in place: `update_ui::{Replacer, Step::Install, UpdateEvent::Quit}`,
`UpdateUi::{with_replacer, installing}`, `src/update_mac.rs`, and the wiring in `app.rs` and in
`update_windows` (quit on `UpdateEvent::Quit`, no unsaved prompt and no closing while
installing). Keep the signatures.

## `drydock-update` (`updater.rs`)

- **No Mac manifest.** When the manifest request (not the signature's) answers
  `TransportError::Http(404)` and the channel's `manifest_url` ends in `/manifest-mac`, the check
  ends `UpToDate`, manual or not: the latest release has no `.dmg`. All other failures, and 404
  on any other channel, stay as they are.
- **File name.** When the manifest's `installer_url` ends in `.dmg`, the download is
  `drydock-<version>.dmg` (`.part` while downloading); otherwise `drydock-<version>-setup.exe` as
  now. `cleanup_downloads` removes old `drydock-*.dmg` and `drydock-*.dmg.part` files too, and
  keeps those of the version it is told to keep. Other files stay.

## `update_ui.rs`

- `supported()` is also true on macOS: `cfg!(windows) || cfg!(target_os = "macos") ||` the test
  switch. Not on Linux.
- With a replacer (`with_replacer`), the `Launcher` is never called.
- **Cannot update.** While an update is `Available`, if `Replacer::check` fails, the notice and
  the Updates window show its text where the "Download and update" button would be, and
  `download_and_update` does nothing. "Release notes" and "Later" stay. `check` writes to the
  disk: remember the answer (per version), don't ask every frame. Asking again when the Updates
  window is opened is fine.
- **Restart.** Where the launcher would be started (`begin_restart`, `answer_unsaved`,
  `after_saved`), start `Replacer::install` on a new thread with the `Ready` path and manifest,
  and return `Step::Install`. Nothing is installed before the unsaved-changes question is
  answered with Save (and saved) or Discard.
- **While installing** (`installing()` true, until the result is handled): `restart_pending()` is
  true, `prompt_showing()` false, `show` draws a small window "Installing Drydock X.Y.Z..." with
  no buttons and keeps requesting repaints.
- **Result** (handled in `show`):
  - installed: `relaunch(path)`; `Ok` makes `show` return `UpdateEvent::Quit`, once.
  - relaunch failed: status "Drydock X.Y.Z is installed. Quit and open Drydock again to use it."
  - install failed: the status text is the replacer's error, and the "Update ready" window shows
    it too and can be tried again. The app keeps running.

## `update_mac.rs`

`message(error)` returns exactly these texts:

| `InstallError` | Text |
| --- | --- |
| `NotInBundle` | This copy of Drydock is not running from Drydock.app, so it can't update itself. |
| `ReadOnlyLocation` | Drydock can't update itself here. Drag it to the Applications folder and open it from there. |
| `NoWriteAccess(dir)` | You don't have permission to change {dir}, so Drydock can't update itself. Download the new version and install it by hand. |
| `BadDownload` | The downloaded update is damaged. It was not installed. |
| `Mount(text)` | The downloaded update could not be opened: {text} |
| `NoAppInImage`, `UnsafeEntry` | The downloaded file is not a Drydock update. It was not installed. |
| `TeamMismatch` with `installed: None` | This copy of Drydock is not signed, so it can't update itself. Download the new version and install it by hand. |
| other `TeamMismatch` | The update is not signed by the same developer as this copy of Drydock. It was not installed. |
| `BadSignature` | The update's signature is not valid. It was not installed. |
| `Io(kind)` | The update could not be installed: {`io::Error::from(kind)`} |
| `RestoreFailed { kept }` | The update failed and Drydock could not be put back. Your previous version is at {kept}: move it back before you quit. |

`SystemBundle`:

- `current()`: the default `MacSystemTools`, `std::env::current_exe()`, `/usr/bin/open`, this
  process's id.
- `check` is `check_location`, `install` is `install_image`; errors go through `message`.
- `relaunch(app)`: start, without waiting for it, a `/bin/sh` that waits until process `pid` is
  gone (`kill -0` in a loop with a short sleep) and then runs `<open> -n <app>`. Pass `pid`, the
  program and the path as **arguments** to the script, never inside its text (paths have spaces,
  quotes and `$`). Standard input, output and error are null.

## Wiring

- `app/windows.rs`, `update_ui_for_new`: on macOS, add `with_replacer(SystemBundle::current())`
  (if that fails, keep going without updates: return `None`).
- `update_transport`: on macOS `drydock_update::Transport` is `drydock_net::NativeTransport::new()`.
- `.github/workflows/release.yml`, the `mac` job: a job-level `env` with
  `DRYDOCK_UPDATE_URL: https://github.com/${{ github.repository }}/releases/latest/download/manifest-mac`
  and `DRYDOCK_UPDATE_KEY: ${{ vars.DRYDOCK_UPDATE_KEY }}` (the job already has an `env` block; add
  to it). No `DRYDOCK_UPDATE_SIGNER`: the Apple team check replaces it.

## Tests

`tests/mac_update.rs`: `run-tests -p drydock --test it t_mac_update::`. Also keep green:
`t_update_ui::`, `t_mac_platform::`, `--test mac_sign`, `--test mac_notarize`,
`--test update_ui_hidden`, and `run-tests -p drydock-update`. Do not edit tests or `tests/it.rs`.

## Where to look

- `src/update_ui.rs`: `UpdateUi`, `UpdateUi::show`, `UpdateUi::launch`, `UpdateUi::restart_pending`,
  `Restart`, `supported`.
- `src/update_mac.rs`: `message`, `SystemBundle`.
- `drydock-update/src/updater.rs`: `Updater::check`, `Updater::fetch_manifest`, `Updater::download`,
  `Updater::cleanup_downloads`.
- `drydock-update/src/macinstall.rs`: `InstallError`, `check_location`, `install_image`,
  `MacSystemTools`.
- `src/app/windows.rs`: `update_ui_for_new`, `update_transport`.
- `tests/mac_update.rs`: `Mac` (the replacer's stand-in), `Fake`, `harness`, `ready`.
