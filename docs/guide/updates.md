# Updates

On Windows, Drydock can look for a newer version and install it for you. On Linux, updates come from the package manager instead; see [Drydock on Linux](linux.md). The window on this page is Windows-only.

## Works offline, always

Drydock never needs the network. The check runs quietly in the background, never delays the start of the program or any tool, and a missing connection just means no update this time: no error window, no message. Nothing is sent about you or your computer. The check is a plain request for a small signed file that names the newest version, and nothing else.

## The two choices

Help > Check for Updates opens the Updates window. It holds the setting for what Drydock does by itself:

- **Check automatically** (the default): shortly after start, and then about once a day, Drydock looks for a newer version and tells you when there is one. It never downloads anything by itself.
- **Off**: Drydock never connects by itself.

Your choice is kept with your other settings and stays when Drydock is updated. Check now in the same window looks right away, in either setting, and tells you "Drydock is up to date." or that the update server could not be reached. If a build of Drydock has no update address set, the window says so and nothing is checked. A setting from an older Drydock that said "Notify only" now counts as Check automatically, which behaves the same way.

## Installing an update

When a newer version exists, Drydock shows "Drydock X.Y.Z is available" with a link to the release notes and two buttons: Download and update, and Later. Nothing is downloaded until you press Download and update. Later hides the message until the next start; Help > Check for Updates still offers the update.

After you press Download and update, the message shows how far the download has come, with a Cancel button. Cancel stops the download and throws away what was received. When the download is complete, Drydock checks it (see below). Only then does it ask about unsaved changes, if your model has any, as when you close the program: Save, Don't save, or Cancel. The question comes last on purpose, so changes you make while the download runs are not lost. Cancel stops the update and nothing changes; the message then offers Restart and update again. Otherwise Drydock closes, runs the installer without questions and starts the new version. If the download or the install fails, the version you have keeps working.

Before anything is installed, Drydock checks that the update information is signed with Drydock's own key, that the downloaded installer is exactly the one it describes, and that the installer's code signature is valid and was issued to Subspace Systems LLC. Anything that does not match is thrown away, and Drydock says so. Installers from an older Drydock that were downloaded in the background are removed when Drydock starts.

## Windows warnings

When the installer starts, it asks Windows for permission to install, as any installer does. Drydock and its installer are signed by Subspace Systems LLC, so the Windows prompt shows it as the verified publisher. If you choose No, the update is cancelled and the version you have keeps working. Builds made for development use a test key and a test address, so they never accept a real release.
