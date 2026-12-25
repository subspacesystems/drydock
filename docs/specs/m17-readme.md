# m17-readme: bring the README up to date and keep it that way

`README.md` has fallen behind the program. Rewrite it so a newcomer learns what Drydock does and
how to install it. Documentation only: change no code, and no behaviour.

The tests are `app/crates/drydock-guide/tests/readme.rs`. Two fail on the old README
(guide links, Install section); the other two (links resolve, the release workflow's file list)
already pass and must keep passing.

## Rules for the text

- The README is public. Plain words of your own, nothing private, and name no other modeling
  product. The publisher and copyright holder is Subspace Systems.
- Claim only what this file or a page under `docs/guide/` says. Don't promise a macOS download:
  releases are for Windows and Linux only.
- The README is also copied into the Linux packages. That needs no change here.

## Sections, in this order

Intro and first screenshot, `## What it does`, `## User guide`, `## Status`, `## Install`,
`## Build from source`, then `## How it was built`, `## Maintenance` and `## License` unchanged.
Keep both screenshots and the link to the example model. `## Install` replaces `## Download`
(the heading must be exactly `Install`).

## What it does

Keep it a short bulleted list, one bold label per bullet. Cover:

- **Drawing:** lines, rectangles, circles, arcs (center and three-point), snapping, typed
  dimensions, axis and plane locks.
- **Modeling:** Extrude, Offset, Follow Me, Move and copy, Rotate, Scale, Flip. Call the tool
  Extrude only; don't write "push/pull".
- **Organizing:** groups, reusable components, tags.
- **Measuring:** Tape Measure and guides, units and precision.
- **Woodworking and building:** a stock list of boards and sheets, Board and Panel tools, miter
  and bevel cuts, and a cut list (parts and materials, sheets and board feet, CSV export).
- **Library:** an online library of components, materials and stock, run by the publisher,
  opened with File > Library or `Ctrl+Shift+L`. Items are copied into the model, and items seen
  before stay usable offline. Don't mention running your own server.
- **Materials:** colors and textures painted onto faces, with texture positioning.
- **Views:** standard views, perspective or parallel, sun and shadows by place, date and time.
- **3D printing:** solid check and repair, print setup, overhang display, fit check, grow or
  shrink by a clearance, raised or cut-in 3D text, STL and 3MF export.
- **Files:** the `.drydock` format (link `docs/format.md`); opens and imports COLLADA (DAE), STL
  and 3MF.
- **Updates:** on Windows the program checks for new releases (this can be turned off) and
  installs one when you press Download and update. On Linux, install the newer package.

## User guide

Say that the guide ships with the program (Help > User Guide, F1), then link **every** page listed
in `docs/guide/SUMMARY.md`, including Welcome, as `docs/guide/<page>.md`, under the titles used
there. A compact list is fine.

## Install

Link <https://github.com/subspacesystems/drydock/releases/latest>, then give each system its own
`###` heading with copyable commands. `X.Y.Z` stands for the version.

- **Windows:** download and run `drydock-X.Y.Z-setup.exe`. Running a newer installer upgrades in
  place. Remove it in Settings > Apps, "Subspace Drydock". It is signed by Subspace Systems LLC.
  Windows SmartScreen may still warn for a while: More info, check the publisher is Subspace
  Systems LLC, Run anyway. Check the download with
  `Get-FileHash .\drydock-X.Y.Z-setup.exe -Algorithm SHA256` and compare with `SHA256SUMS`.
- **Ubuntu 24.04 or newer, Debian:** `sudo apt install ./drydock_X.Y.Z_amd64.deb`; remove with
  `sudo apt remove drydock`.
- **Fedora:** `sudo dnf install ./drydock-X.Y.Z-1.x86_64.rpm`; remove with
  `sudo dnf remove drydock`.
- **openSUSE:** `sudo zypper install ./drydock-X.Y.Z-1.x86_64.rpm`; remove with
  `sudo zypper remove drydock`.
- **Other Linux (x86-64):** unpack `drydock-X.Y.Z-linux-x86_64.tar.gz` and run `./drydock` from
  the unpacked folder. To remove it, delete the folder; `docs/guide/linux.md` explains the menu
  entry and icons it creates.
- **Checking a Linux download:** with `SHA256SUMS` in the same folder,
  `sha256sum -c --ignore-missing SHA256SUMS` must report `OK` for your file.
- **Upgrading on Linux:** install the newer package the same way. Models and settings are kept.
- Link `app/packaging/INSTALL.md` for more detail.

## Build from source

Keep it as it is (the package list and `cargo run --release -p drydock` are correct).

## Where to look

- `README.md`: the file to rewrite.
- `docs/guide/SUMMARY.md`: the page list and titles.
- `app/crates/drydock-guide/tests/readme.rs`: what is checked (run with
  `cargo test -p drydock-guide --test readme`).
