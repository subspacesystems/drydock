# m18-mac-file-type: the Mac bundle declares the `.drydock` file type

macOS learns which files a program opens from `Info.plist` in its bundle. `app/packaging/macos/bundle.sh`
writes that file; add the declaration of the Drydock model type, so Finder shows `.drydock` files as
"Drydock model", with a document icon, and opens them with Drydock by default.

Only `bundle.sh` changes. Opening the file inside the program is `m18-mac-open-files`, not this task.

## What the plist gains

Both keys go in the top `dict`. Everything already there stays as it is. No `dict` has a key twice.

`UTExportedTypeDeclarations`: an array with exactly one `dict`:

| Key | Value |
| --- | --- |
| `UTTypeIdentifier` | `com.subspacesystems.Drydock.model` (the app's `APP_ID` plus `.model`) |
| `UTTypeDescription` | `Drydock model` (as in the Windows installer) |
| `UTTypeConformsTo` | array of one string: `public.data` |
| `UTTypeIconFile` | `drydock.icns` |
| `UTTypeTagSpecification` | `dict` with the single key `public.filename-extension`: array of one string, `drydock` (no dot) |

`CFBundleDocumentTypes`: an array with exactly one `dict`:

| Key | Value |
| --- | --- |
| `CFBundleTypeName` | `Drydock model` |
| `CFBundleTypeRole` | `Editor` |
| `LSHandlerRank` | `Owner` (the default program for the type) |
| `LSItemContentTypes` | array of one string: the identifier above |
| `CFBundleTypeIconFile` | `drydock.icns` |

- **Only `.drydock`:** no other document or type declaration (no STL, 3MF, DAE and so on), and no imported
  types.
- **Icon:** the document icon is the program's `drydock.icns`, which the script already copies into
  `Contents/Resources`. No new artwork.
- **Keep:** `CFBundleShortVersionString` and its value stay on consecutive lines (`dmg.sh` reads them so),
  and the script stays safe for bash 3.2 and BSD tools.

## Tests

`app/crates/drydock/tests/mac_file_type.rs` (in `tests/it.rs`); `mac_bundle.rs` and the dmg tests keep
passing. Run: `run-tests -p drydock --test it t_mac_`.

## Where to look

- `app/packaging/macos/bundle.sh`: the `Info.plist` here-document.
- `drydock::window_icon::APP_ID` (`show APP_ID`).
- Test helpers in `mac_file_type.rs`: `bundle`, `plist`, `Value`.
