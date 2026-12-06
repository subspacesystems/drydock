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
