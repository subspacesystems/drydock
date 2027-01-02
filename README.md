# Drydock

Subspace Drydock is a free desktop 3D modeler for buildings, rooms, furniture, products and
anything else you can draw. You sketch flat shapes and extrude them into solids, much like drawing
on paper with depth, and it is especially good at preparing models for 3D printing. It runs on
Windows, macOS and Linux and is written in Rust.

![A garden workshop with a raised 3D text sign, a workbench built from stock boards, fence posts and trees, with shadows; the Materials and Tags panels are open](docs/images/drydock-house.png)

The model in the screenshots is [docs/examples/house.drydock](docs/examples/house.drydock); open it with File > Open.

On a Mac, the menus are in the menu bar at the top of the screen, not in the window, and Exit and About are in the Drydock menu.

## What it does

- **Drawing:** lines, rectangles, circles and arcs (center and three-point), snapping to
  intersections, parallel and perpendicular, and in line with another point, typed dimensions,
  and locks to an axis or a plane.
- **Modeling:** Extrude, Offset, Follow Me, Move and copy, Rotate, Scale and Flip.
- **Organizing:** groups, reusable components and tags.
- **Measuring:** the Tape Measure tool with guides, and units and precision.
- **Woodworking and building:** the **Make** menu holds the stock list, cut list and 3D printing
  commands; boards and sheets, Board and Panel tools, trim stock that draws with its
  cross-section, miter and bevel cuts, boards and panels resized by dragging their ends with the
  Scale tool, several parts resized at once from ends that line up, and a cut list of parts and
  materials, counted in sheets and board feet, with CSV export and a cut layout window that packs
  the parts onto boards and sheets, and makes the cut layout printable.
- **Library:** an online library of components, materials and stock, run by Subspace Systems,
  opened with File > Library, `Ctrl+Shift+L`, or the Browse the Library... button in the Materials,
  Components and Stock windows. Drydock checks each item's signature before adding
  it. Items are copied into your model, and items you have seen before stay usable offline.
- **Materials:** colors and textures painted onto faces, with texture positioning.
- **Views:** standard views, perspective or parallel projection, and sun and shadows by place,
  date and time. New models start with shadows on.
- **3D printing:** check and repair that a model is a printable solid, print setup, overhang
  display, fit check, grow or shrink by a clearance, raised or cut-in 3D text, and STL and 3MF
  export.
- **Files:** its own `.drydock` format ([docs/format.md](docs/format.md)); opens and imports
  COLLADA (DAE), STL and 3MF.
- **Updates:** on Windows and macOS the program checks for new releases (this can be turned off) and
  installs one when you press Download and update; on Linux, install the newer package.

![The cut list of the selected workbench: its parts with stock, sizes and miter cuts, and the board feet and sheets to buy](docs/images/drydock-cut-list.png)

## User guide

The user guide ships with the program: open it with Help > User Guide or press F1. Its pages are:

- [Welcome](docs/guide/welcome.md)
- [The Drydock window](docs/guide/window.md)
- [Moving around](docs/guide/navigation.md)
- [Selecting](docs/guide/selecting.md)
- [Drawing](docs/guide/drawing.md)
- [Extrude](docs/guide/extrude.md)
- [Moving, rotating and scaling](docs/guide/modify.md)
- [Measuring and units](docs/guide/measuring.md)
- [Groups and components](docs/guide/groups.md)
- [Cut List](docs/guide/cut-list.md)
- [Stock](docs/guide/stock.md)
- [Library](docs/guide/library.md)
- [Materials and painting](docs/guide/materials.md)
- [Files, import and export](docs/guide/files.md)
- [3D printing](docs/guide/printing.md)
- [Keyboard shortcuts](docs/guide/shortcuts.md)
- [Updates](docs/guide/updates.md)
- [Drydock on Linux](docs/guide/linux.md)
- [Drydock on a Mac](docs/guide/mac.md)

## Status

Drydock is beta software. The features above work and are tested, but expect rough edges, and keep
copies of models you care about. Bug reports are welcome (see [CONTRIBUTING.md](CONTRIBUTING.md)).

## Install

