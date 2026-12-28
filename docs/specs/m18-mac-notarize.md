# m18-mac-notarize: notarize the .dmg and add it to the draft release

The Release workflow's `mac` job (m18-mac-sign) signs the universal `.dmg`. It now also has Apple
notarize it, staples the ticket to the image and checks it with Gatekeeper's assessment. The draft
release then carries the image and lists it in `SHA256SUMS`. A Mac failure still leaves the
Windows and Linux files to go out.

Out of scope: update manifests, the updater, `macos.yml`, a ticket stapled to the `.app` inside
the image (Gatekeeper looks its ticket up online).

## `app/packaging/macos/notarize.sh DMG`

A skeleton is there. Keep its first lines and `set -euo pipefail`; no `set -x`.

- `-h` / `--help`: a text containing `Usage: notarize.sh`, exit 0.
- Exit 2 unless there is exactly one non-empty argument ending in `.dmg`.
- Exit 1, before any tool runs, when `APPLE_API_KEY_P8`, `APPLE_API_KEY_ID` or
  `APPLE_API_ISSUER_ID` is unset or empty (name it on stderr), or the file does not exist.
- `APPLE_API_KEY_P8` is the contents of the `.p8` key file. Write it (plus a newline) to a file of
  mode 0600 in a private `mktemp -d` folder under `${TMPDIR:-/tmp}`, then `unset` it. A trap
  removes the folder on every exit. The key never appears in arguments or output.
- `xcrun notarytool submit DMG --key FILE --key-id ID --issuer ISSUER --wait --timeout 45m
  --output-format json`. Print what it answers. The answer is one line of JSON with `"id"` and
  `"status"`; read them with `sed` (no `jq`). `notarytool` can exit 0 for a rejected submission.
- Unless it exited 0 **and** the status is `Accepted`: when there is an id, print
  `xcrun notarytool log ID --key FILE --key-id ID --issuer ISSUER` (its failure changes nothing),
  then exit 1.
- `xcrun stapler staple DMG`, then `xcrun stapler validate DMG`.
- `spctl --assess --type open --context context:primary-signature --verbose=4 DMG`. It writes to
  stderr: print it, and fail unless it exited 0 and has the line `source=Notarized Developer ID`.

## `.github/workflows/release.yml`

`mac` job: a new step "Notarize the dmg" after "Check the dmg" and before the upload, the only one
that gets the three `APPLE_API_*` values (`env:` from the secrets of the same names). It runs, with
`set -o pipefail`:

```
packaging/macos/notarize.sh "$RUNNER_TEMP/dmg/"*.dmg 2>&1 | tee -a "$RUNNER_TEMP/dmg.log"
```

So the artifact `mac` exists only for a notarized image.

`draft` job:

- `needs: [check, windows, linux, packages, install-test, mac]`
- exactly this, on one line:
  `if: ${{ !cancelled() && needs.check.result == 'success' && needs.windows.result == 'success' && needs.linux.result == 'success' && needs.packages.result == 'success' && needs.install-test.result == 'success' }}`
- In the "Draft release" step: keep the existing `sha256sum ... > SHA256SUMS` line as it is. When
  `drydock-$VERSION-macos-universal.dmg` is among the downloaded files, append its hash
  (`>> SHA256SUMS`), pass it to `gh release create` and add a sentence to `--notes` that names it.
  Without it the step publishes what it does today, with no empty argument.

Update the comments on top of the file, above `mac` and in `draft` that say the image is not part
of the release, and remove the `TODO`. Do not write `secrets.` in a comment (a test counts them).
The `mac` job keeps `timeout-minutes: 90`.

## Docs

- `docs/releasing.md`, `### macOS`: the image is now notarized, stapled and on the draft release;
  name the three `APPLE_API_*` secrets; on rejection the notary log is in the job's output; the
  draft waits for the `mac` job but goes out without the image if it fails (re-running jobs after
  the draft exists does not add it). Remove the `TODO`. Also update "Making a release" (the draft's
  files) and "How they are published".
- `README.md`, `## Install`: a short `### macOS` part: download
  `drydock-X.Y.Z-macos-universal.dmg` (Apple silicon and Intel), open it, drag Drydock to
  Applications. Say "when the release has one".

## Tests

`app/crates/drydock/tests/mac_notarize.rs` (new), with `mac_sign.rs` and
`drydock-guide/tests/readme.rs` updated. Run `run-tests -p drydock --test it t_mac_` and
`run-tests -p drydock-guide --test readme`. Do not edit the tests or `tests/it.rs`. The real tools
first run on a tagged draft release.

## Where to look

- `app/packaging/macos/signed-dmg.sh`: argument checks, `cleanup` (the style to follow).
- `.github/workflows/release.yml`: jobs `mac` and `draft`.
- `mac_notarize.rs`: `Rig`, `XCRUN`, `SPCTL`, `draft_script`, `draft_release`.
- `docs/releasing.md`: "Making a release", "How they are published", "Code signing" > "macOS".
- `README.md`: `## Install`.
