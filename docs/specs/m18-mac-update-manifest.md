# m18-mac-update-manifest: sign and publish the Mac update manifest

The draft release can carry a universal `.dmg`, `drydock-X.Y.Z-macos-universal.dmg`
(m18-mac-notarize). Sign a second update manifest for it, in its own two files, so Macs can check
for updates later. The Windows manifest keeps its names, its format and its bytes, and installed
Windows copies are unaffected. A release without a `.dmg` (the Mac job failed) is signed and
published as before.

Out of scope: the updater (`drydock-update`, the app), the Release workflow, the Gitea scripts
(`release.sh`, `publish.sh`), the docs (m18-mac-docs).

## `drydock-release sign --mac`

```
drydock-release sign [--mac] --key-env NAME --version X.Y.Z --notes-url U --installer-url U INSTALLER OUT_DIR
```

- `--mac` takes no value and goes anywhere among the options (before `INSTALLER`). Given twice, it
  is a usage error. The usage text names it.
- With it, the two files are `manifest-mac` and `manifest-mac.sig` (public constants
  `MAC_MANIFEST_FILE` and `MAC_SIGNATURE_FILE`). The printed line names `manifest-mac`.
- The manifest format and the signature are exactly those of the Windows manifest.
- Signing one pair never changes or removes the other pair in the same `OUT_DIR`, also when
  writing fails.
- Without `--mac` nothing changes.

The name of the signature must stay the manifest's name plus `.sig`: the updater builds the
signature's URL that way.

## `app/packaging/sign-github-release.sh`

- The release has a Mac image when `drydock-$version-macos-universal.dmg` is among its assets
  **or** is named in its `SHA256SUMS`. List the assets with
  `gh release view "$tag" --repo "$repo" --json assets --jq '.assets[].name'`.
- With a Mac image: download it too, check it against its `SHA256SUMS` line, and sign it with
  `--mac`, the same key, version and notes URL, and
  `--installer-url "$base/download/$tag/<dmg name>"`. Print both manifests. A missing asset, a
  missing line, a wrong checksum or a failed signing ends the script with an error.
- Every download, check and signing happens before the first upload, so a failure leaves the draft
  as it was.
- Upload the pair or both pairs, then publish. Afterwards check that
  `$base/latest/download/manifest` serves the new `manifest` and, with a Mac image,
  `$base/latest/download/manifest-mac` the new `manifest-mac`. An error names the URL that does not.
- Without a Mac image: say so in one line that contains `no .dmg` (Mac copies get no update from
  this release), and do the rest as today.
- `--dry-run` signs and prints what there is, and uploads and publishes nothing.
- Update the usage text and the comment at the top.
- The script also runs on a Mac: bash 3.2 (no `mapfile`; `"${array[@]}"` of an empty array fails
  under `set -u`), BSD tools, the existing `sha256` function.

## Tests

`app/crates/drydock-release/tests/mac_manifest.rs` and
`app/crates/drydock/tests/sign_release_script.rs` (stub `gh`, `cargo`, `curl`, `sleep` on `PATH`,
so the script must call them by bare name). Run `run-tests -p drydock-release` and
`run-tests -p drydock --test it t_sign_release_script::`; `t_mac_scripts::` must stay green. Do not
edit the tests or `tests/it.rs`.

## Where to look

- `app/crates/drydock-release/src/lib.rs`: `SignArgs`, `sign`, `run`, `parse_sign`, `usage`,
  `write_pair`, `MANIFEST_FILE`, `SIGNATURE_FILE`.
- `app/packaging/sign-github-release.sh`: the whole script (short).
- `sign_release_script.rs`: `Rig`, `GH_STUB`, `CARGO_STUB`, `CURL_STUB`.
