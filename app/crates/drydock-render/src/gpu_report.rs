// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What graphics adapters the machine offers wgpu, as text for logs and CI
//! (`docs/specs/m15-mac-ci.md`). The macOS job prints it to learn whether the runner VM has a
//! Metal device.

/// The adapters wgpu found and whether the renderer can get a device from the default one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuReport {
    /// One [`adapter_line`] per enumerated adapter.
    pub adapters: Vec<String>,
    /// `request_adapter` (default options) and `request_device` both succeed: what
    /// `render_headless` needs.
    pub usable: bool,
}

impl GpuReport {
    /// The adapter lines (or `no adapters found`), then `usable adapter: yes` or `no`.
    pub fn text(&self) -> String {
        unimplemented!("m15-mac-ci")
    }

    /// `gpu=true` or `gpu=false` plus a newline: appended to `$GITHUB_OUTPUT` by the example.
    pub fn github_output(&self) -> String {
        unimplemented!("m15-mac-ci")
    }
}

/// `adapter: NAME [BACKEND, TYPE]`.
pub fn adapter_line(_name: &str, _backend: &str, _device_type: &str) -> String {
    unimplemented!("m15-mac-ci")
}

/// Enumerates adapters on every backend this build has and tries the default adapter and device.
/// Never panics: no adapter gives an empty list and `usable: false`.
pub fn probe_gpu() -> GpuReport {
    unimplemented!("m15-mac-ci")
}
