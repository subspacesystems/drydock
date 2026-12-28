// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::{Channel, Manifest, Transport, TransportError, Version, verify, verify_file_sha256};

/// The user's choice (the setting in `m13-update-ui`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Check at startup (after a delay) and then daily, and report Available. Nothing is
    /// downloaded until the user asks ([`Updater::download`]).
    Auto,
    /// The same as [`Mode::Auto`], kept so older callers compile; it has no behaviour of its own.
    NotifyOnly,
    /// No network at all from the schedule. A manual check still works.
    Off,
}

/// What the UI shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Manifest),
    Downloading {
        manifest: Manifest,
        received: u64,
    },
    /// The installer is downloaded and its size and SHA-256 match.
    Ready {
        path: PathBuf,
        manifest: Manifest,
    },
    /// Only after a manual action failed; the reason is a short non-empty sentence.
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Config {
    pub channel: Channel,
    /// The running version (the app's own).
    pub running: Version,
    pub mode: Mode,
    /// Per-user folder for downloads; created when first needed.
    pub download_dir: PathBuf,
    /// Wait before the first automatic check.
    pub startup_delay: Duration,
    /// Wait between automatic checks (a day in the app).
    pub interval: Duration,
}

/// Checks that the installer file at the path is signed by the named publisher (the channel's
/// `signer`). `Err` carries a reason for the log, never shown to the user.
pub type PublisherCheck = Arc<dyn Fn(&Path, &str) -> Result<(), String> + Send + Sync>;

/// True when the certificate's name `actual` is the expected publisher `expected`: equal
/// strings, case-sensitive, no trimming or partial matches; never true for an empty `expected`.
pub fn signer_name_matches(expected: &str, actual: &str) -> bool {
    !expected.is_empty() && expected == actual
}

#[cfg(windows)]
fn default_publisher_check() -> Option<PublisherCheck> {
    Some(Arc::new(crate::check_publisher))
}

#[cfg(not(windows))]
fn default_publisher_check() -> Option<PublisherCheck> {
    None
}

/// The updater's state machine. All methods take `&self`, so share it in an `Arc`. `check` and
/// `download` block for as long as the network takes: call them from a background thread
/// (see [`Updater::spawn`]), never from the UI thread. `state`, `cancel` and `set_mode` never block on I/O.
pub struct Updater {
    config: Config,
    transport: Arc<dyn Transport>,
    state: Mutex<State>,
    mode: Mutex<Mode>,
    cancel: Arc<AtomicBool>,
    /// Runs on a verified download when the channel names a signer.
    publisher_check: Option<PublisherCheck>,
}

