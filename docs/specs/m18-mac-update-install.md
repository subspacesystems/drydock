# m18-mac-update-install: check a downloaded `.dmg` and replace `Drydock.app`

`drydock-update` learns to install a Mac update: given the downloaded `.dmg` and its verified
manifest, it replaces the `Drydock.app` the program runs from. Any failure leaves the old app in
place and working, and says why with an `InstallError` the UI can explain.

Out of scope (m18-mac-update): downloading, `updater.rs`, the UI and its texts, restarting.

All of it goes in `src/macinstall.rs` (a skeleton exists: types, trait and doc comments are final;
fill in the bodies). It is built on every Unix and has no macOS-only code: what needs a Mac goes
through the `MacTools` trait, which the tests replace. No new dependencies, no `unsafe`, no
`unwrap`/`expect` outside tests.

## `check_location(tools, exe)`

1. Resolve links in `exe` (`fs::canonicalize`; failure: `Io`).
2. It must be `<folder>/<name>.app/Contents/MacOS/<program>`, else `NotInBundle`. Any `<name>`.
3. A path component `AppTranslocation`: `ReadOnlyLocation`.
4. Create a work folder in `<folder>` with `tools.create_dir`, and remove it again. Its name is
   `.drydock-update-<process id>-<number>`; when the name exists already, take the next number.
   Never delete one that was there before: it may hold somebody's only copy of the app.
   Errors: `ReadOnlyFilesystem` is `ReadOnlyLocation`, `PermissionDenied` is
   `NoWriteAccess(<folder>)`, anything else `Io(kind)`.

It returns the `.app` path and calls no other tool.

## `install_image(tools, image, manifest, exe)`

In this order:

1. `check_location`.
2. Check the image's size and SHA-256 against the manifest (`BadDownload`), although the download
   was checked before: the file may have been lying there for days.
3. `tools.team_id` of the installed app. None: `TeamMismatch { installed: None, new: None }`.
4. Create a work folder beside the app, as above. It is removed on every way out, except after
   `RestoreFailed`. A failure to remove it is not an error.
5. Create an empty folder (mode 0700, a new unique name) in `std::env::temp_dir()` and `attach` the
   image there. Failure: `Mount(message)`.
6. `Drydock.app` at the top of the image must be a real folder, not a link: else `NoAppInImage`.
7. Copy it into the work folder, under the installed app's file name (see below).
8. Detach, **also when 6 or 7 failed**: `detach(.., false)`, and if that fails `detach(.., true)`.
   Then remove the mount point with `fs::remove_dir`, never recursively, since the image may still
   be mounted. Failures in this step are ignored.
9. `tools.team_id` of the copy must equal the installed app's, else `TeamMismatch` with both.
10. `tools.verify_signature(copy, team)`, else `BadSignature(message)`. The copy is checked, not
    the app in the image, so that what was checked is what gets installed.
11. Replace, with `tools.rename` for every move: the installed app into the work folder (a
    different name from the copy's place), then the copy to the installed app's path.
    - First move fails: nothing has changed. `PermissionDenied` is `NoWriteAccess(<folder>)`, other
      errors map as in `check_location`.
    - Second move fails: move the old app back, then the same mapping for the second move's error.
    - Moving it back fails too: `RestoreFailed { kept }` with the old app's path in the work
      folder, and the work folder stays.

Returns the installed app's path. File errors in steps 4 to 7 that have no variant of their own
are `Io(kind)`.

### Copying

Never follow a link out of the image.

- Folder: create it, copy its entries, then give it the original's permission bits (`& 0o777`)
  plus `0o700`, so that it can be deleted later.
- File: `fs::copy` (it keeps the mode, and extended attributes on macOS).
- Link: recreated with the same target, if the target is relative and the link resolves
  (`fs::canonicalize` of the link itself, not a computation on the text) to something inside the
  app. Absolute, dangling and escaping links: `UnsafeEntry(path relative to the app)`.
- Anything else (socket, device, pipe): `UnsafeEntry`. Look at `symlink_metadata` before opening
  anything: opening a pipe would hang.

## `MacSystemTools`

Runs the two programs directly (no shell), standard input null, output captured. A failure's
message is the program's trimmed stderr; when that is empty, or the program did not start, a text
naming the program and the reason.

- attach: `hdiutil attach -readonly -nobrowse -noautoopen -mountpoint <mount point> <image>`
- detach: `hdiutil detach <mount point>`, with `-force` added at the end when forced
- team: `codesign --display --verbose=4 <app>`; it prints to **stderr**. `parse_team_id` of that;
  None when the program failed.
- verify: `codesign --verify --deep --strict -R <requirement> <app>`, where the requirement is
  one argument: `=anchor apple generic and certificate leaf[subject.OU] = "<team>"`. It ties the
  team to a certificate Apple issued; the team text alone could be forged.

## Tests

`tests/mac_install.rs`: `run-tests -p drydock-update --test mac_install`. Do not edit it. The other
tests of the crate and `cargo clippy -p drydock-update --all-targets -- -D warnings` stay clean.
Real `hdiutil` and `codesign` first run in a manual check on a Mac, after m18-mac-update.

## Where to look

- `src/macinstall.rs`: the skeleton; `InstallError`, `MacTools`, `MacSystemTools`.
- `src/verify.rs`: `verify_file_sha256`, `FileCheckError`. `src/manifest.rs`: `Manifest`.
- `tests/mac_install.rs`: `Fake` (the tools' stand-in), `Rig`, `stub_tools`.
- For the clean-ups, small structs with `Drop` (like `Background` in `src/updater.rs`) cover every
  early return; drop the mounted image before step 9.
