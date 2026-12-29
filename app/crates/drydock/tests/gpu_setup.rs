// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The main window's graphics device takes small memory blocks, and keeps egui's other settings.

use drydock::gpu_setup::wgpu_options;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};

fn descriptor(
    options: &WgpuConfiguration,
    adapter: &wgpu::Adapter,
) -> wgpu::DeviceDescriptor<'static> {
    let WgpuSetup::CreateNew(setup) = &options.wgpu_setup else {
        panic!("the window must create its own device");
    };
    (setup.device_descriptor)(adapter)
}

#[test]
fn window_device_uses_small_memory_blocks() {
    let instance = wgpu::Instance::default();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("a graphics adapter (Mesa's lavapipe will do)");
    let ours = descriptor(&wgpu_options(), &adapter);
    let egui = descriptor(&WgpuConfiguration::default(), &adapter);

    assert!(
        matches!(ours.memory_hints, wgpu::MemoryHints::MemoryUsage),
        "got {:?}",
        ours.memory_hints
    );
    assert_eq!(ours.required_limits, egui.required_limits);
    assert_eq!(ours.required_features, egui.required_features);
    pollster::block_on(adapter.request_device(&ours)).expect("the device must be granted");
}
