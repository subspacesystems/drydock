# Drydock on a Mac

Drydock runs on macOS 11 or newer, on both Apple silicon and Intel Macs. This page covers installing the program, opening your models from the Finder, updating Drydock, where your files live and how to remove the program. For the keys on a Mac, see the "On a Mac" section of [Keyboard shortcuts](shortcuts.md): where this guide writes `Ctrl`, you usually press ⌘ (Command).

## Installing

Download `drydock-X.Y.Z-macos-universal.dmg` from the [releases page](https://github.com/subspacesystems/drydock/releases/latest). The image is universal: one file works on Apple silicon and Intel Macs alike, so you do not need to pick. Open the `.dmg` you downloaded, and in the window that appears drag Drydock to the Applications folder. Then start Drydock from Applications, as with any other program. The program is signed and notarized. The first time you open it, macOS may ask you to confirm that you want to open an app downloaded from the internet. Help > User Guide opens this guide from inside the program.

## Opening files from the Finder

Drydock registers its own `.drydock` file type, so you can open a model from the Finder in several ways: double-click the file, choose Open With and pick Drydock, or drop the file on Drydock's Dock icon. All of these work whether Drydock is closed or already running; when it is running, the file opens in its one window. Only `.drydock` files are registered with the system: to open another format, start Drydock and use File > Import instead. There is one window, so if you open several files at once, only the first opens. If the model you have open has unsaved changes, Drydock asks the same question as File > Open before it opens the new file, so nothing is lost.

## Updating

Drydock can update itself on a Mac, in the same way as on Windows: choose Help > Check for Updates. [Updates](updates.md) explains all of it. When Drydock cannot install an update, the window says why. If you run Drydock from the `.dmg` or from another read-only place, it says "Drydock can't update itself here. Drag it to the Applications folder and open it from there." If the folder is not writable for you, it says "You don't have permission to change ..." and names the folder. In that case, download the new version and install it by hand, as described under Installing above.

## Your files

Drydock keeps its settings in `~/Library/Application Support/Drydock` and its cache in `~/Library/Caches/Drydock`. These folders belong to your user account and hold preferences, recent files and temporary data. Your models stay wherever you saved them, in your own folders, and removing Drydock never touches them.

## Removing Drydock

To remove the program, open the Applications folder and drag Drydock to the Trash. Your settings and your models stay on the Mac. To remove the settings and cache too, delete the two folders named under Your files above; your models still stay where you saved them.
