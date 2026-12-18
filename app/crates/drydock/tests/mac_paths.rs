// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m15-mac-paths: config and cache folders per OS, with the macOS folders under `~/Library`.
//! Pure; runs on any OS. See docs/specs/m15-mac-paths.md.

use std::ffi::OsString;
use std::path::PathBuf;

use drydock::look::Os;
use drydock::recent::recent_file;
use drydock::winpaths::{cache_dir_on, config_dir_on};

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| {
        pairs
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| OsString::from(*v))
    }
}

fn p(s: &str) -> Option<PathBuf> {
    Some(PathBuf::from(s))
}

// ---- config_dir_on on macOS ----

#[test]
fn mac_config_is_under_application_support() {
    assert_eq!(
        config_dir_on(Os::Mac, env(&[("HOME", "/Users/u")])),
        p("/Users/u/Library/Application Support/Drydock")
    );
}

#[test]
fn mac_config_ignores_xdg() {
    let vars = [("XDG_CONFIG_HOME", "/x/cfg"), ("HOME", "/Users/u")];
    assert_eq!(
        config_dir_on(Os::Mac, env(&vars)),
        p("/Users/u/Library/Application Support/Drydock")
    );
}

#[test]
fn mac_config_override_wins_and_empty_is_ignored() {
    let vars = [("DRYDOCK_CONFIG_DIR", "/custom"), ("HOME", "/Users/u")];
    assert_eq!(config_dir_on(Os::Mac, env(&vars)), p("/custom"));
    let vars = [("DRYDOCK_CONFIG_DIR", ""), ("HOME", "/Users/u")];
    assert_eq!(
        config_dir_on(Os::Mac, env(&vars)),
        p("/Users/u/Library/Application Support/Drydock")
    );
}

#[test]
fn mac_config_needs_home() {
    assert_eq!(config_dir_on(Os::Mac, env(&[])), None);
    assert_eq!(config_dir_on(Os::Mac, env(&[("HOME", "")])), None);
    assert_eq!(
        config_dir_on(Os::Mac, env(&[("APPDATA", "/appdata")])),
        None
    );
}

#[test]
fn linux_config_is_unchanged() {
    let vars = [("XDG_CONFIG_HOME", "/x/cfg"), ("HOME", "/home/u")];
    assert_eq!(config_dir_on(Os::Linux, env(&vars)), p("/x/cfg/drydock"));
    assert_eq!(
        config_dir_on(Os::Linux, env(&[("HOME", "/home/u")])),
        p("/home/u/.config/drydock")
    );
}

// ---- cache_dir_on ----

#[test]
fn mac_cache_is_under_library_caches() {
    assert_eq!(
        cache_dir_on(Os::Mac, env(&[("HOME", "/Users/u")])),
        p("/Users/u/Library/Caches/Drydock")
    );
    // XDG is ignored on macOS.
    let vars = [("XDG_CACHE_HOME", "/x/cache"), ("HOME", "/Users/u")];
    assert_eq!(
        cache_dir_on(Os::Mac, env(&vars)),
        p("/Users/u/Library/Caches/Drydock")
    );
}

#[test]
fn linux_cache_uses_xdg_then_home() {
    let vars = [("XDG_CACHE_HOME", "/x/cache"), ("HOME", "/home/u")];
    assert_eq!(cache_dir_on(Os::Linux, env(&vars)), p("/x/cache/drydock"));
    assert_eq!(
        cache_dir_on(Os::Linux, env(&[("HOME", "/home/u")])),
        p("/home/u/.cache/drydock")
    );
    // Empty or relative XDG_CACHE_HOME is ignored.
    for bad in ["", "rel/cache"] {
        let vars = [("XDG_CACHE_HOME", bad), ("HOME", "/home/u")];
        assert_eq!(
            cache_dir_on(Os::Linux, env(&vars)),
            p("/home/u/.cache/drydock")
        );
    }
}

#[test]
fn windows_cache_uses_local_appdata() {
    let vars = [("LOCALAPPDATA", "/local"), ("APPDATA", "/roaming")];
    assert_eq!(
        cache_dir_on(Os::Windows, env(&vars)),
        Some(PathBuf::from("/local").join("Drydock").join("Cache"))
    );
    let vars = [("LOCALAPPDATA", ""), ("USERPROFILE", "/profile")];
    assert_eq!(
        cache_dir_on(Os::Windows, env(&vars)),
        Some(
            PathBuf::from("/profile")
                .join("AppData")
                .join("Local")
                .join("Drydock")
                .join("Cache")
        )
    );
}

#[test]
fn cache_override_wins_on_every_os() {
    for os in [Os::Windows, Os::Mac, Os::Linux] {
        let vars = [
            ("DRYDOCK_CACHE_DIR", "/custom"),
            ("LOCALAPPDATA", "/local"),
            ("XDG_CACHE_HOME", "/xdg"),
            ("HOME", "/home/a"),
        ];
        assert_eq!(cache_dir_on(os, env(&vars)), p("/custom"));
        let vars = [("DRYDOCK_CACHE_DIR", ""), ("HOME", "")];
        assert_eq!(cache_dir_on(os, env(&vars)), None);
    }
}

#[test]
fn cache_needs_a_base_folder() {
    assert_eq!(cache_dir_on(Os::Mac, env(&[])), None);
    assert_eq!(cache_dir_on(Os::Linux, env(&[("HOME", "")])), None);
    assert_eq!(cache_dir_on(Os::Windows, env(&[])), None);
}

#[test]
fn cache_ignores_the_config_override() {
    let vars = [("DRYDOCK_CONFIG_DIR", "/cfg"), ("HOME", "/Users/u")];
    assert_eq!(
        cache_dir_on(Os::Mac, env(&vars)),
        p("/Users/u/Library/Caches/Drydock")
    );
}

// ---- the recent list on the current OS follows config_dir_on ----

#[test]
fn recent_file_follows_config_dir_on_the_current_os() {
    let vars = [("HOME", "/h"), ("APPDATA", "/a"), ("USERPROFILE", "/h")];
    let expected = config_dir_on(Os::current(), env(&vars)).map(|d| d.join("recent-files"));
    assert_eq!(recent_file(env(&vars)), expected);
}
