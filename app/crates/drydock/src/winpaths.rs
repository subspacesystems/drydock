// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Where the app keeps its settings on each OS, worked out from environment variables read
//! through a function, so tests run on any OS.
//!
//! Behaviour: `docs/specs/m8-win-exe.md` and `docs/specs/m15-mac-paths.md`.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::look::Os;

/// The app's config folder on `os`, from the environment variables read through `var`.
/// Order and folder names are in the spec; `recent::config_dir` calls this with `Os::current()`.
pub fn config_dir_on(os: Os, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let non_empty = |name: &str| var(name).filter(|value| !value.is_empty());
    if let Some(dir) = non_empty("DRYDOCK_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    match os {
        Os::Windows => {
            if let Some(dir) = non_empty("APPDATA") {
                return Some(PathBuf::from(dir).join("Drydock"));
            }
            non_empty("USERPROFILE").map(|home| {
                PathBuf::from(home)
                    .join("AppData")
                    .join("Roaming")
                    .join("Drydock")
            })
        }
        Os::Mac => non_empty("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Drydock")
        }),
        Os::Linux => {
            if let Some(dir) = non_empty("XDG_CONFIG_HOME") {
                let dir = PathBuf::from(dir);
                if dir.is_absolute() {
                    return Some(dir.join("drydock"));
                }
            }
            non_empty("HOME").map(|home| PathBuf::from(home).join(".config").join("drydock"))
        }
    }
}

/// The app's cache folder on `os` (for the library cache and other data that can be rebuilt),
/// from the environment variables read through `var`. Rules: `docs/specs/m15-mac-paths.md`.
pub fn cache_dir_on(os: Os, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let non_empty = |name: &str| var(name).filter(|value| !value.is_empty());
    if let Some(dir) = non_empty("DRYDOCK_CACHE_DIR") {
        return Some(PathBuf::from(dir));
    }
    match os {
        Os::Windows => {
            if let Some(dir) = non_empty("LOCALAPPDATA") {
                return Some(PathBuf::from(dir).join("Drydock").join("Cache"));
            }
            non_empty("USERPROFILE").map(|home| {
                PathBuf::from(home)
                    .join("AppData")
                    .join("Local")
                    .join("Drydock")
                    .join("Cache")
            })
        }
        Os::Mac => non_empty("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Caches")
                .join("Drydock")
        }),
        Os::Linux => {
            if let Some(dir) = non_empty("XDG_CACHE_HOME") {
                let dir = PathBuf::from(dir);
                if dir.is_absolute() {
                    return Some(dir.join("drydock"));
                }
            }
            non_empty("HOME").map(|home| PathBuf::from(home).join(".cache").join("drydock"))
        }
    }
}
