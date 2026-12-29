// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! `m18-mac-update`: the Mac offers, installs and restarts into an update. The system side is a
//! stand-in, so this runs on any Unix. Spec: `docs/specs/m18-mac-update.md`.
#![cfg(unix)]

use std::collections::HashMap;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use drydock::prompts::UnsavedChoice;
use drydock::update_mac::{SystemBundle, message};
use drydock::update_ui::{
    Launcher, Parts, Replacer, Step, UpdateEvent, UpdateSetting, UpdateUi, force_supported,
};
use drydock_update::{
    Channel, Config, FileCheckError, InstallError, MacSystemTools, Manifest, Mode, State,
    Transport, TransportError, Updater, Version, hex_encode,
};
use ed25519_dalek::{Signer, SigningKey};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sha2::{Digest, Sha256};

const MAC_URL: &str = "https://example.invalid/latest/download/manifest-mac";
const WINDOWS_URL: &str = "https://example.invalid/latest/download/manifest";
const PACKAGE: &[u8] = b"pretend disk image";

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

fn channel(url: &str) -> Channel {
    Channel {
        name: "test".into(),
        manifest_url: url.into(),
        public_key: key().verifying_key().to_bytes(),
        headers: Vec::new(),
        signer: None,
    }
}

/// Serves whatever is in `gets` (anything else is a 404) and `PACKAGE` as every download.
#[derive(Default)]
struct Fake {
    gets: Mutex<HashMap<String, Vec<u8>>>,
}

impl Fake {
    fn empty() -> Arc<Fake> {
        Arc::new(Fake::default())
    }

    fn serving(url: &str, installer: &str) -> Arc<Fake> {
        let fake = Fake::empty();
        let manifest = format!(
            "version = 9.9.9\nnotes_url = https://example.invalid/notes\ninstaller_url = https://example.invalid/dl/{installer}\nsize = {}\nsha256 = {}\n",
            PACKAGE.len(),
            hex_encode(&Sha256::digest(PACKAGE)),
        )
        .into_bytes();
        let signature = key().sign(&manifest).to_bytes().to_vec();
        let mut gets = fake.gets.lock().unwrap();
        gets.insert(url.to_owned(), manifest);
        gets.insert(format!("{url}.sig"), signature);
        drop(gets);
        fake
    }

    fn mac() -> Arc<Fake> {
        Fake::serving(MAC_URL, "drydock-9.9.9-macos-universal.dmg")
    }
}

impl Transport for Fake {
    fn get(&self, url: &str, _: &[(String, String)], _: u64) -> Result<Vec<u8>, TransportError> {
        self.gets
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .ok_or(TransportError::Http(404))
    }

    fn download(
        &self,
        _: &str,
        _: &[(String, String)],
        _: u64,
        dest: &Path,
        _: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), TransportError> {
        std::fs::write(dest, PACKAGE).map_err(|e| TransportError::Io(e.kind()))?;
        progress(PACKAGE.len() as u64);
        Ok(())
    }
}

/// The stand-in for the Mac: records what was asked, fails on request, and holds an install
/// until `release`.
#[derive(Default)]
struct Mac {
    cannot: Mutex<Option<String>>,
    install_fails: Mutex<Option<String>>,
    relaunch_fails: AtomicBool,
    hold: AtomicBool,
    checks: AtomicUsize,
    installed: Mutex<Vec<(PathBuf, String)>>,
    relaunched: Mutex<Vec<PathBuf>>,
}

impl Replacer for Mac {
    fn check(&self) -> Result<(), String> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        match self.cannot.lock().unwrap().clone() {
            Some(text) => Err(text),
            None => Ok(()),
        }
    }

    fn install(&self, package: &Path, manifest: &Manifest) -> Result<PathBuf, String> {
        while self.hold.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.installed
            .lock()
            .unwrap()
            .push((package.to_path_buf(), manifest.version.to_string()));
        match self.install_fails.lock().unwrap().clone() {
            Some(text) => Err(text),
            None => Ok(PathBuf::from("/Applications/Drydock.app")),
        }
    }

    fn relaunch(&self, app: &Path) -> Result<(), String> {
        if self.relaunch_fails.load(Ordering::SeqCst) {
            return Err("no".into());
        }
        self.relaunched.lock().unwrap().push(app.to_path_buf());
        Ok(())
    }
}

