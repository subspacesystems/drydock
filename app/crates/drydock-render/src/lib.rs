// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Scene renderer on wgpu: draws a [`FlatScene`] from a [`Camera`] into a texture.
//!
//! Behaviour: `docs/specs/m0-render.md`. The app shows the texture inside its egui
//! viewport; tests use [`render_headless`], which runs on Mesa lavapipe without a GPU.

pub mod gpu_report;

mod drawing;
mod headless;
mod setup;
mod shadows;
mod upload;

pub use headless::{render_headless, render_headless_with_lines};
pub use shadows::{ShadowCascade, shadow_cascades, shadow_region};

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use drydock_dae::Aabb;
use glam::DVec3;
use wgpu::util::DeviceExt;

/// The color format every viewport texture uses.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// The format of [`Viewport::display_view`]: the same bytes read as plain (not sRGB-aware)
/// values, which is what egui's shader expects of the textures it draws.
pub const DISPLAY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Share of a lit material's color that doesn't depend on the angle to the viewer.
/// Faces seen head-on show their full color; faces seen edge-on show `AMBIENT` of it.
pub const AMBIENT: f32 = 0.4;
/// Textures larger than this on either side are downscaled on upload.
pub const MAX_TEXTURE_SIZE: u32 = 2048;

/// How the scene looks, apart from its materials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Background, sRGB RGBA 0..1.
    pub background: [f32; 4],
    /// Color for faces without a material, sRGB RGBA 0..1.
    pub default_face: [f32; 4],
    /// Color for the back sides of faces without a material, sRGB RGBA 0..1. `None`: the
    /// same as `default_face` (`docs/specs/m10-brand-viewport.md`).
    pub default_back: Option<[f32; 4]>,
    /// Color for lines without a material, sRGB RGBA 0..1.
    pub default_line: [f32; 4],
    /// `Some`: lit materials are shaded by the sun instead of a light at the viewer
    /// (`docs/specs/m5-render-sun.md`).
    pub sun: Option<SunLight>,
    /// `Some`: the sky colour, sRGB RGBA 0..1, drawn where the view ray points above the
    /// horizontal (`docs/specs/m10-sky-ground-render.md`). `None`: `background` shows there.
    pub sky: Option<[f32; 4]>,
    /// `Some`: the ground colour, sRGB RGBA 0..1, drawn where the view ray points below the
    /// horizontal. `None`: `background` shows there.
    pub ground: Option<[f32; 4]>,
}

/// Sunlight for [`Style::sun`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunLight {
    /// Unit vector toward the sun, world axes (Z up). Below the horizon (`z <= 0`) there is
    /// no direct light.
    pub direction: DVec3,
    /// Share of a material's color that direct sunlight adds on a face square to it, 0..=1.
    pub light: f32,
    /// Share of a material's color without direct sunlight, 0..=1.
    pub dark: f32,
    /// Faces cast shadows (`docs/specs/m5-render-shadows.md`).
    pub shadows: bool,
    /// Shadows also fall on the ground (z = 0) where there is no face.
    pub on_ground: bool,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            background: [0.94, 0.95, 0.96, 1.0],
            default_face: [0.85, 0.85, 0.85, 1.0],
            default_back: None,
            default_line: [0.0, 0.0, 0.0, 1.0],
            sun: None,
            sky: None,
            ground: None,
        }
    }
}

/// A line segment drawn with the scene, depth-tested against its faces and lines
/// (`docs/specs/m4-axes-depth.md`, `docs/specs/m4-axes-screen.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtraLine {
    pub a: DVec3,
    pub b: DVec3,
    /// sRGB RGBA 0..1.
    pub color: [f32; 4],
    /// Width on screen in target pixels, the same all along the line.
    pub width_px: f32,
    /// `Some([on, off])`: dashes `on` target pixels long with gaps `off` long, measured on
    /// screen from `a`. `None`: solid.
    pub dash_px: Option<[f32; 2]>,
}

