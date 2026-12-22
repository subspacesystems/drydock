# m16-linux-layout: staging script for the Linux package file tree

Milestone M16 (Linux packages, issue #64). The `.deb`, `.rpm` and other packages all start
from one directory tree laid out like the installed system. This task writes the script that
makes that tree. Later tasks pack it; none of that is here.

## What to build

1. **`app/packaging/linux/stage.sh`** (new, executable, `#!/usr/bin/env bash`, SPDX line and
   `# Copyright (C) 2026 Subspace Systems` as in `release.sh`, `set -euo pipefail`).
2. **A hidden option `--write-desktop-files DIR` on the `drydock` binary** (`src/main.rs`):
   writes every file of `desktop_entry::files_for(DIR, Path::new("drydock"))` under `DIR`
   (creating folders), prints nothing on success, exits 0 and opens no window. It is not
   listed in `usage()`. Errors (no DIR, a write failure) print `Drydock: <message>` to stderr
   and exit 2 (usage) or 1 (write). So the desktop entry and icons are the very bytes the app
   writes per user; stage.sh never duplicates their text or scaling.

## stage.sh

```
stage.sh ROOT [--binary PATH] [--guide DIR] [--version V]
```

- `ROOT` is required; created if missing; existing files in it are overwritten, nothing else
  is deleted (so running twice gives the same tree). Without `ROOT`, or with an unknown
  option or a missing option value: usage on stderr, exit 2.
- `--binary` defaults to `<app dir>/target/release/drydock`. It must exist and be a file,
  otherwise: message naming the path on stderr, exit 1, and nothing is written into ROOT.
- `--guide DIR` is the built user guide (the output of `drydock-guide`). It must be a
  directory (else exit 1). Without it, no `guide/` is staged.
- `--version V` must look like `X.Y.Z` (digits and dots; else exit 2); default is
  `$DRYDOCK_VERSION`, else `unknown`. It is only echoed in the last line
  (`staged drydock V into ROOT`, on stdout).
- Locate the repo with `script_dir/../../..` (`app/packaging/linux` -> repo root); no
  dependence on the current directory. Work from any cwd.

Tree under `ROOT` (modes 0755 for the binary and every directory, 0644 for every other
file, whatever the caller's umask or the source files' modes):

| Path | Content |
|---|---|
| `usr/bin/drydock` | the `--binary` file, copied |
| `usr/share/applications/com.subspacesystems.Drydock.desktop` | from `--write-desktop-files` |
| `usr/share/icons/hicolor/{48x48,128x128,256x256}/apps/com.subspacesystems.Drydock.png` | same |
| `usr/share/doc/drydock/guide/...` | copy of `--guide DIR` (all files, recursive), only with `--guide` |
| `usr/share/doc/drydock/README.md` | repo `README.md` |
| `usr/share/doc/drydock/NOTICE` | `app/NOTICE` |
| `usr/share/doc/drydock/LICENSE` | repo `LICENSE` |
| `usr/share/doc/drydock/copyright` | written by the script, see below |

Run the staged copy `ROOT/usr/bin/drydock --write-desktop-files ROOT/usr/share`. Nothing
else is created (no other files; empty directories only as parents of the above).

`copyright` is in Debian's machine-readable format 1.0:

```
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Drydock
Upstream-Contact: Subspace Systems

Files: *
Copyright: 2026 Subspace Systems
License: GPL-3.0-or-later

License: GPL-3.0-or-later
 The full text is in /usr/share/doc/drydock/LICENSE
 (on Debian systems also /usr/share/common-licenses/GPL-3).
```

Keep it ASCII, no `Source:` line.

## Tests (frozen) — `app/crates/drydock/tests/linux_stage.rs`

Runs `bash stage.sh` with the real binary `env!("CARGO_BIN_EXE_drydock")` and a fixture
guide dir built in a temp dir (an `index.html` with mode 0600, `a/b.html`, `img/x.png`).
Checks: the exact file set; modes (with the caller's umask set to 077); desktop file and icons
equal `files_for`; no `/` in the `Exec=` value; doc files equal their sources; `copyright`
text; idempotent second run; the error cases and exit codes; `--write-desktop-files`
directly. Read the test; make it pass without editing it.

## Where to look

`show desktop_entry_text`, `show files_for`, `show exec_line`, `desktop_entry::ICON_SIZES`,
`window_icon::APP_ID`, `window_icon::ICON_PNG`; `outline app/crates/drydock/src/main.rs`
(`parse_args`, `Args`, `Parsed`, `usage_error`, `usage`); `app/packaging/release.sh`
(`script_dir`, `usage`, argument loop style); `app/packaging/macos/ci-test.sh` (header,
`set -euo pipefail`); `.github/workflows/release.yml` job `linux` (how the guide is built:
`cargo run -p drydock-guide -- docs/guide OUT`; not changed here); test helpers in
`tests/cli.rs` (`run`, `temp_dir`) and `tests/mac_scripts.rs` (running a script from a test).