/// A Mac update must never run the downloaded file.
struct NoLaunch;

impl Launcher for NoLaunch {
    fn launch(&mut self, installer: &Path) -> Result<(), String> {
        panic!("launched {}", installer.display());
    }
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("drydock-mac-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct St {
    ui: UpdateUi,
    events: Vec<UpdateEvent>,
}

fn harness(name: &str, mac: &Arc<Mac>) -> Harness<'static, St> {
    force_supported(true);
    let ui = UpdateUi::new(Parts {
        channel: Some(channel(MAC_URL)),
        transport: Fake::mac(),
        launcher: Box::new(NoLaunch),
        settings_file: None,
        download_dir: fresh_dir(name),
        running: Version::parse("0.1.0").unwrap(),
        setting: UpdateSetting::Auto,
        startup_delay: Duration::from_secs(86_400),
        interval: Duration::from_secs(86_400),
    })
    .with_replacer(mac.clone());
    Harness::builder()
        .with_size(eframe::egui::vec2(800.0, 600.0))
        .build_ui_state(
            |ui, st: &mut St| {
                if let Some(event) = st.ui.show(ui.ctx()) {
                    st.events.push(event);
                }
            },
            St {
                ui,
                events: Vec::new(),
            },
        )
}

fn wait(h: &mut Harness<'_, St>, what: &str, cond: impl Fn(&St) -> bool) {
    for _ in 0..600 {
        h.step();
        if cond(h.state()) {
            h.step();
            h.step();
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

fn has(h: &Harness<'_, St>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// The first update check found 9.9.9 and the notice is up.
fn available(name: &str, mac: &Arc<Mac>) -> Harness<'static, St> {
    let mut h = harness(name, mac);
    h.state_mut().ui.check_now();
    wait(&mut h, "available", |s| {
        matches!(s.ui.state(), Some(State::Available(_)))
    });
    h
}

/// Downloaded and the restart event reported (and cleared).
fn ready(name: &str, mac: &Arc<Mac>) -> Harness<'static, St> {
    let mut h = available(name, mac);
    h.state_mut().ui.download_and_update();
    wait(&mut h, "restart event", |s| {
        s.events.contains(&UpdateEvent::Restart)
    });
    h.state_mut().events.clear();
    h
}

#[test]
fn restart_installs_then_relaunches_then_quits() {
    let mac = Arc::new(Mac::default());
    mac.hold.store(true, Ordering::SeqCst);
    let mut h = ready("installs", &mac);
    assert_eq!(h.state_mut().ui.begin_restart(false), Step::Install);
    h.step();
    h.step();
    let ui = &h.state().ui;
    assert!(ui.installing());
    assert!(ui.restart_pending(), "the app treats the install as modal");
    assert!(!ui.prompt_showing());
    assert!(has(&h, "Installing Drydock 9.9.9"));
    assert!(mac.relaunched.lock().unwrap().is_empty());
    assert!(h.state().events.is_empty());

    mac.hold.store(false, Ordering::SeqCst);
    wait(&mut h, "quit", |s| s.events.contains(&UpdateEvent::Quit));
    assert_eq!(h.state().events, vec![UpdateEvent::Quit], "reported once");
    let installed = mac.installed.lock().unwrap().clone();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].1, "9.9.9");
    assert_eq!(
        installed[0].0.file_name().unwrap().to_str(),
        Some("drydock-9.9.9.dmg")
    );
    assert_eq!(
        *mac.relaunched.lock().unwrap(),
        vec![PathBuf::from("/Applications/Drydock.app")]
    );
}

