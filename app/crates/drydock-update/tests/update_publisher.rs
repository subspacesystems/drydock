// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Acceptance tests for `m14-update-publisher-check`: the publisher check hook between the
//! SHA-256 check and `State::Ready`, the channel's `signer` key and the name comparison. The
//! real Windows check (`WinVerifyTrust`) cannot run here; a fake hook stands in for it. The
//! manifest key is a throwaway made from a fixed seed.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use drydock_update::{
    Channel, ChannelError, Config, Mode, PublisherCheck, State, Transport, TransportError, Updater,
    Version, hex_encode, signer_name_matches,
};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

const MANIFEST_URL: &str = "https://example.invalid/channel/latest.txt";
const SIG_URL: &str = "https://example.invalid/channel/latest.txt.sig";
const INSTALLER_URL: &str = "https://example.invalid/dl/drydock-2.0.0-setup.exe";
const INSTALLER: &[u8] = b"pretend installer bytes, forty bytes....";
const SIGNER: &str = "Subspace Systems LLC";

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

/// Serves a signed manifest for 2.0.0 whose hash is `claimed`'s, and `INSTALLER` as the file.
struct Fake {
    gets: HashMap<String, Vec<u8>>,
    downloads: AtomicUsize,
}

impl Fake {
    fn new(claimed: &[u8]) -> Fake {
        let manifest = format!(
            "version = 2.0.0\nnotes_url = https://example.invalid/notes/2.0.0\ninstaller_url = {INSTALLER_URL}\nsize = {}\nsha256 = {}\n",
            claimed.len(),
            hex_encode(&Sha256::digest(claimed)),
        )
        .into_bytes();
        let signature = key().sign(&manifest).to_bytes().to_vec();
        let mut gets = HashMap::new();
        gets.insert(MANIFEST_URL.to_string(), manifest);
        gets.insert(SIG_URL.to_string(), signature);
        Fake {
            gets,
            downloads: AtomicUsize::new(0),
        }
    }
}

impl Transport for Fake {
    fn get(
        &self,
        url: &str,
        _headers: &[(String, String)],
        _max_bytes: u64,
    ) -> Result<Vec<u8>, TransportError> {
        self.gets.get(url).cloned().ok_or(TransportError::Http(404))
    }

    fn download(
        &self,
        _url: &str,
        _headers: &[(String, String)],
        _max_bytes: u64,
        dest: &Path,
        _cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), TransportError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        let mut file = std::fs::File::create(dest).map_err(|e| TransportError::Io(e.kind()))?;
        file.write_all(INSTALLER)
            .map_err(|e| TransportError::Io(e.kind()))?;
        progress(INSTALLER.len() as u64);
        Ok(())
    }
}

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

fn fresh_dir() -> PathBuf {
    std::env::temp_dir().join(format!(
        "drydock-update-publisher-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::SeqCst)
    ))
}

/// What the fake hook saw: (file contents at that moment, expected signer).
type Calls = Arc<Mutex<Vec<(Option<Vec<u8>>, String)>>>;

fn recording_hook(result: Result<(), String>) -> (PublisherCheck, Calls) {
    let calls: Calls = Arc::default();
    let seen = calls.clone();
    let hook: PublisherCheck = Arc::new(move |path: &Path, signer: &str| {
        seen.lock()
            .unwrap()
            .push((std::fs::read(path).ok(), signer.to_string()));
        result.clone()
    });
    (hook, calls)
}

fn setup(
    signer: Option<&str>,
    claimed: &[u8],
    hook: PublisherCheck,
) -> (Arc<Fake>, Updater, PathBuf) {
    let fake = Arc::new(Fake::new(claimed));
    let dir = fresh_dir();
    let config = Config {
        channel: Channel {
            name: "test".into(),
            manifest_url: MANIFEST_URL.into(),
            public_key: key().verifying_key().to_bytes(),
            headers: Vec::new(),
            signer: signer.map(str::to_owned),
        },
        running: Version::parse("1.0.0").unwrap(),
        mode: Mode::NotifyOnly,
        download_dir: dir.clone(),
        startup_delay: Duration::from_secs(3600),
        interval: Duration::from_secs(3600),
    };
    let up = Updater::new(config, fake.clone()).with_publisher_check(hook);
    (fake, up, dir)
}

