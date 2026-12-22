// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `docs/specs/m16-skip-user-entry.md`. Pure path checks.

use std::path::Path;

use drydock::desktop_entry::is_package_owned;

fn owned(p: &str) -> bool {
    is_package_owned(Path::new(p))
}

#[test]
fn usr_bin_is_package_owned() {
    assert!(owned("/usr/bin/drydock"));
    assert!(owned("/usr/lib/drydock/drydock"));
}

#[test]
fn usr_local_is_not_package_owned() {
    assert!(!owned("/usr/local/bin/drydock"));
    assert!(!owned("/usr/local/drydock"));
}

#[test]
fn opt_is_package_owned() {
    assert!(owned("/opt/drydock/drydock"));
    assert!(owned("/opt/drydock/bin/drydock"));
}

#[test]
fn home_and_other_places_are_not() {
    assert!(!owned("/home/u/bin/drydock"));
    assert!(!owned("/tmp/drydock"));
    assert!(!owned("/srv/app/drydock"));
    assert!(!owned("drydock"));
    assert!(!owned("bin/drydock"));
    assert!(!owned(""));
}

#[test]
fn whole_components_only() {
    assert!(!owned("/optional/drydock"));
    assert!(!owned("/usrx/bin/drydock"));
    assert!(!owned("/home/u/opt/drydock"));
    assert!(!owned("/home/u/usr/bin/drydock"));
    // `/usr/localfoo` is not `/usr/local`.
    assert!(owned("/usr/localfoo/bin/drydock"));
}

#[test]
fn judged_on_the_given_path_only() {
    // Symlinks are never resolved: a link under /usr/local pointing into /usr/bin is not
    // package-owned, and a link under /usr/bin pointing at a home build is.
    let dir = std::env::temp_dir().join(format!("drydock-owned-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    #[cfg(unix)]
    {
        let link = dir.join("drydock");
        std::os::unix::fs::symlink("/usr/bin/drydock", &link).unwrap();
        assert!(!is_package_owned(&link));
    }
    assert!(owned("/usr/bin/drydock"));
    let _ = std::fs::remove_dir_all(&dir);
}