#[test]
fn unsaved_changes_are_asked_about_before_anything_is_installed() {
    let mac = Arc::new(Mac::default());
    let mut h = ready("unsaved", &mac);
    assert_eq!(h.state_mut().ui.begin_restart(true), Step::Ask);
    assert!(!h.state().ui.installing());
    assert_eq!(
        h.state_mut().ui.answer_unsaved(UnsavedChoice::Cancel),
        Step::Stay
    );
    assert!(!h.state().ui.installing());

    assert_eq!(h.state_mut().ui.begin_restart(true), Step::Ask);
    assert_eq!(
        h.state_mut().ui.answer_unsaved(UnsavedChoice::Save),
        Step::Save
    );
    assert_eq!(h.state_mut().ui.after_saved(false), Step::Stay);
    assert!(mac.installed.lock().unwrap().is_empty());

    assert_eq!(h.state_mut().ui.begin_restart(true), Step::Ask);
    assert_eq!(
        h.state_mut().ui.answer_unsaved(UnsavedChoice::Save),
        Step::Save
    );
    assert_eq!(h.state_mut().ui.after_saved(true), Step::Install);
    wait(&mut h, "quit", |s| s.events.contains(&UpdateEvent::Quit));
}

#[test]
fn discard_installs_too() {
    let mac = Arc::new(Mac::default());
    let mut h = ready("discard", &mac);
    assert_eq!(h.state_mut().ui.begin_restart(true), Step::Ask);
    assert_eq!(
        h.state_mut().ui.answer_unsaved(UnsavedChoice::Discard),
        Step::Install
    );
    wait(&mut h, "quit", |s| s.events.contains(&UpdateEvent::Quit));
}

#[test]
fn a_failed_install_says_why_and_keeps_running() {
    let mac = Arc::new(Mac::default());
    *mac.install_fails.lock().unwrap() = Some("The disk is full.".into());
    let mut h = ready("fails", &mac);
    assert_eq!(h.state_mut().ui.begin_restart(false), Step::Install);
    wait(&mut h, "the failure", |s| !s.ui.installing());
    assert_eq!(
        h.state().ui.status_text().as_deref(),
        Some("The disk is full.")
    );
    assert!(has(&h, "The disk is full."), "the prompt says it too");
    assert!(h.state().ui.prompt_showing(), "it can be tried again");
    assert!(!h.state().ui.restart_pending());
    assert!(h.state().events.is_empty());
    assert!(mac.relaunched.lock().unwrap().is_empty());
}

#[test]
fn a_failed_relaunch_says_the_update_is_installed() {
    let mac = Arc::new(Mac::default());
    mac.relaunch_fails.store(true, Ordering::SeqCst);
    let mut h = ready("relaunch", &mac);
    assert_eq!(h.state_mut().ui.begin_restart(false), Step::Install);
    wait(&mut h, "the end", |s| !s.ui.installing());
    assert_eq!(
        h.state().ui.status_text().as_deref(),
        Some("Drydock 9.9.9 is installed. Quit and open Drydock again to use it.")
    );
    assert!(h.state().events.is_empty());
}

#[test]
fn where_it_cannot_update_nothing_is_downloaded() {
    let mac = Arc::new(Mac::default());
    let why = "Drag Drydock to the Applications folder.";
    *mac.cannot.lock().unwrap() = Some(why.into());
    let mut h = available("cannot", &mac);
    assert!(has(&h, "Drydock 9.9.9 is available"));
    assert!(has(&h, why));
    assert!(!has(&h, "Download and update"));
    assert!(has(&h, "Later"));

    h.state_mut().ui.download_and_update();
    for _ in 0..30 {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(h.state().ui.state(), Some(State::Available(_))));

    // The Updates window says the same.
    h.state_mut().ui.open_dialog();
    h.step();
    h.step();
    assert!(has(&h, why));
    assert!(!has(&h, "Download and update"));
    assert!(
        mac.checks.load(Ordering::SeqCst) <= 3,
        "not asked every frame: the real check writes to the disk"
    );
}

#[test]
fn where_it_can_update_the_button_is_there() {
    let mac = Arc::new(Mac::default());
    let h = available("can", &mac);
    assert!(has(&h, "Download and update"));
}

fn updater(name: &str, url: &str, fake: Arc<Fake>) -> (Updater, PathBuf) {
    let dir = fresh_dir(name);
    let updater = Updater::new(
        Config {
            channel: channel(url),
            running: Version::parse("0.1.0").unwrap(),
            mode: Mode::Auto,
            download_dir: dir.clone(),
            startup_delay: Duration::from_secs(86_400),
            interval: Duration::from_secs(86_400),
        },
        fake,
    );
    (updater, dir)
}