/// Names of the files in `dir` (empty when it does not exist).
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn available(up: &Updater) {
    up.check(true);
    assert!(
        matches!(up.state(), State::Available(_)),
        "{:?}",
        up.state()
    );
}

const NOT_SIGNED: &str = "The downloaded installer is not signed by Subspace Systems LLC.";

// ---- the name comparison ----

#[test]
fn signer_name_matches_only_exact_names() {
    assert!(signer_name_matches(SIGNER, "Subspace Systems LLC"));
    assert!(signer_name_matches("A", "A"));
    for actual in [
        "subspace systems llc",
        "Subspace Systems LLC ",
        " Subspace Systems LLC",
        "Subspace Systems",
        "Subspace Systems LLC Ltd",
        "Not Subspace Systems LLC",
        "Subspace Systems LLC\0",
        "Subspace  Systems LLC",
        "",
    ] {
        assert!(!signer_name_matches(SIGNER, actual), "{actual:?}");
    }
}

#[test]
fn signer_name_matches_never_for_an_empty_expected_name() {
    assert!(!signer_name_matches("", ""));
    assert!(!signer_name_matches("", "Subspace Systems LLC"));
}

#[test]
fn signer_name_matches_does_not_fold_unicode() {
    // "e" followed by a combining accent is not the precomposed letter.
    assert!(!signer_name_matches("Caf\u{e9} LLC", "Cafe\u{301} LLC"));
    assert!(signer_name_matches("Caf\u{e9} LLC", "Caf\u{e9} LLC"));
}

// ---- the channel file ----

fn channel_text(extra: &str) -> Vec<u8> {
    format!(
        "name = stable\nmanifest_url = https://updates.example.invalid/m\npublic_key = {}\n{extra}",
        hex_encode(&key().verifying_key().to_bytes())
    )
    .into_bytes()
}

#[test]
fn channel_reads_the_signer() {
    let c = Channel::parse(&channel_text("signer = Subspace Systems LLC\n")).unwrap();
    assert_eq!(c.signer.as_deref(), Some(SIGNER));
    let c = Channel::parse(&channel_text("signer =   Spaced Name  \n")).unwrap();
    assert_eq!(c.signer.as_deref(), Some("Spaced Name"));
}

#[test]
fn channel_signer_is_optional() {
    assert_eq!(Channel::parse(&channel_text("")).unwrap().signer, None);
}

#[test]
fn channel_signer_must_be_given_once_and_not_empty() {
    assert_eq!(
        Channel::parse(&channel_text("signer = A\nsigner = B\n")),
        Err(ChannelError::Duplicate("signer"))
    );
    assert_eq!(
        Channel::parse(&channel_text("signer =\n")),
        Err(ChannelError::Invalid("signer"))
    );
    assert_eq!(
        Channel::parse(&channel_text("signer = A\u{7}B\n")),
        Err(ChannelError::Invalid("signer"))
    );
}

// ---- the updater ----

#[test]
fn hook_gets_the_installer_and_the_channels_signer_then_state_is_ready() {
    let (hook, calls) = recording_hook(Ok(()));
    let (_fake, up, dir) = setup(Some(SIGNER), INSTALLER, hook);
    available(&up);
    up.download(true);
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0.as_deref(), Some(INSTALLER), "the complete file");
    assert_eq!(calls[0].1, SIGNER);
    let State::Ready { path, .. } = up.state() else {
        panic!("expected Ready, got {:?}", up.state());
    };
    assert_eq!(std::fs::read(path).unwrap(), INSTALLER);
    assert_eq!(names(&dir), ["drydock-2.0.0-setup.exe"]);
}

