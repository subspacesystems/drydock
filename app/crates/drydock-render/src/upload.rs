// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_dae::FlatScene;
use std::sync::atomic::Ordering;

impl Renderer {
    /// How many times this renderer has tried to read a texture image file (decoded or
    /// failed). Uploads reuse textures already loaded from an unchanged file. Behaviour:
    /// `docs/specs/m4-fix-refresh-speed.md`.
    pub fn texture_loads(&self) -> usize {
        self.texture_loads.load(Ordering::Relaxed)
    }

    /// Upload geometry, and load and upload each material's texture.
    pub fn upload(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &FlatScene,
    ) -> GpuScene {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self._white_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[255, 255, 255, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let mut warnings = Vec::new();
        let mut textures = Vec::new();
        let mut material_textures = vec![None; scene.materials.len()];
        let mut cache = self
            .textures
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Paths tried by this upload: `Some` index for a texture, `None` for a failure.
        let mut loaded: HashMap<PathBuf, Option<usize>> = HashMap::new();

        for (index, material) in scene.materials.iter().enumerate() {
            let Some(path) = &material.texture else {
                continue;
            };
            if let Some(existing) = loaded.get(path) {
                material_textures[index] = *existing;
                continue;
            }
            let metadata = std::fs::metadata(path).ok();
            let cached = metadata.as_ref().and_then(|metadata| {
                let entry = cache.get(path)?;
                let modified = metadata.modified().ok();
                let len = metadata.len();
                (entry.modified == modified && entry.len == len).then(|| Arc::clone(&entry.texture))
            });
            if let Some(texture) = cached {
                let texture_index = textures.len();
                textures.push(texture);
                loaded.insert(path.clone(), Some(texture_index));
                material_textures[index] = Some(texture_index);
                continue;
            }
            self.texture_loads.fetch_add(1, Ordering::Relaxed);
            match load_texture(device, queue, path) {
                Ok(texture) => {
                    let texture = Arc::new(texture);
                    let texture_index = textures.len();
                    textures.push(Arc::clone(&texture));
                    if let Some(metadata) = metadata {
                        cache.insert(
                            path.clone(),
                            CachedTexture {
                                texture,
                                modified: metadata.modified().ok(),
                                len: metadata.len(),
                            },
                        );
                    }
                    loaded.insert(path.clone(), Some(texture_index));
                    material_textures[index] = Some(texture_index);
                }
                Err(reason) => {
                    warnings.push(format!("{}: {reason}", path.display()));
                    loaded.insert(path.clone(), None);
                }
            }
        }

        let mut batches = Vec::new();
        for batch in &scene.batches {
            if batch.indices.is_empty() || batch.positions.is_empty() {
                continue;
            }
            let texture = batch
                .material
                .and_then(|index| material_textures.get(index).copied().flatten());
            let material = batch.material.and_then(|index| {
                scene.materials.get(index).map(|m| GpuMaterial {
                    color: linear_color(m.color),
                    opacity: m.opacity,
                    unlit: m.unlit,
                    texture,
                })
            });
            let transparent = material.is_some_and(|m| {
                let texture_alpha = m
                    .texture
                    .and_then(|index| textures.get(index))
                    .is_some_and(|texture| texture.has_alpha);
                m.opacity < 1.0 || texture_alpha
            });
            let vertices = build_vertices(batch);
            let vertex_buffer = create_buffer_init(
                device,
                "drydock-render vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            );
            let index_buffer = create_buffer_init(
                device,
                "drydock-render indices",
                bytemuck::cast_slice(&batch.indices),
                wgpu::BufferUsages::INDEX,
            );
            batches.push(GpuBatch {
                vertex_buffer,
                index_buffer: Some(index_buffer),
                index_count: batch.indices.len() as u32,
                vertex_count: vertices.len() as u32,
                center: batch_center(&batch.positions),
                transparent,
                material,
            });
        }

        let mut lines = Vec::new();
        for line in &scene.lines {
            if line.positions.is_empty() {
                continue;
            }
            let material = line.material.and_then(|index| {
                scene.materials.get(index).map(|m| GpuMaterial {
                    color: linear_color(m.color),
                    opacity: m.opacity,
                    unlit: true,
                    texture: None,
                })
            });
            let vertices: Vec<Vertex> = line
                .positions
                .iter()
                .map(|position| Vertex {
                    position: *position,
                    normal: [0.0; 3],
                    uv: [0.0; 2],
                })
                .collect();
            let vertex_buffer = create_buffer_init(
                device,
                "drydock-render line vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            );
            lines.push(GpuBatch {
                vertex_buffer,
                index_buffer: None,
                index_count: 0,
                vertex_count: vertices.len() as u32,
                center: batch_center(&line.positions),
                transparent: false,
                material,
            });
        }

        GpuScene {
            warnings,
            sphere: sphere_from_bounds(scene.bounds),
            bounds: scene.bounds,
            batches,
            lines,
            textures,
        }
    }
}

fn build_vertices(batch: &drydock_dae::Batch) -> Vec<Vertex> {
    batch
        .positions
        .iter()
        .enumerate()
        .map(|(index, position)| Vertex {
            position: *position,
            normal: batch.normals.get(index).copied().unwrap_or([0.0, 0.0, 1.0]),
            uv: batch.texcoords.get(index).copied().unwrap_or([0.0, 0.0]),
        })
        .collect()
}

fn batch_center(positions: &[[f32; 3]]) -> DVec3 {
    let mut min = DVec3::splat(f64::MAX);
    let mut max = DVec3::splat(f64::MIN);
    for p in positions {
        let p = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        min = min.min(p);
        max = max.max(p);
    }
    (min + max) * 0.5
}

fn sphere_from_bounds(bounds: Option<Aabb>) -> Option<(DVec3, f64)> {
    bounds.map(|bounds| {
        let min = DVec3::new(
            bounds.min[0] as f64,
            bounds.min[1] as f64,
            bounds.min[2] as f64,
        );
        let max = DVec3::new(
            bounds.max[0] as f64,
            bounds.max[1] as f64,
            bounds.max[2] as f64,
        );
        ((min + max) * 0.5, (max - min).length() * 0.5)
    })
}

fn load_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    path: &std::path::Path,
) -> Result<LoadedTexture, String> {
    let image = image::open(path)
        .map_err(|error| error.to_string())?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let scale = if width > MAX_TEXTURE_SIZE || height > MAX_TEXTURE_SIZE {
        MAX_TEXTURE_SIZE as f64 / width.max(height) as f64
    } else {
        1.0
    };
    let width = ((width as f64 * scale).round() as u32).max(1);
    let height = ((height as f64 * scale).round() as u32).max(1);
    let image = if scale < 1.0 {
        image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let has_alpha = image.pixels().any(|pixel| pixel.0[3] < 255);
    let mip_level_count = 32 - width.max(height).leading_zeros();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("drydock-render texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for level in 0..mip_level_count {
        let level_width = (width >> level).max(1);
        let level_height = (height >> level).max(1);
        let pixels = if level == 0 {
            image.clone()
        } else {
            image::imageops::resize(
                &image,
                level_width,
                level_height,
                image::imageops::FilterType::Triangle,
            )
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(level_width * 4),
                rows_per_image: Some(level_height),
            },
            wgpu::Extent3d {
                width: level_width,
                height: level_height,
                depth_or_array_layers: 1,
            },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Ok(LoadedTexture {
        _texture: texture,
        view,
        has_alpha,
    })
}
