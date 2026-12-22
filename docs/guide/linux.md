# Drydock on Linux

Drydock comes as a `.deb` package for Ubuntu and Debian, and an `.rpm` package for Fedora and openSUSE. You can also run it from an unpacked folder, without a package.

## Installing

Install the package with your package manager. On Ubuntu 24.04 and newer, or Debian:

`sudo apt install ./drydock_<version>_amd64.deb`

On Fedora:

`sudo dnf install ./drydock-<version>-1.x86_64.rpm`

On openSUSE:

`sudo zypper install ./drydock-<version>-1.x86_64.rpm`

The package installs the program to `/usr/bin/drydock`, a menu entry and its icons, so Drydock appears in your applications list. Help > User Guide opens the guide from `/usr/share/doc/drydock`.

## Updating

To update, install a newer package the same way; the package manager replaces the old version. Your models and settings stay. The in-app updater is Windows-only, so the Updates window does not appear on Linux; see [Updates](updates.md).

Flatpak, Snap, AppImage and a hosted repository are not offered.

## Where the files go

When you run Drydock from an unpacked folder, it creates its own desktop entry and icon files, so that the dock, task switcher and application launcher can show Drydock's icon. They live in the user data folder. Drydock uses `$XDG_DATA_HOME` when that variable is set to an absolute path, and otherwise falls back to `~/.local/share`. Under that folder it writes `applications/com.subspacesystems.Drydock.desktop` and PNG icons under `icons/hicolor/` at 48, 128 and 256 pixels square. The `.desktop` file is what the desktop matches to Drydock's window, and `hicolor` is the standard icon theme that launchers and docks read.

Drydock only rewrites these files when one is missing or has the wrong contents, so starting the program again normally does nothing. If you move Drydock to a different folder, the next start updates the desktop entry so it points at the new place; the icons stay as they are. It touches no other files. If the data folder is read-only or a particular file cannot be written, Drydock reports the problem on the error output and carries on.

A packaged install does not write these per-user entries: the package owns the menu entry and installs it under `/usr/share/applications`, with the icons under `/usr/share/icons/hicolor`.

## Removing Drydock

To remove the program, use the package manager: `sudo apt remove drydock`, `sudo dnf remove drydock` or `sudo zypper remove drydock`. Your models and settings are kept.

## Removing them

To remove the desktop entries that an unpacked folder writes, delete the `.desktop` file and the Drydock icons under `icons/hicolor/`. This does not remove Drydock itself; the program will create the files again the next time you start it from its folder. You can safely leave them alone while you keep using Drydock. If you want them back after deleting them, simply start Drydock once and it will recreate both the entry and the icons.