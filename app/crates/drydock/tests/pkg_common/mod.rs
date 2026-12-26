// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! A small stand-in for the drydock binary, for the packaging tests.
//!
//! It is a real dynamic ELF (so `dpkg-shlibdeps` and rpm's dependency generator work on it) that
//! hands every call to the real binary, so `stage.sh`'s `--write-desktop-files` still works.
//! Trailing zeros make it 4 MiB and very compressible.

#![allow(dead_code)] // each test program uses its own part

use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// Size the stand-in is padded to.
pub const STAND_IN_LEN: u64 = 4 * 1024 * 1024;

/// Set to `1`, the package scripts skip compression.
pub const NO_COMPRESS: &str = "DRYDOCK_PKG_NO_COMPRESS";

const SOURCE: &str = r#"
#include <stdio.h>
#include <unistd.h>
int main(int argc, char **argv) {
    (void)argc;
    execv(REAL_BINARY, argv);
    perror("execv");
    return 127;
}
"#;

/// Path of the stand-in, compiled once per test program.
pub fn stand_in() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        // One folder per copy of this module: several test files compile their own into
        // one program.
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "drydock-standin-{}-{}",
            module_path!().replace("::", "-"),
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("standin.c");
        let program = dir.join("drydock");
        std::fs::write(&source, SOURCE).unwrap();
        let real = env!("CARGO_BIN_EXE_drydock");
        let status = Command::new("cc")
            .arg(format!("-DREAL_BINARY=\"{real}\""))
            .arg("-o")
            .arg(&program)
            .arg(&source)
            .status()
            .expect("cc runs");
        assert!(status.success(), "cc failed on the stand-in");
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&program)
            .unwrap();
        let len = file.metadata().unwrap().len();
        assert!(len < STAND_IN_LEN);
        file.write_all(&vec![0; (STAND_IN_LEN - len) as usize])
            .unwrap();
        program.to_str().unwrap().to_string()
    })
}