#[test]
fn failed_check_deletes_the_file_and_fails_a_manual_download() {
    let (hook, calls) = recording_hook(Err("certificate chain: untrusted root".into()));
    let (_fake, up, dir) = setup(Some(SIGNER), INSTALLER, hook);
    available(&up);
    up.download(true);
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert_eq!(up.state(), State::Failed(NOT_SIGNED.into()));
    assert!(names(&dir).is_empty(), "left behind: {:?}", names(&dir));
}

#[test]
fn failure_message_names_the_channels_signer() {
    let (hook, _calls) = recording_hook(Err("no".into()));
    let (_fake, up, _dir) = setup(Some("Other Maker Inc"), INSTALLER, hook);
    available(&up);
    up.download(true);
    assert_eq!(
        up.state(),
        State::Failed("The downloaded installer is not signed by Other Maker Inc.".into())
    );
}

#[test]
fn failed_check_on_an_automatic_download_goes_quietly_to_idle() {
    let (hook, _calls) = recording_hook(Err("bad signature".into()));
    let (_fake, up, dir) = setup(Some(SIGNER), INSTALLER, hook);
    available(&up);
    up.download(false);
    assert_eq!(up.state(), State::Idle);
    assert!(names(&dir).is_empty());
}

#[test]
fn a_channel_without_a_signer_never_calls_the_hook() {
    let (hook, calls) = recording_hook(Err("must not matter".into()));
    let (_fake, up, _dir) = setup(None, INSTALLER, hook);
    available(&up);
    up.download(true);
    assert!(calls.lock().unwrap().is_empty());
    assert!(
        matches!(up.state(), State::Ready { .. }),
        "{:?}",
        up.state()
    );
}

#[test]
fn hook_is_not_called_for_a_file_that_fails_the_hash_check() {
    let (hook, calls) = recording_hook(Ok(()));
    // The manifest describes other bytes of the same length than the fake serves.
    let claimed = vec![b'x'; INSTALLER.len()];
    let (_fake, up, dir) = setup(Some(SIGNER), &claimed, hook);
    available(&up);
    up.download(true);
    assert!(calls.lock().unwrap().is_empty());
    assert!(matches!(up.state(), State::Failed(_)), "{:?}", up.state());
    assert!(names(&dir).is_empty());
}

#[test]
fn an_already_downloaded_file_is_checked_too() {
    let (hook, calls) = recording_hook(Ok(()));
    let (fake, up, dir) = setup(Some(SIGNER), INSTALLER, hook);
    available(&up);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("drydock-2.0.0-setup.exe"), INSTALLER).unwrap();
    up.download(true);
    assert_eq!(fake.downloads.load(Ordering::SeqCst), 0, "no new download");
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert!(
        matches!(up.state(), State::Ready { .. }),
        "{:?}",
        up.state()
    );
}

#[test]
fn an_already_downloaded_file_that_fails_the_check_is_deleted() {
    let (hook, calls) = recording_hook(Err("unsigned".into()));
    let (_fake, up, dir) = setup(Some(SIGNER), INSTALLER, hook);
    available(&up);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("drydock-2.0.0-setup.exe"), INSTALLER).unwrap();
    up.download(true);
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert_eq!(up.state(), State::Failed(NOT_SIGNED.into()));
    assert!(names(&dir).is_empty(), "left behind: {:?}", names(&dir));
}

#[test]
fn after_a_refused_installer_a_new_check_offers_the_update_again() {
    let (hook, _calls) = recording_hook(Err("unsigned".into()));
    let (_fake, up, _dir) = setup(Some(SIGNER), INSTALLER, hook);
    available(&up);
    up.download(true);
    assert!(matches!(up.state(), State::Failed(_)));
    up.check(true);
    assert!(
        matches!(up.state(), State::Available(_)),
        "{:?}",
        up.state()
    );
}
