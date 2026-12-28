# m18-mac-icns: the Mac app icon

`Drydock.app` gets its icon: an `.icns` file rendered from the brand logo, committed like the
other icon files, and copied into the bundle by `bundle.sh` (`docs/specs/m18-mac-bundle.md`).

Not in this task: the document icon and the file type, the `.dmg`, signing, CI.

## The file: `app/crates/drydock/assets/drydock.icns`

The writer is already in `tests/app_icon.rs` (`build_icns`). Do not write another one and do not
draw or convert the file by other means. Run

    cargo test -p drydock --test it -- --ignored t_app_icon::write_icon_files

and commit `drydock.icns`. The test also rewrites `drydock-256.png` and `drydock.ico`; they
should come out unchanged, so leave them as they were.

What it holds, so you know what you are committing: PNG entries from 32 to 1024 px (32 px from
the favicon art, the rest from the app icon), the art covering 824/1024 of each image with a
transparent margin around it, as Mac icons have.

## The bundle: `app/packaging/macos/bundle.sh`

- Copy the file to `Drydock.app/Contents/Resources/drydock.icns`, byte for byte, mode 0644
  whatever the umask is. Find it from the script's own location, like `LICENSE` and `NOTICE`.
- Add `CFBundleIconFile` with the string `drydock.icns` to `Info.plist`.

The script keeps its rules (bash 3.2 and BSD tools, checks before anything is written).

## README

Add a line for `drydock.icns` to `app/crates/drydock/assets/README.md`: the Mac app icon, our own
artwork from `design/brand/logo`, placed in `Drydock.app` by `packaging/macos/bundle.sh`.

## Tests

`app/crates/drydock/tests/app_icon.rs`, plus the bundle's own tests, which must stay green:

    run-tests -p drydock --test it t_app_icon::
    run-tests -p drydock --test it t_mac_bundle::

## Where to look

- `app/packaging/macos/bundle.sh`: the script to extend.
- `app/crates/drydock/assets/README.md`: the list of asset files.
- `write_icon_files`, `build_icns`, `the_mac_bundle_holds_the_icon_and_names_it` in
  `tests/app_icon.rs`.