#[derive(Debug)]
pub enum RenderError {
    /// No usable adapter or device (for headless use: no Vulkan driver, e.g. lavapipe).
    NoDevice(String),
    /// Reading back the rendered image failed.
    Readback(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::NoDevice(msg) => write!(f, "no GPU device: {msg}"),
            RenderError::Readback(msg) => write!(f, "readback failed: {msg}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Number of samples used when the adapter supports 4x MSAA for the target formats.
const SAMPLE_COUNT: u32 = 4;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Shadow-map resolution on each side, for each cascade.
pub const SHADOW_SIZE: u32 = 2048;
/// Most cascades [`shadow_cascades`] returns.
pub const SHADOW_CASCADES: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    forward: [f32; 4],
    sun_dir: [f32; 4],
    sun_params: [f32; 4],
    background: [f32; 4],
    sky: [f32; 4],
    ground_color: [f32; 4],
    horizon: [f32; 4],
    parallel: u32,
    _pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ShadowUniform {
    light_view_proj: [[[f32; 4]; 4]; SHADOW_CASCADES],
    far: [f32; 4],
    texel: [f32; 4],
    bias: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MaterialUniform {
    color: [f32; 4],
    opacity: f32,
    unlit: u32,
    has_texture: u32,
    _pad: u32,
}

#[derive(Clone, Copy)]
struct GpuMaterial {
    color: [f32; 4],
    opacity: f32,
    unlit: bool,
    texture: Option<usize>,
}

struct LoadedTexture {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    has_alpha: bool,
}

struct CachedTexture {
    texture: Arc<LoadedTexture>,
    modified: Option<SystemTime>,
    len: u64,
}

struct GpuBatch {
    vertex_buffer: wgpu::Buffer,
    index_buffer: Option<wgpu::Buffer>,
    index_count: u32,
    vertex_count: u32,
    center: DVec3,
    transparent: bool,
    material: Option<GpuMaterial>,
}

/// Pipelines and shared GPU state. One per device.
pub struct Renderer {
    camera_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    shadow_layout: wgpu::BindGroupLayout,
    opaque_pipeline: wgpu::RenderPipeline,
    opaque_back_pipeline: wgpu::RenderPipeline,
    transparent_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    extra_line_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    ground_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    shadow_sampler: wgpu::Sampler,
    white_view: wgpu::TextureView,
    _white_texture: wgpu::Texture,
    fallback_shadow_view: wgpu::TextureView,
    _fallback_shadow_texture: wgpu::Texture,
    shadow_map: Mutex<Option<wgpu::Texture>>,
    textures: Mutex<HashMap<PathBuf, CachedTexture>>,
    texture_loads: AtomicUsize,
}

/// A scene uploaded to the GPU.
pub struct GpuScene {
    /// One line per texture that could not be loaded; those materials fall back to
    /// their color.
    pub warnings: Vec<String>,
    /// Center and radius of the scene's bounding sphere, if the scene isn't empty.
    pub sphere: Option<(glam::DVec3, f64)>,
    bounds: Option<Aabb>,
    batches: Vec<GpuBatch>,
    lines: Vec<GpuBatch>,
    textures: Vec<Arc<LoadedTexture>>,
}

/// An offscreen color + depth target that the renderer draws into.
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    /// Color texture in [`COLOR_FORMAT`], usable as a texture binding and copy source.
    pub color: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    /// A view of `color` in [`DISPLAY_FORMAT`], for handing to egui.
    pub display_view: wgpu::TextureView,
    msaa_view: Option<wgpu::TextureView>,
    _msaa_color: Option<wgpu::Texture>,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_color(c: [f32; 4]) -> [f32; 4] {
    [
        srgb_to_linear(c[0]),
        srgb_to_linear(c[1]),
        srgb_to_linear(c[2]),
        c[3],
    ]
}

fn create_buffer_init(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage,
    })
}
