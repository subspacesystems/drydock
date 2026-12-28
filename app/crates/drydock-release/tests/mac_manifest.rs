// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `drydock-release sign --mac`: the Mac's own manifest and signature, beside the Windows pair,
//! which keeps its names and bytes. See docs/specs/m18-mac-update-manifest.md.

use std::path::{Path, PathBuf};

use drydock_release::{ReleaseError, run};
use drydock_update::{hex_encode, verify};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

const SEED: [u8; 32] = [7; 32];
const NOTES: &str = "https://example.test/releases/tag/v1.2.3";
const EXE_URL: &str = "https://example.test/download/v1.2.3/drydock-1.2.3-setup.exe";
const DMG_URL: &str = "https://example.test/download/v1.2.3/drydock-1.2.3-macos-universal.dmg";

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!(
            "drydock-mac-manifest-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("setup.exe"), b"windows installer").unwrap();
        std::fs::write(dir.join("app.dmg"), b"mac disk image, a bit longer").unwrap();
        Dir(dir)
    }

    fn out(&self) -> PathBuf {
        self.0.join("out")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sign_args(flags: &[&str], url: &str, installer: &Path, out: &Path) -> Vec<String> {
    let mut args = vec!["sign".to_string()];
    args.extend(flags.iter().map(|s| s.to_string()));
    for s in [
        "--key-env",
        "KEY",
        "--version",
        "1.2.3",
        "--notes-url",
        NOTES,
        "--installer-url",
        url,
    ] {
        args.push(s.to_string());
    }
    args.push(installer.display().to_string());
    args.push(out.display().to_string());
    args
}

fn call(args: &[String]) -> Result<String, ReleaseError> {
    let env = |name: &str| (name == "KEY").then(|| hex_encode(&SEED));
    let mut stdout = Vec::new();
    run(args, &env, &mut stdout)?;
    Ok(String::from_utf8(stdout).unwrap())
}

/// The manifest text for `installer`, as the Windows manifest has always been written.
fn expected_text(url: &str, installer: &[u8]) -> String {
    let digest: [u8; 32] = Sha256::digest(installer).into();
    let mut text = drydock_update::Manifest {
        version: drydock_update::Version::parse("1.2.3").unwrap(),
        notes_url: NOTES.to_string(),
        installer_url: url.to_string(),
        size: installer.len() as u64,
        sha256: digest,
    }
    .to_text();
    assert!(text.contains(&hex_encode(&digest)));
    text.shrink_to_fit();
    text
}

fn assert_pair(out: &Path, manifest: &str, signature: &str, url: &str, installer: &[u8]) {
    let text = std::fs::read(out.join(manifest)).unwrap();
    assert_eq!(
        String::from_utf8(text.clone()).unwrap(),
        expected_text(url, installer)
    );
    let key = SigningKey::from_bytes(&SEED);
    let sig = std::fs::read(out.join(signature)).unwrap();
    assert_eq!(sig, key.sign(&text).to_bytes().to_vec());
    let parsed = verify(&text, &sig, &key.verifying_key().to_bytes()).unwrap();
    assert_eq!(parsed.installer_url, url);
    assert_eq!(parsed.size, installer.len() as u64);
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn mac_writes_its_own_two_files_only() {
    let dir = Dir::new("own");
    let out = dir.out();
    let printed = call(&sign_args(
        &["--mac"],
        DMG_URL,
        &dir.0.join("app.dmg"),
        &out,
    ))
    .unwrap();
    assert_eq!(names(&out), ["manifest-mac", "manifest-mac.sig"]);
    assert!(
        printed.contains("1.2.3") && printed.contains("manifest-mac"),
        "{printed}"
    );
    assert_pair(
        &out,
        "manifest-mac",
        "manifest-mac.sig",
        DMG_URL,
        b"mac disk image, a bit longer",
    );
}

#[test]
fn mac_leaves_the_windows_pair_as_it_was() {
    let dir = Dir::new("beside");
    let out = dir.out();
    call(&sign_args(&[], EXE_URL, &dir.0.join("setup.exe"), &out)).unwrap();
    assert_eq!(names(&out), ["manifest", "manifest.sig"]);
    let windows = std::fs::read(out.join("manifest")).unwrap();
    let windows_sig = std::fs::read(out.join("manifest.sig")).unwrap();

    call(&sign_args(
        &["--mac"],
        DMG_URL,
        &dir.0.join("app.dmg"),
        &out,
    ))
    .unwrap();
    assert_eq!(
        names(&out),
        [
            "manifest",
            "manifest-mac",
            "manifest-mac.sig",
            "manifest.sig"
        ]
    );
    assert_eq!(std::fs::read(out.join("manifest")).unwrap(), windows);
    assert_eq!(
        std::fs::read(out.join("manifest.sig")).unwrap(),
        windows_sig
    );
    assert_pair(
        &out,
        "manifest",
        "manifest.sig",
        EXE_URL,
        b"windows installer",
    );
}

#[test]
fn mac_flag_may_follow_the_options() {
    let dir = Dir::new("order");
    let out = dir.out();
    let mut args = sign_args(&[], DMG_URL, &dir.0.join("app.dmg"), &out);
    let at = args.len() - 2;
    args.insert(at, "--mac".to_string());
    call(&args).unwrap();
    assert_eq!(names(&out), ["manifest-mac", "manifest-mac.sig"]);
}

#[test]
fn mac_flag_twice_is_a_usage_error() {
    let dir = Dir::new("twice");
    let out = dir.out();
    let args = sign_args(&["--mac", "--mac"], DMG_URL, &dir.0.join("app.dmg"), &out);
    assert!(matches!(call(&args), Err(ReleaseError::Usage(_))));
    assert!(!out.exists());
}

#[test]
fn usage_names_the_mac_flag() {
    let Err(ReleaseError::Usage(usage)) = call(&[]) else {
        panic!("no arguments must be a usage error");
    };
    assert!(usage.contains("--mac"), "{usage}");
}

#[test]
fn a_failed_mac_signing_leaves_the_windows_pair() {
    let dir = Dir::new("failed");
    let out = dir.out();
    call(&sign_args(&[], EXE_URL, &dir.0.join("setup.exe"), &out)).unwrap();
    // A folder where the signature should go makes writing the Mac pair fail half way.
    std::fs::create_dir_all(out.join("manifest-mac.sig").join("in-the-way")).unwrap();
    let args = sign_args(&["--mac"], DMG_URL, &dir.0.join("app.dmg"), &out);
    assert!(matches!(call(&args), Err(ReleaseError::Io(..))));
    assert!(!out.join("manifest-mac").exists());
    assert_pair(
        &out,
        "manifest",
        "manifest.sig",
        EXE_URL,
        b"windows installer",
    );
}