#[test]
fn a_release_without_a_mac_manifest_is_no_update() {
    for manual in [true, false] {
        let (u, _dir) = updater("nomac", MAC_URL, Fake::empty());
        u.check(manual);
        assert_eq!(u.state(), State::UpToDate, "manual = {manual}");
    }
}

#[test]
fn other_missing_files_are_still_errors() {
    let (u, _dir) = updater("nowin", WINDOWS_URL, Fake::empty());
    u.check(true);
    assert!(matches!(u.state(), State::Failed(_)), "{:?}", u.state());

    let fake = Fake::mac();
    fake.gets.lock().unwrap().remove(&format!("{MAC_URL}.sig"));
    let (u, _dir) = updater("nosig", MAC_URL, fake);
    u.check(true);
    assert!(matches!(u.state(), State::Failed(_)), "{:?}", u.state());
}

#[test]
fn the_download_is_named_for_what_it_is() {
    for (url, installer, name) in [
        (
            MAC_URL,
            "drydock-9.9.9-macos-universal.dmg",
            "drydock-9.9.9.dmg",
        ),
        (
            WINDOWS_URL,
            "drydock-9.9.9-setup.exe",
            "drydock-9.9.9-setup.exe",
        ),
    ] {
        let (u, dir) = updater("named", url, Fake::serving(url, installer));
        u.check(true);
        u.download(true);
        let State::Ready { path, .. } = u.state() else {
            panic!("{:?}", u.state());
        };
        assert_eq!(path, dir.join(name));
    }
}

