# m18-mac-release-rerun: re-running the mac job adds the .dmg to the existing draft

Today the Release workflow's `draft` job needs `mac`, adds the `.dmg` only if it is there, and
refuses a release that already exists. So when `mac` gets no GitHub runner, running it again
cannot add the image (issue #80). After this task, `draft` publishes the Windows and Linux files
as a draft without waiting for `mac`, and a small later job adds the Mac image. The first run and
a re-run take the same path.

## `.github/workflows/release.yml`

**`draft`**
- `needs: [check, windows, linux, packages, install-test]`. It must not need `mac`: GitHub's
  "Re-run failed jobs" also runs the failed job's dependents again, and `draft` would fail on the
  release that exists. Its `if:` stays as it is.
- Remove everything about the `.dmg` and macOS from its script (the image may or may not be among
  the downloaded artifacts; ignore it). Keep the `sha256sum ... > SHA256SUMS` command as it is
  and the refusal to overwrite a release.

**New job `mac-attach`** (after `draft`)
- `needs: [check, draft, mac]`, and exactly `if: needs.check.outputs.skip != 'true'` (with no
  `always()` or `!cancelled()`, so it runs only when what it needs succeeded).
- `runs-on: ubuntu-24.04`, `permissions: contents: write`. No `environment:`, no `secrets.`.
- Job env: `VERSION` (from `check`), `GH_TOKEN: ${{ github.token }}`,
  `GH_REPO: ${{ github.repository }}`.
- Steps: checkout; `download-artifact` with `name: mac` into a folder outside the checkout (e.g.
  `${{ runner.temp }}/mac`); then
  `packaging/macos/attach-dmg.sh "$VERSION" "<that folder>/drydock-$VERSION-macos-universal.dmg"`
  (the workflow's default working directory is `app`). Pin actions to the same hashes the file
  already uses.

Update the file's header comment and the comments above `mac` and `draft` to say this. A `mac`
failure still leaves the Windows and Linux files and the draft unchanged. Add no automatic retry.

## `app/packaging/macos/attach-dmg.sh VERSION DMG`

Fill in the skeleton. It runs on Ubuntu; `GH_REPO` and `GH_TOKEN` come from the environment. The
tag is `vVERSION`.

The tests' stand-in `gh` accepts only these calls (no `--repo`, no other flags):

```
gh release view TAG --json isDraft --jq .isDraft
gh release view TAG --json body --jq .body
gh release view TAG --json assets --jq '.assets[].name'
gh release download TAG --pattern NAME --dir DIR [--clobber]
gh release upload TAG FILE... --clobber
gh release edit TAG --notes TEXT          (or --notes-file FILE)
```

In order:
1. Wrong arguments, a DMG that is not a file, or one not named
   `drydock-VERSION-macos-universal.dmg`: fail, change nothing.
2. If `isDraft` is not exactly `true` (published, or no such release): fail with an error that
   says the release is not a draft. Change nothing.
3. Get the draft's `SHA256SUMS` into a temporary folder. If the draft has none, or it has no line
   for any other file, fail with an error that names `SHA256SUMS` and says to delete the draft
   release and use "Re-run all jobs". Change nothing. (A failed `--clobber` upload can remove the
   old asset; never write a list that holds only the Mac line.)
4. New list: the old lines unchanged and in order, without any line whose file name is the DMG's,
   then the DMG's `sha256sum` line (bare file name, two spaces) at the end.
5. Upload the DMG, then `SHA256SUMS`, each with `--clobber`. Stop at the first failure.
6. If the notes do not already contain
   `macOS: download drydock-VERSION-macos-universal.dmg and drag Drydock to Applications.`,
   append that sentence after a blank line, keeping the existing notes (a maintainer may have
   edited them; they can hold quotes, `$`, backticks and backslashes).

Running it again leaves one `.dmg`, one `SHA256SUMS` line and one sentence; an image left by a
half-finished run is replaced.

## `docs/releasing.md`

In "Making a release" and the "macOS" and "How they are published" parts:
- The draft holds the Windows and Linux files first and may appear while `mac` is still running or
  waiting for approval. `mac-attach` then adds the `.dmg`, its `SHA256SUMS` line and the note.
  Do not publish until the `.dmg` is on the draft.
- If `mac` got no runner (GitHub cancels it after 15 minutes) or failed for a passing reason, use
  **Re-run failed jobs** on the run. Do not use **Re-run all jobs**: `check` skips a tag that
  already has a release. `mac` needs the environment approval again. The exception is the script's
  "no SHA256SUMS" error: delete the draft first, then **Re-run all jobs**.
- A failure of `mac` leaves the Windows and Linux files and the draft as they are.
- Remove the statements that the draft waits for `mac`, goes out without the image, or that
  re-running does not add it.
- Keep what other tests pin, for example "The Windows and mac jobs wait for approval".

The signing script is a separate task; do not change it.

## Tests

`run-tests -p drydock --test mac_notarize --test mac_sign`, and `run-tests -p drydock --test it
t_linux_pkg_ci::` (also `t_mac_docs::`, `t_pkg_docs::`, `t_release_script::`) and
`run-tests -p drydock-guide`. Do not edit tests or `tests/it.rs`.

## Where to look

- `.github/workflows/release.yml`: header comment, jobs `mac` and `draft`.
- `tests/mac_notarize.rs`: `GH`, `Release`, `draft_release`, `job`, `steps`.
- `app/packaging/macos/notarize.sh` (script style); `app/packaging/sign-github-release.sh`
  (how it reads a draft with `gh`).
- `docs/releasing.md`: "Making a release", "Linux packages" > "How they are published",
  "Code signing" > "macOS".