Get the latest version from the
[releases page](https://github.com/subspacesystems/drydock/releases/latest). In the commands
below, `X.Y.Z` stands for the version number.

### Windows

Download and run `drydock-X.Y.Z-setup.exe`. Running a newer installer upgrades in place. To remove
Drydock, open Settings > Apps and remove "Subspace Drydock". The installer is signed by Subspace
Systems LLC. Windows SmartScreen may still warn for a while: choose More info, check that the
publisher is Subspace Systems LLC, then choose Run anyway.

To check your download, run:

```powershell
Get-FileHash .\drydock-X.Y.Z-setup.exe -Algorithm SHA256
```

and compare the result with `SHA256SUMS` in the release.

### macOS

When the release has one, download `drydock-X.Y.Z-macos-universal.dmg` (Apple silicon and Intel),
open it and drag Drydock to Applications. It needs macOS 11 or newer. To open a model from the
Finder, double-click a `.drydock` file. To check the download, with `SHA256SUMS` in the same
folder, run `shasum -a 256 drydock-X.Y.Z-macos-universal.dmg` and compare the result with the
recorded hash. To remove Drydock, drag it from Applications to the Trash; your models and settings
stay.

### Ubuntu 24.04 or newer, Debian

```sh
sudo apt install ./drydock_X.Y.Z_amd64.deb
```

To remove Drydock: `sudo apt remove drydock`.

### Fedora

```sh
sudo dnf install ./drydock-X.Y.Z-1.x86_64.rpm
```

To remove Drydock: `sudo dnf remove drydock`.

### openSUSE

```sh
sudo zypper install ./drydock-X.Y.Z-1.x86_64.rpm
```

To remove Drydock: `sudo zypper remove drydock`.

### Other Linux (x86-64)

Unpack `drydock-X.Y.Z-linux-x86_64.tar.gz` and run `./drydock` from the unpacked folder. To remove
Drydock, delete the folder; [docs/guide/linux.md](docs/guide/linux.md) explains the menu entry and
icons it creates.

- **Checking a Linux download:** with `SHA256SUMS` in the same folder,
  `sha256sum -c --ignore-missing SHA256SUMS` must report `OK` for your file.
- **Upgrading on Linux:** install the newer package the same way. Models and settings are kept.

For more detail, see [app/packaging/INSTALL.md](app/packaging/INSTALL.md).

## Build from source

You need the Rust toolchain (rustup installs the version pinned in `app/rust-toolchain.toml`) and,
on Linux, the development packages for X11, Wayland and fonts. On Debian or Ubuntu:

```sh
sudo apt install build-essential pkg-config cmake libssl-dev libx11-dev libxcursor-dev \
  libxrandr-dev libxi-dev libxkbcommon-dev libwayland-dev libfontconfig-dev libudev-dev
```

Then:

```sh
cd app
cargo run --release -p drydock
```

Drydock draws with wgpu, so it needs a working Vulkan or DirectX 12 driver. On Linux,
[docs/guide/linux.md](docs/guide/linux.md) explains the desktop entry and icons it creates.

## How it was built

Drydock was built mostly by AI agents: an orchestrating agent wrote specifications and acceptance
tests, and worker agents implemented them, with every change checked by formatting, lint, tests, a
license gate and a snippet scan before it merged. A person at Subspace Systems set the direction,
tried each milestone in the real program and accepted it. The commit history shows the whole
process.

Drydock is written from scratch and contains no code or artwork from other 3D modelers.

## Maintenance

I review issues and PRs and release updates; response times vary. If Drydock is useful to you,
you can support its development through [GitHub Sponsors](https://github.com/sponsors/subspacesystems).

## License

Drydock is free software: you can redistribute it and/or modify it under the terms of the GNU
General Public License, version 3 or (at your option) any later version. See [LICENSE](LICENSE).
Third-party material is listed in [app/NOTICE](app/NOTICE).

Contributions need a signed [Contributor License Agreement](CLA.md); see
[CONTRIBUTING.md](CONTRIBUTING.md). Security problems: [SECURITY.md](SECURITY.md). The Drydock
name and logo are trademarks of Subspace Systems: [TRADEMARKS.md](TRADEMARKS.md).