#[test]
fn old_disk_images_are_cleaned_up() {
    let (u, dir) = updater("cleanup", MAC_URL, Fake::mac());
    for name in ["drydock-0.0.9.dmg", "drydock-0.0.8.dmg.part", "keep.dmg"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    std::fs::write(dir.join("drydock-9.9.9.dmg"), PACKAGE).unwrap();
    u.check(true);
    assert!(!dir.join("drydock-0.0.9.dmg").exists());
    assert!(!dir.join("drydock-0.0.8.dmg.part").exists());
    assert!(dir.join("keep.dmg").exists());
    assert!(dir.join("drydock-9.9.9.dmg").exists());
}

#[test]
fn every_cannot_update_case_has_its_own_plain_text() {
    let cases = [
        (
            InstallError::NotInBundle,
            "This copy of Drydock is not running from Drydock.app, so it can't update itself."
                .to_owned(),
        ),
        (
            InstallError::ReadOnlyLocation,
            "Drydock can't update itself here. Drag it to the Applications folder and open it from there."
                .to_owned(),
        ),
        (
            InstallError::NoWriteAccess(PathBuf::from("/Applications")),
            "You don't have permission to change /Applications, so Drydock can't update itself. Download the new version and install it by hand."
                .to_owned(),
        ),
        (
            InstallError::BadDownload(FileCheckError::HashMismatch),
            "The downloaded update is damaged. It was not installed.".to_owned(),
        ),
        (
            InstallError::Mount("resource busy".into()),
            "The downloaded update could not be opened: resource busy".to_owned(),
        ),
        (
            InstallError::NoAppInImage,
            "The downloaded file is not a Drydock update. It was not installed.".to_owned(),
        ),
        (
            InstallError::UnsafeEntry(PathBuf::from("Contents/x")),
            "The downloaded file is not a Drydock update. It was not installed.".to_owned(),
        ),
        (
            InstallError::TeamMismatch {
                installed: None,
                new: None,
            },
            "This copy of Drydock is not signed, so it can't update itself. Download the new version and install it by hand."
                .to_owned(),
        ),
        (
            InstallError::TeamMismatch {
                installed: Some("AAAAAAAAAA".into()),
                new: Some("BBBBBBBBBB".into()),
            },
            "The update is not signed by the same developer as this copy of Drydock. It was not installed."
                .to_owned(),
        ),
        (
            InstallError::BadSignature("invalid".into()),
            "The update's signature is not valid. It was not installed.".to_owned(),
        ),
        (
            InstallError::Io(io::ErrorKind::StorageFull),
            format!(
                "The update could not be installed: {}",
                io::Error::from(io::ErrorKind::StorageFull)
            ),
        ),
        (
            InstallError::RestoreFailed {
                kept: PathBuf::from("/Applications/.drydock-update-1-0/old.app"),
            },
            "The update failed and Drydock could not be put back. Your previous version is at /Applications/.drydock-update-1-0/old.app: move it back before you quit."
                .to_owned(),
        ),
    ];
    for (error, text) in cases {
        assert_eq!(message(&error), text, "{error:?}");
    }
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn bundle(open: PathBuf, exe: PathBuf, pid: u32) -> SystemBundle {
    SystemBundle {
        tools: MacSystemTools::default(),
        exe,
        open,
        pid,
    }
}

#[test]
fn the_current_bundle_is_this_program_and_the_systems_open() {
    let current = SystemBundle::current().unwrap();
    assert_eq!(current.exe, std::env::current_exe().unwrap());
    assert_eq!(current.open, Path::new("/usr/bin/open"));
    assert_eq!(current.pid, std::process::id());
}

#[test]
fn a_program_outside_a_bundle_says_so() {
    let dir = fresh_dir("nobundle");
    script(&dir.join("drydock"), "#!/bin/sh\n");
    let system = bundle(PathBuf::from("/bin/false"), dir.join("drydock"), 1);
    assert_eq!(system.check(), Err(message(&InstallError::NotInBundle)));
}

#[test]
fn a_bundle_in_a_writable_folder_passes_the_check() {
    let dir = fresh_dir("inbundle");
    let macos = dir.join("Drydock.app/Contents/MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    script(&macos.join("drydock"), "#!/bin/sh\n");
    let system = bundle(PathBuf::from("/bin/false"), macos.join("drydock"), 1);
    assert_eq!(system.check(), Ok(()));
}

#[test]
fn the_relaunch_waits_for_this_process_to_end() {
    let dir = fresh_dir("relaunch-wait");
    let out = dir.join("args");
    let open = dir.join("open");
    script(
        &open,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}.tmp' && mv '{0}.tmp' '{0}'\n",
            out.display()
        ),
    );
    // Stands for this process.
    let mut old = Command::new("sleep").arg("60").spawn().unwrap();
    let app = dir.join("A folder's $HOME/Drydock.app");
    let system = bundle(open, dir.join("drydock"), old.id());
    system.relaunch(&app).unwrap();
    std::thread::sleep(Duration::from_millis(700));
    assert!(!out.exists(), "opened while the old program still ran");
    old.kill().unwrap();
    old.wait().unwrap();
    for _ in 0..500 {
        if out.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        format!("-n\n{}\n", app.display())
    );
}

fn workflow_job(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.github/workflows/release.yml");
    let text = std::fs::read_to_string(path).unwrap();
    let start = format!("  {name}:");
    text.lines()
        .skip_while(|l| l.trim_end() != start)
        .skip(1)
        .take_while(|l| l.is_empty() || l.starts_with("    "))
        .filter(|l| !l.trim_start().starts_with('#'))
        .map(|l| format!("{}\n", l.trim()))
        .collect()
}

#[test]
fn the_mac_release_is_built_to_update_itself_from_the_mac_manifest() {
    let mac = workflow_job("mac");
    assert!(mac.contains(
        "DRYDOCK_UPDATE_URL: https://github.com/${{ github.repository }}/releases/latest/download/manifest-mac\n"
    ));
    let key = "DRYDOCK_UPDATE_KEY: ${{ vars.DRYDOCK_UPDATE_KEY }}\n";
    assert!(mac.contains(key));
    assert!(workflow_job("windows").contains(key));
    assert!(!mac.contains("DRYDOCK_UPDATE_SIGNER"), "Windows only");
}

#[test]
fn the_mac_uses_the_real_transport() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/windows.rs");
    let source = std::fs::read_to_string(path).unwrap();
    let start = source.find("fn update_transport").unwrap();
    let body = &source[start..];
    assert!(body.contains("target_os = \"macos\""));
    assert!(body.contains("NativeTransport"));
    assert!(source.contains("with_replacer"));
}