/// Keeps the schedule thread alive; dropping it stops the thread (and cancels a download in progress).
pub struct Background {
    tx: mpsc::Sender<Command>,
    cancel: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

enum Command {
    Check,
    Download,
    Stop,
}

enum FetchError {
    NoMacManifest,
    Other(String),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Updater {
    pub fn new(config: Config, transport: Arc<dyn Transport>) -> Updater {
        let mode = config.mode;
        Updater {
            config,
            transport,
            state: Mutex::new(State::Idle),
            mode: Mutex::new(mode),
            cancel: Arc::new(AtomicBool::new(false)),
            publisher_check: default_publisher_check(),
        }
    }

    /// Replaces the publisher check (tests install fakes). See the spec.
    pub fn with_publisher_check(mut self, check: PublisherCheck) -> Updater {
        self.publisher_check = Some(check);
        self
    }

    /// Runs the publisher check when the channel names a signer and a check is installed.
    fn verify_publisher(&self, path: &Path) -> Result<(), String> {
        match (&self.config.channel.signer, &self.publisher_check) {
            (Some(signer), Some(check)) => check(path, signer),
            _ => Ok(()),
        }
    }

    fn not_signed_message(&self) -> String {
        format!(
            "The downloaded installer is not signed by {}.",
            self.config.channel.signer.as_deref().unwrap_or_default()
        )
    }

    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    pub fn mode(&self) -> Mode {
        *lock(&self.mode)
    }

    pub fn set_mode(&self, mode: Mode) {
        *lock(&self.mode) = mode;
    }

    /// Fetches and verifies the manifest, then decides. See the spec, "check".
    /// `manual` is true when the user asked.
    pub fn check(&self, manual: bool) {
        if !manual && self.mode() == Mode::Off {
            return;
        }
        let previous = {
            let mut state = lock(&self.state);
            if matches!(*state, State::Downloading { .. }) {
                return;
            }
            let previous = state.clone();
            *state = State::Checking;
            previous
        };
        let manifest = match self.fetch_manifest() {
            Ok(manifest) => manifest,
            Err(FetchError::NoMacManifest) => {
                self.cleanup_downloads(None);
                *lock(&self.state) = State::UpToDate;
                return;
            }
            Err(FetchError::Other(reason)) => {
                eprintln!("drydock-update: {reason}");
                self.finish_failed_check(manual, previous, reason);
                return;
            }
        };
        let newer = manifest.version.is_newer_than(&self.config.running);
        let next = if newer {
            match &previous {
                State::Ready {
                    path,
                    manifest: ready_manifest,
                } if ready_manifest.version == manifest.version => State::Ready {
                    path: path.clone(),
                    manifest: ready_manifest.clone(),
                },
                _ => State::Available(manifest.clone()),
            }
        } else {
            State::UpToDate
        };
        self.cleanup_downloads(if newer { Some(&manifest.version) } else { None });
        *lock(&self.state) = next;
    }

    /// Downloads the installer of the Available manifest. See the spec, "download".
    /// `manual` is true when the user asked.
    pub fn download(&self, manual: bool) {
        let manifest = match &*lock(&self.state) {
            State::Available(manifest) => manifest.clone(),
            _ => return,
        };
        if let Err(error) = fs::create_dir_all(&self.config.download_dir) {
            self.finish_failed_download(
                manual,
                format!("download failed: cannot create folder: {error:?}"),
            );
            return;
        }
        let file_name = if manifest.installer_url.ends_with(".dmg") {
            format!("drydock-{}.dmg", manifest.version)
        } else {
            format!("drydock-{}-setup.exe", manifest.version)
        };
        let final_path = self.config.download_dir.join(file_name);
        if final_path.exists() {
            if verify_file_sha256(&final_path, &manifest.sha256, manifest.size).is_ok() {
                if let Err(reason) = self.verify_publisher(&final_path) {
                    eprintln!("drydock-update: {reason}");
                    let _ = fs::remove_file(&final_path);
                    self.finish_failed_download(manual, self.not_signed_message());
                    return;
                }
                *lock(&self.state) = State::Ready {
                    path: final_path,
                    manifest,
                };
                return;
            }
            let _ = fs::remove_file(&final_path);
        }
        let mut part_name = final_path.as_os_str().to_owned();
        part_name.push(".part");
        let part_path = PathBuf::from(part_name);
        self.cancel.store(false, Ordering::SeqCst);
        *lock(&self.state) = State::Downloading {
            manifest: manifest.clone(),
            received: 0,
        };
        let result = {
            let mut progress = |received: u64| {
                let mut state = lock(&self.state);
                if let State::Downloading {
                    received: current, ..
                } = &mut *state
                {
                    *current = received;
                }
            };
            self.transport.download(
                &manifest.installer_url,
                &self.config.channel.headers,
                manifest.size,
                &part_path,
                self.cancel.as_ref(),
                &mut progress,
            )
        };
        let cancelled =
            self.cancel.load(Ordering::SeqCst) || matches!(result, Err(TransportError::Cancelled));
        if cancelled {
            let _ = fs::remove_file(&part_path);
            *lock(&self.state) = State::Available(manifest);
            return;
        }
        match result {
            Ok(()) => match verify_file_sha256(&part_path, &manifest.sha256, manifest.size) {
                Ok(()) => {
                    if let Err(reason) = self.verify_publisher(&part_path) {
                        eprintln!("drydock-update: {reason}");
                        let _ = fs::remove_file(&part_path);
                        let _ = fs::remove_file(&final_path);
                        self.finish_failed_download(manual, self.not_signed_message());
                        return;
                    }
                    match fs::rename(&part_path, &final_path) {
                        Ok(()) => {
                            *lock(&self.state) = State::Ready {
                                path: final_path,
                                manifest,
                            };
                        }
                        Err(error) => {
                            let _ = fs::remove_file(&part_path);
                            let _ = fs::remove_file(&final_path);
                            self.finish_failed_download(
                                manual,
                                format!("download failed: cannot move into place: {error:?}"),
                            );
                        }
                    }
                }
                Err(error) => {
                    let _ = fs::remove_file(&part_path);
                    let _ = fs::remove_file(&final_path);
                    self.finish_failed_download(
                        manual,
                        format!("download failed: file does not match the manifest: {error:?}"),
                    );
                }
            },
            Err(error) => {
                let _ = fs::remove_file(&part_path);
                if final_path.exists()
                    && verify_file_sha256(&final_path, &manifest.sha256, manifest.size).is_err()
                {
                    let _ = fs::remove_file(&final_path);
                }
                self.finish_failed_download(manual, format!("download failed: {error:?}"));
            }
        }
    }

    /// Asks a running download to stop; safe from any thread and when nothing is downloading.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Starts the schedule thread. See the spec, "schedule".
    pub fn spawn(self: &Arc<Self>) -> Background {
        let (tx, rx) = mpsc::channel();
        let updater = Arc::clone(self);
        let cancel = Arc::clone(&self.cancel);
        let handle = thread::spawn(move || {
            updater.cleanup_downloads(None);
            let mut deadline = Instant::now() + updater.config.startup_delay;
            loop {
                let now = Instant::now();
                if now >= deadline {
                    let mode = updater.mode();
                    if mode != Mode::Off {
                        updater.check(false);
                    }
                    deadline = Instant::now() + updater.config.interval;
                    continue;
                }
                match rx.recv_timeout(deadline - now) {
                    Ok(Command::Check) => updater.check(true),
                    Ok(Command::Download) => updater.download(true),
                    Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        });
        Background {
            tx,
            cancel,
            handle: Some(handle),
        }
    }

    fn fetch_manifest(&self) -> Result<Manifest, FetchError> {
        let headers = &self.config.channel.headers;
        let url = &self.config.channel.manifest_url;
        let bytes = match self.transport.get(url, headers, 64 * 1024) {
            Ok(bytes) => bytes,
            Err(TransportError::Http(404)) if url.ends_with("/manifest-mac") => {
                return Err(FetchError::NoMacManifest);
            }
            Err(error) => {
                return Err(FetchError::Other(format!(
                    "check failed: manifest request: {error:?}"
                )));
            }
        };
        let signature_url = format!("{}.sig", self.config.channel.manifest_url);
        let signature = self
            .transport
            .get(&signature_url, headers, 4 * 1024)
            .map_err(|error| {
                FetchError::Other(format!("check failed: signature request: {error:?}"))
            })?;
        verify(&bytes, &signature, &self.config.channel.public_key)
            .map_err(|error| FetchError::Other(format!("check failed: {error:?}")))
    }

    fn finish_failed_check(&self, manual: bool, previous: State, reason: String) {
        let state = if manual {
            State::Failed(reason)
        } else {
            match previous {
                State::Failed(_) | State::Checking => State::Idle,
                other => other,
            }
        };
        *lock(&self.state) = state;
    }

    fn finish_failed_download(&self, manual: bool, reason: String) {
        eprintln!("drydock-update: {reason}");
        *lock(&self.state) = if manual {
            State::Failed(reason)
        } else {
            State::Idle
        };
    }

    fn cleanup_downloads(&self, keep_version: Option<&Version>) {
        let Ok(entries) = fs::read_dir(&self.config.download_dir) else {
            return;
        };
        let keep_exe = keep_version.map(|version| format!("drydock-{version}-setup.exe"));
        let keep_dmg = keep_version.map(|version| format!("drydock-{version}.dmg"));
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            let base = name.strip_suffix(".part").unwrap_or(name);
            let is_exe = name.starts_with("drydock-") && base.ends_with("-setup.exe");
            let is_dmg = name.starts_with("drydock-") && base.ends_with(".dmg");
            if !(is_exe || is_dmg) {
                continue;
            }
            let kept = keep_exe
                .as_ref()
                .is_some_and(|keep| name == keep || name == format!("{keep}.part"))
                || keep_dmg
                    .as_ref()
                    .is_some_and(|keep| name == keep || name == format!("{keep}.part"));
            if kept {
                continue;
            }
            let _ = fs::remove_file(entry.path());
        }
    }
}

impl Background {
    /// Runs a manual check on the schedule thread; returns at once.
    pub fn check_now(&self) {
        let _ = self.tx.send(Command::Check);
    }

    /// Runs a manual download of the Available manifest on the schedule thread; returns at once.
    pub fn download_now(&self) {
        let _ = self.tx.send(Command::Download);
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
