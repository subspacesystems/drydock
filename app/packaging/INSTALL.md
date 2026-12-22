# Subspace Drydock beta

## Install

Run `drydock-<version>-setup.exe` and follow the installer. Installing over an older version
upgrades it in place; your models and settings are kept. To remove the program, open Windows
Settings > Apps, find Subspace Drydock and choose Uninstall.

## Check the download

The release includes `SHA256SUMS`. Compare the downloaded installer with the recorded hash in
PowerShell:

```powershell
Get-FileHash .\drydock-<version>-setup.exe -Algorithm SHA256
```

The hash must match the line for the installer in `SHA256SUMS`.

## Linux

Drydock ships as one `.deb` for Ubuntu 24.04 and newer and Debian, and one `.rpm` for Fedora and openSUSE. The other sections in this file describe the Windows installer.

Install the package with the package manager. On Ubuntu 24.04 and newer, or Debian:

```sh
sudo apt install ./drydock_<version>_amd64.deb
```

On Fedora:

```sh
sudo dnf install ./drydock-<version>-1.x86_64.rpm
```

On openSUSE:

```sh
sudo zypper install ./drydock-<version>-1.x86_64.rpm
```

### Check the download

The release includes `SHA256SUMS`, which lists every file's hash. Put it in the same folder as the package and run:

```sh
sha256sum -c SHA256SUMS
```

The line for the package must end in `OK`. Files you did not download are reported as missing; that is fine.

### Where files go

The package puts the program in `/usr/bin/drydock`, the desktop entry under `/usr/share/applications`, the icons under `/usr/share/icons/hicolor`, and the guide and licences under `/usr/share/doc/drydock`.

### Removal

Remove the program with the package manager:

```sh
sudo apt remove drydock
```

or `sudo dnf remove drydock` on Fedora, `sudo zypper remove drydock` on openSUSE.

### Updates

To update, install a newer package the same way; the package manager replaces the old version. The in-app updater is Windows-only. Your models and settings, under your home folder, stay.

## Signature and SmartScreen

The installer and the program are signed by Subspace Systems LLC. To check, open the installer's
Properties > Digital Signatures. The publisher is new, so for a while Windows SmartScreen may
still say "Windows protected your PC". Click More info, check that the publisher is Subspace
Systems LLC, then click Run anyway.

## Smart App Control

Smart App Control on Windows 11 allows programs with a valid signature, so you can leave it on.
It blocks the older unsigned releases (0.13.3 and earlier), with no way to click through.

## Updates

A Windows build can check for updates, and update checks are signed so the program can tell
they came from the project. Builds made from source or by developers carry a **test key**, so
they do not accept the project's releases, and the project's installers do not accept theirs.

## Your files

Settings live in `%APPDATA%\Drydock`. Uninstalling Subspace Drydock keeps your models and
settings.
