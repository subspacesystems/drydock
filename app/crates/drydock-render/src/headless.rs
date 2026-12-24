// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_dae::FlatScene;
use drydock_view::Camera;

/// Serializes headless rendering: creating devices on several threads at once can
/// crash some Vulkan drivers (lavapipe).
static HEADLESS_LOCK: Mutex<()> = Mutex::new(());

/// Render one image without a window: creates its own device (Vulkan preferred, any
/// backend accepted), uploads, renders and reads back. Also returns the upload warnings.
pub fn render_headless(
    scene: &FlatScene,
    camera: &Camera,
    width: u32,
    height: u32,
    style: &Style,
) -> Result<(image::RgbaImage, Vec<String>), RenderError> {
    render_headless_with_lines(scene, camera, width, height, style, &[])
}

/// [`render_headless`] with `extra` lines drawn in the same pass.
pub fn render_headless_with_lines(
    scene: &FlatScene,
    camera: &Camera,
    width: u32,
    height: u32,
    style: &Style,
    extra: &[ExtraLine],
) -> Result<(image::RgbaImage, Vec<String>), RenderError> {
    let _guard = HEADLESS_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .map_err(|error| RenderError::NoDevice(error.to_string()))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .map_err(|error| RenderError::NoDevice(error.to_string()))?;
    let renderer = Renderer::new(&device);
    let width = width.max(1);
    let height = height.max(1);
    let gpu_scene = renderer.upload(&device, &queue, scene);
    let viewport = renderer.viewport(&device, width, height);
    renderer.render_with_lines(&device, &queue, &viewport, &gpu_scene, camera, style, extra);
    let image = readback(&device, &queue, &viewport)?;
    Ok((image, gpu_scene.warnings))
}

fn readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    viewport: &Viewport,
) -> Result<image::RgbaImage, RenderError> {
    let unpadded_bytes_per_row = viewport.width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
    let buffer_size = u64::from(padded_bytes_per_row) * u64::from(viewport.height);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("drydock-render readback"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("drydock-render readback"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &viewport.color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(viewport.height),
            },
        },
        wgpu::Extent3d {
            width: viewport.width,
            height: viewport.height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|error| RenderError::Readback(error.to_string()))?;
    receiver
        .recv()
        .map_err(|error| RenderError::Readback(error.to_string()))?
        .map_err(|error| RenderError::Readback(error.to_string()))?;
    let data = slice
        .get_mapped_range()
        .map_err(|error| RenderError::Readback(error.to_string()))?;
    let mut pixels = Vec::with_capacity((unpadded_bytes_per_row * viewport.height) as usize);
    for row in 0..viewport.height {
        let start = (row * padded_bytes_per_row) as usize;
        let end = start + unpadded_bytes_per_row as usize;
        pixels.extend_from_slice(&data[start..end]);
    }
    drop(data);
    buffer.unmap();
    image::RgbaImage::from_raw(viewport.width, viewport.height, pixels)
        .ok_or_else(|| RenderError::Readback("image size mismatch".into()))
}
