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
        let mut out = String::new();
        if self.adapters.is_empty() {
            out.push_str("no adapters found\n");
        } else {
            for line in &self.adapters {
                out.push_str(line);
                out.push('\n');
            }
        }
        out.push_str(if self.usable {
            "usable adapter: yes\n"
        } else {
            "usable adapter: no\n"
        });
        out
    }

    /// `gpu=true` or `gpu=false` plus a newline: appended to `$GITHUB_OUTPUT` by the example.
    pub fn github_output(&self) -> String {
        format!("gpu={}\n", if self.usable { "true" } else { "false" })
    }
}

/// `adapter: NAME [BACKEND, TYPE]`.
pub fn adapter_line(name: &str, backend: &str, device_type: &str) -> String {
    format!("adapter: {name} [{backend}, {device_type}]")
}

/// Enumerates adapters on every backend this build has and tries the default adapter and device.
/// Never panics: no adapter gives an empty list and `usable: false`.
pub fn probe_gpu() -> GpuReport {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    let mut lines = Vec::with_capacity(adapters.len());
    for adapter in &adapters {
        let info = adapter.get_info();
        lines.push(adapter_line(
            &info.name,
            &format!("{:?}", info.backend),
            &format!("{:?}", info.device_type),
        ));
    }
    let usable =
        match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        {
            Ok(adapter) => {
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                    .is_ok()
            }
            Err(_) => false,
        };
    GpuReport {
        adapters: lines,
        usable,
    }
}
