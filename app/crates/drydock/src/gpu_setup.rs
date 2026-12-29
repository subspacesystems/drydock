// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! How the main window asks for its graphics device.

use std::sync::Arc;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};

/// egui's own device setup, but with wgpu's small memory blocks.
///
/// On many graphics cards the processor writes to video memory through a 256 MB window that all
/// programs share. wgpu puts upload buffers there, and by default takes 64 MB for the first
/// block and 128 MB for the next. With the desktop's own share that fills the window: the driver
/// runs out of address space, Drydock's framerate drops, and other programs' uploads may fail
/// too. Small blocks start at 4 MB and grow to at most 32 MB.
pub fn wgpu_options() -> WgpuConfiguration {
    let mut options = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        let egui_descriptor = Arc::clone(&setup.device_descriptor);
        setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..egui_descriptor(adapter)
        });
    }
    options
}
