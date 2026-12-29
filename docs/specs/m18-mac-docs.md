# m18-mac-docs: the docs cover the Mac installer, opening files and updates

Documentation only; no code changes. macOS releases now have a signed, notarized universal
`.dmg`, `.drydock` files open from the Finder, and the program updates itself (the merged
m18-mac-ci-open, m18-mac-update and m18-mac-update-manifest tasks). Write what the code does:
read it where unsure, and take the window's messages word for word from `update_mac::message`.
The repository is public. Do not say that anything was tried or checked on a particular Mac.

## New guide page `docs/guide/mac.md`, "Drydock on a Mac"

Add it to `SUMMARY.md` **after** `linux.md`, and link it from `welcome.md` and the README's page
list. At least 250 words in plain language, level-2 headings in this order, none shorter than a
few sentences:

- **Installing**: download `drydock-X.Y.Z-macos-universal.dmg` (one file for Apple silicon and
  Intel; macOS 11 or newer) from the releases page, open it, drag Drydock to Applications, and
  start it from there. Help > User Guide opens this guide.
- **Opening files from the Finder**: double-click a `.drydock` file, choose Open With, or drop it
  on the Dock icon, with Drydock closed or already running. Only `.drydock` is registered (import
  other formats from inside the program). There is one window, so of several files opened at once
  only the first opens. A model with unsaved changes gets the same question as File > Open.
- **Updating**: Help > Check for Updates, link [Updates](updates.md). When it cannot install,
  the window says why: run from the `.dmg` or another read-only place ("Drydock can't update
  itself here. Drag it to the Applications folder and open it from there."), or no write access
  ("You don't have permission to change ..."): download the new version and install it by hand.
- **Your files**: settings in `~/Library/Application Support/Drydock`, cache in
  `~/Library/Caches/Drydock`; models stay where you saved them.
- **Removing Drydock**: drag Drydock from Applications to the Trash. Settings and models stay;
  delete the two folders above to remove settings and cache too.

Shortcuts on a Mac are already on `shortcuts.md` ("On a Mac"); link it rather than repeat it.
Guide wording rules (`drydock-guide/tests/wording.rs`) apply: among others the page must not
contain "print" (also inside a longer word).

## `docs/guide/updates.md`, `docs/guide/linux.md`

- Updates starts with what works where: "On Windows and macOS, Drydock can look for a newer
  version and install it for you." Linux uses the package manager. Remove "Windows-only".
- The download, Later, Cancel and unsaved-changes text applies to both. Say what differs on a
  Mac: the download is a `.dmg`; after the question a small window "Installing Drydock X.Y.Z..."
  shows, Drydock replaces itself, quits and opens again. It checks the signed update information,
  the download's hash, and that the new program is signed by the same Apple developer as the
  installed one; on any failure the old version stays. Give the two "cannot install" messages
  above and link `mac.md`. The location and write-access messages replace the "Download and
  update" button. A release without a `.dmg` offers Mac copies nothing.
- "Windows warnings" stays about Windows.
- `linux.md`: the in-app updater is for Windows and Mac (not "Windows-only"). Keep the headings
  and words `pkg_docs.rs` and `text_more.rs` pin.

## `app/packaging/INSTALL.md`

Add a `## macOS` section: install as above, check the download with
`shasum -a 256 drydock-<version>-macos-universal.dmg` against `SHA256SUMS`, settings folder,
updating (Help > Check for Updates, and by hand when it cannot), removal. Fix the sentences that
now are wrong: "The other sections in this file describe the Windows installer." and "The in-app
updater is Windows-only." Make clear that the later signature, SmartScreen, Updates and Your
files sections are about Windows where they are (or add the Mac to them). Keep the headings the
existing tests require.

## `README.md`

- The intro says "Windows, macOS and Linux".
- The Updates bullet says the program checks and installs "on Windows and macOS".
- `### macOS` under `## Install`: keep "When the release has one", the file name and dragging to
  Applications; add macOS 11 or newer, double-click a `.drydock` file to open it,
  `shasum -a 256` to check the download, and how to remove it. It stays inside `## Install`.

## `docs/releasing.md`

- "Update signing key": Mac builds check
  `https://github.com/subspacesystems/drydock/releases/latest/download/manifest-mac`, signed by
  `manifest-mac.sig` with the same key. The mac job gets `DRYDOCK_UPDATE_URL` and
  `DRYDOCK_UPDATE_KEY` (the repository variable) built in; Mac updates also require the same Apple
  team, so there is no `DRYDOCK_UPDATE_SIGNER` for it.
- "Making a release": both builds that sign wait for approval; write "The Windows and mac jobs
  wait for approval". `sign-github-release.sh` also checks the `.dmg` against `SHA256SUMS`, signs
  and uploads `manifest-mac` and `manifest-mac.sig` and checks that URL; with no `.dmg` in the
  release it says so and Mac copies get no update from it. Describe what the script on `main`
  does, read it.

## Tests

`run-tests -p drydock --test it t_mac_docs::` and `run-tests -p drydock-guide`. Also keep green:
`t_pkg_docs::`, `t_release_script::`, `t_mac_notarize::`, `t_guide_coverage::`, `t_guide_dev::`.
Do not edit tests or `tests/it.rs`.

## Where to look

- `docs/guide/SUMMARY.md`, `welcome.md`, `updates.md`, `linux.md`, `shortcuts.md`.
- `message`, `SystemBundle` (`app/crates/drydock/src/update_mac.rs`); `UpdateUi::show`.
- `check_location`, `install_image` (`app/crates/drydock-update/src/macinstall.rs`).
- `OpenFiles::add` (`app/crates/drydock/src/open_files.rs`).
- `app/packaging/sign-github-release.sh`; the `mac` job in `.github/workflows/release.yml`.
- `tests/mac_docs.rs`; `PAGES` in `drydock-guide/tests/text_more.rs`.
