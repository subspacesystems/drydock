# m14-update-ask-first: never download without asking (#54)

Today "Check automatically" downloads the installer in the background and then offers
"Restart and update". New rule: a check only tells the user. Nothing is downloaded until the user
presses **Download and update**, which downloads, verifies (hash, and the publisher check from
`m14-update-publisher-check`), asks about unsaved changes, then starts the installer and quits.
Crates `drydock-update` and `drydock`; the docs page `docs/guide/updates.md` is already rewritten
(do not change it). Tests are frozen: `drydock-update/tests/update_check.rs`,
`drydock/tests/update_ui.rs`. Skeleton stubs (`unimplemented!`) are in `update_ui.rs`.

## 1. `drydock-update`

- `Updater::spawn`'s schedule thread checks (startup delay, then every interval) and never calls
  `download`: delete the `if updater.mode() == Mode::Auto && Available { updater.download(false) }`
  block. `Updater::download` runs only from `Command::Download` (`Background::download_now`) or a
  direct call. No check, automatic or manual, touches the installer URL.
- `Mode`: `Auto` is "check at startup delay and daily, report Available"; `Off` as before.
  Keep the `NotifyOnly` variant only because `tests/update_publisher.rs` (from
  `m14-update-publisher-check`) still names it: document it as "the same as `Auto`, kept so older
  callers compile" and give it no behaviour of its own. Update the `Mode` doc comments.
- **Leftovers:** when the schedule thread starts (before the startup delay, in every mode, with no
  network), delete every `drydock-*-setup.exe` and `drydock-*-setup.exe.part` in `download_dir`
  (an older Drydock may have downloaded them in the background). Other files stay; a missing
  folder is fine. The existing cleanup inside `check` stays.
- Everything else (cancel deletes the `.part` file and returns to `Available`, hash check, reuse of
  a verified file on an explicit download, `State::Downloading { received }`) is unchanged.

## 2. `drydock` (`update_ui.rs`, and `app.rs` only if needed)

- **Setting:** `UpdateSetting` loses `NotifyOnly`: `ALL` is `[Auto, Off]` with labels
  "Check automatically" and "Off". `parse` maps the line `check notify` to `Auto` (last good line
  wins, so `check notify` after `check off` is `Auto`); `to_text` never writes it. The
  window shows only the two radio buttons.
- **The notice** (a `dialog_window` titled "Update available", drawn from the next frame as the
  ready prompt is, using the same `prompt_armed` idea). `notice_showing()` is true while the state
  is `Available` or `Downloading` and the user has not answered Later for that version this run.
  - `Available`: label "Drydock X.Y.Z is available", the "Release notes" link (as in the ready
    prompt), buttons "Download and update" and "Later". Later stores the version in `later`, hides
    the notice and downloads nothing.
  - `Downloading`: label starting "Downloading Drydock X.Y.Z" with the received and total size, a
    progress bar, and a "Cancel" button (no "Download and update", no "Later"). Cancel calls
    `cancel_download`, which calls `Updater::cancel`; the state goes back to `Available` and the
    notice offers Download and update again.
  - Keep repainting while downloading (the existing `working` rule).
- `download_and_update()`: ignored unless the state is `Available`; clears `later` for that
  version, remembers the version as "the user asked" and calls `Background::download_now`. It
  also clears the manual-check status.
  `download_progress()` is `Some((received, manifest.size))` while `Downloading`.
- **The Updates window** (Help > Check for Updates) keeps its status line and Check now. Its old
  "Download" button is replaced by "Download and update", shown only while the state is
  `Available` and the notice is **not** showing (after Later), so a label is never on screen twice.
  It calls `download_and_update`.
- **Restart event:** when the state becomes `Ready` for a version the user asked for, `show`
  returns `Some(UpdateEvent::Restart)` exactly once (the app then runs `begin_restart(modified)`
  and the unsaved-changes guard as today). Until that event has been returned,
  `prompt_showing()` is false (the "Update ready" prompt is not drawn), so it does not flash.
  After it, the "Update ready" prompt (Restart and update, Later) is the way back if the guard was
  cancelled or the launch failed: `prompt_showing()` is true again, and its button emits
  `Restart` as before. The guard comes after the download, never before it.
- **Removed:** the code that called `download_now` for the `Auto` setting each frame
  (`requested_download`).
- **Failure:** after a user-asked download ends in `State::Failed(reason)`, `status_text()` is that
  `reason` unchanged (for example "download failed: ..." or the publisher message), shown in the
  app's status line as other manual messages are. `check_now` forgets the request, so a failed
  or successful check afterwards uses the usual texts ("Couldn't reach the update server.",
  "Drydock X.Y.Z is available.").
- `app.rs` already passes `UpdateEvent::Restart` to `begin_restart`; check it still holds and that
  `UpdateSetting` matches elsewhere compile after the variant is removed.

## Tests

`run-tests -p drydock-update --test update_check` and `run-tests -p drydock --test update_ui`.
The first covers: no check ever fetches the installer URL, only `download_now` does, `NotifyOnly`
behaves as `Auto`, and leftovers are deleted at thread start. The second drives the real UI with
`egui_kittest`: the notice and its buttons, Later, progress and Cancel (a fake transport that
holds a download half way), one Restart event after the download, a failed download's message,
the old `check notify` setting, and the guard tests that follow `Ready`. Do not edit the tests.
Run no GUI tests with `DRYDOCK_GUI_TESTS` set on this host; these are in-process and need none.

## Where to look

- `Updater::spawn`, `Updater::download`, `Updater::cancel`, `Updater::cleanup_downloads`, `Mode`,
  `State`, `Background::download_now` (`crates/drydock-update/src/updater.rs`)
- `UpdateSetting` (`ALL`, `parse`, `to_text`), `UpdateUi::show`, `prompt_showing`,
  `begin_restart`, `status_text`, `check_now`, and the new stubs `notice_showing`,
  `download_progress`, `download_and_update`, `cancel_download` (`crates/drydock/src/update_ui.rs`)
- `crate::dialog::dialog_window`, `crate::look::primary_button` (the ready prompt shows their use)
- `update_event` handling in the app's frame loop (`crates/drydock/src/app.rs`, search `UpdateEvent`)
- Test helpers: `rig`, `rig_with`, `harness`, `wait`, `ready`, `Fake` (`hold`, `release`,
  `fail_downloads`, `downloads`) in `tests/update_ui.rs`; `setup`, `names`, `wait_for`, `Fake`
  in `tests/update_check.rs`
