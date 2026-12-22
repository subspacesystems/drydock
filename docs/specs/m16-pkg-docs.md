# m16-pkg-docs: docs for the Linux packages and updates

Milestone M16. Needs `m16-pkg-ci` (the packages and the release job exist). Closes #64 on merge.

Documentation only: no Rust or script changes. Write in our own words. Tests are in
`app/crates/drydock/tests/pkg_docs.rs` (frozen); they check that each file contains the listed
headings and phrases. Read the merged `m16-deb`, `m16-rpm` and `m16-pkg-ci` work first so the docs
state what the scripts and workflow really do (file names, versions, containers).

## What to write

### `docs/releasing.md`: new section `## Linux packages`
Place it after "Making a release". Cover:
- **What is built:** one `.deb` and one `.rpm` per release, from the release workflow's job on a clean
  Ubuntu 24.04 runner. Both start from the tree `app/packaging/linux/stage.sh` lays out;
  `build-deb.sh` and `build-rpm.sh` (same directory) make the packages. Name the real output file
  names.
- **How they are published:** uploaded to the draft release with `SHA256SUMS` (which now lists them
  too), published with the rest in step 5. They are not signed by the update key: Linux copies
  never check for updates.
- **Install tests:** the CI job that installs, runs `drydock --version` and removes each package in
  Ubuntu 24.04, Debian and Fedora containers. Say how to run the build scripts by hand.
- **Not offered:** Flatpak, Snap, AppImage and a hosted apt or dnf repository.
- Update the bullet list in "Making a release" step 3 so it names the packages, and keep the
  `drydock-X.Y.Z-linux-x86_64.tar.gz` bullet only if the workflow still makes it.

### `app/packaging/INSTALL.md`: new section `## Linux`
Keep every existing Windows section. Add (after "Check the download" is fine; name the Windows
sections' scope if needed):
- Ubuntu 24.04 and newer, Debian: `sudo apt install ./drydock_<version>_amd64.deb` (use the real
  file name pattern; the test needs the text `apt install ./drydock_`).
- Fedora, openSUSE: `sudo dnf install ./drydock-<version>….rpm`, and
  `sudo zypper install ./drydock-<version>….rpm`.
- Checking the download: `sha256sum -c` against `SHA256SUMS`.
- Removal: `sudo apt remove drydock`, `sudo dnf remove drydock`, `sudo zypper remove drydock`.
- Where files go: `/usr/bin/drydock`, the desktop entry under `/usr/share/applications`, icons
  under `/usr/share/icons/hicolor`, the guide and licences under `/usr/share/doc/drydock`.
- Updates: install a newer package the same way; the in-app updater is Windows-only. Your models
  and settings (under your home folder) stay.

### `docs/guide/linux.md`
Keep the title, the `## Where the files go` and `## Removing them` headings and the words
`.desktop`, `XDG_DATA_HOME`, `hicolor` (the page test `text_more.rs` pins them). Restructure:
- Intro: Drydock comes as a `.deb` and an `.rpm`; you can also run it from an unpacked folder.
  Remove "There is no installer".
- `## Installing`: the apt, dnf and zypper commands as above; menu entry and icon appear after
  install; Help > User Guide opens the guide from `/usr/share/doc/drydock`.
- `## Updating`: reinstall a newer package with the package manager; the in-app updater is
  Windows-only (link `updates.md`). Say Flatpak, Snap, AppImage and a hosted repository are not
  offered (use these exact words: Flatpak, Snap, AppImage).
- `## Where the files go`: keep the existing user-folder text, but say it applies when you run from
  an unpacked folder; a packaged install does not write per-user entries, because the package owns
  the menu entry.
- `## Removing them`: keep; add a short `## Removing Drydock` before it for the package manager
  commands (the test needs `## Removing` as a prefix, satisfied by either).
Use "package manager" literally. Keep sentences short.

### Other guide pages
- `docs/guide/updates.md`: replace "The Linux build does not update itself, so none of this appears
  there." with a sentence saying updates on Linux come from the package manager (see
  [Drydock on Linux](linux.md)); this page's window is Windows-only.
- `docs/guide/welcome.md`: change the Linux line so it says it covers installing and updating the
  Linux packages as well as the desktop entry and icons. Keep the `(linux.md)` link.
- The page already is in `SUMMARY.md`; add no new page. Keep all links valid (a test resolves pages
  and links) and add no images unless the file exists.

## Check
`run-tests -p drydock --test pkg_docs`, then the guide tests (`-p drydock-guide`, and
`-p drydock --test guide_coverage`): the guide's wording test may reject some words; fix the text,
not the test.

## Where to look
- `app/packaging/linux/stage.sh` (tree layout, usage text), `app/packaging/linux/build-deb.sh`,
  `build-rpm.sh`, `.github/workflows/release.yml`, `.github/workflows/ci.yml` (what CI really does)
- `docs/guide/SUMMARY.md`, `docs/guide/linux.md`, `docs/guide/updates.md`, `docs/guide/welcome.md`
- `app/crates/drydock-guide/tests/text_more.rs` (the `linux.md` row), `wording.rs`
- `app/crates/drydock/tests/pkg_docs.rs` (the phrases required)
