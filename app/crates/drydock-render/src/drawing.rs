// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_view::{Camera, Projection};
use glam::DVec2;

impl Renderer {
    /// Draw `scene` from `camera` into `target`.
    pub fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &Viewport,
        scene: &GpuScene,
        camera: &Camera,
        style: &Style,
    ) {
        self.render_with_lines(device, queue, target, scene, camera, style, &[]);
    }

    /// Like [`Renderer::render`], plus `extra` lines drawn in the same pass.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_lines(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &Viewport,
        scene: &GpuScene,
        camera: &Camera,
        style: &Style,
        extra: &[ExtraLine],
    ) {
        let aspect = target.width as f64 / target.height as f64;
        let view = camera.view_matrix();
        let projection = camera.projection_matrix(aspect, scene.sphere);
        let view_proj = (projection * view).as_mat4();
        let (forward, _, up) = camera.basis();
        let eye = camera.eye();
        let background = linear_color(style.background);
        let sky = style.sky.map(linear_color);
        let ground_color = style.ground.map(linear_color);
        let horizon = [
            forward.z as f32,
            ((camera.fov_y / 2.0).tan() * up.z) as f32,
            0.0,
            0.0,
        ];
        let sun = style.sun;
        let sun_dir = sun
            .map(|sun| {
                let length = sun.direction.length();
                if sun.direction.is_finite() && length > 1e-9 {
                    sun.direction / length
                } else {
                    DVec3::ZERO
                }
            })
            .unwrap_or(DVec3::ZERO);
        let sun_enabled = sun.is_some();
        let sun_light = sun.map_or(0.0, |sun| sun.light);
        let sun_dark = sun.map_or(0.0, |sun| sun.dark);
        let shadows_on =
            sun.is_some_and(|sun| sun.shadows) && sun_dir.z > 0.0 && scene.bounds.is_some();
        let draw_ground = shadows_on && sun.is_some_and(|sun| sun.on_ground);
        let ground_factor = if sun_dir.z > 0.0 {
            let direct = (sun_dark + sun_light * sun_dir.z as f32).min(1.0);
            if direct > 1e-6 {
                (sun_dark / direct).min(1.0)
            } else {
                1.0
            }
        } else {
            1.0
        };
        let camera_uniform = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: (projection * view).inverse().as_mat4().to_cols_array_2d(),
            eye: [eye.x as f32, eye.y as f32, eye.z as f32, 1.0],
            forward: [forward.x as f32, forward.y as f32, forward.z as f32, 0.0],
            sun_dir: [
                sun_dir.x as f32,
                sun_dir.y as f32,
                sun_dir.z as f32,
                f32::from(sun_enabled),
            ],
            sun_params: [sun_light, sun_dark, ground_factor, 0.0],
            background,
            sky: sky.map_or([0.0; 4], |c| [c[0], c[1], c[2], 1.0]),
            ground_color: ground_color.map_or([0.0; 4], |c| [c[0], c[1], c[2], 1.0]),
            horizon,
            parallel: u32::from(camera.projection == Projection::Parallel),
            _pad: [0; 3],
        };
        let camera_buffer = create_buffer_init(
            device,
            "drydock-render camera",
            bytemuck::bytes_of(&camera_uniform),
            wgpu::BufferUsages::UNIFORM,
        );
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("drydock-render camera"),
            layout: &self.camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let cascades = if shadows_on {
            shadow_cascades(camera, aspect, scene.bounds.unwrap(), sun_dir, draw_ground)
        } else {
            Vec::new()
        };
        let shadows_on = shadows_on && !cascades.is_empty();
        let draw_ground = draw_ground && shadows_on;
        let shadow_setup = if shadows_on {
            let texture = self.shadow_texture(device);
            let array_view = texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("drydock-render shadow array"),
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                array_layer_count: Some(SHADOW_CASCADES as u32),
                ..Default::default()
            });
            let (region_min, region_max) =
                shadow_region(scene.bounds.unwrap(), sun_dir, draw_ground);
            let mut nearest_sun = f64::NEG_INFINITY;
            let mut farthest_sun = f64::INFINITY;
            for x in [region_min.x, region_max.x] {
                for y in [region_min.y, region_max.y] {
                    for z in [region_min.z, region_max.z] {
                        let along = DVec3::new(x, y, z).dot(sun_dir);
                        nearest_sun = nearest_sun.max(along);
                        farthest_sun = farthest_sun.min(along);
                    }
                }
            }
            let sun_range = (nearest_sun - farthest_sun).max(1e-9);
            let mut uniform = ShadowUniform {
                light_view_proj: [glam::DMat4::IDENTITY.as_mat4().to_cols_array_2d();
                    SHADOW_CASCADES],
                far: [0.0; 4],
                texel: [0.0; 4],
                bias: [0.0; 4],
                params: [2.0 / SHADOW_SIZE as f32, 0.0, 1.0, cascades.len() as f32],
            };
            for (index, cascade) in cascades.iter().enumerate() {
                uniform.light_view_proj[index] =
                    cascade.light_view_proj.as_mat4().to_cols_array_2d();
                uniform.far[index] = cascade.far as f32;
                uniform.texel[index] = cascade.texel as f32;
                uniform.bias[index] = (1.5 * cascade.texel / sun_range) as f32;
            }
            Some((texture, array_view, uniform))
        } else {
            None
        };
        let color_attachment = wgpu::RenderPassColorAttachment {
            view: target.msaa_view.as_ref().unwrap_or(&target.color_view),
            depth_slice: None,
            resolve_target: target.msaa_view.as_ref().map(|_| &target.color_view),
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: background[0] as f64,
                    g: background[1] as f64,
                    b: background[2] as f64,
                    a: style.background[3] as f64,
                }),
                store: wgpu::StoreOp::Store,
            },
        };
        let depth_attachment = wgpu::RenderPassDepthStencilAttachment {
            view: &target.depth_view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        let extra: Vec<ExtraLine> = extra
            .iter()
            .copied()
            .filter(|line| {
                line.a.is_finite()
                    && line.b.is_finite()
                    && line.a != line.b
                    && line.width_px.is_finite()
                    && line.width_px > 0.0
            })
            .collect();
        let (extra_vertices, extra_ranges) = extra_line_geometry(
            &extra,
            camera,
            &(projection * view),
            target.width,
            target.height,
        );
        let extra_buffer = (!extra_vertices.is_empty()).then(|| {
            create_buffer_init(
                device,
                "drydock-render extra line vertices",
                bytemuck::cast_slice(&extra_vertices),
                wgpu::BufferUsages::VERTEX,
            )
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("drydock-render"),
        });
        if let Some((texture, _, _)) = &shadow_setup {
            for (index, cascade) in cascades.iter().enumerate() {
                let layer_view = texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("drydock-render shadow layer"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: index as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                });
                let light_camera = CameraUniform {
                    view_proj: cascade.light_view_proj.as_mat4().to_cols_array_2d(),
                    inv_view_proj: cascade
                        .light_view_proj
                        .inverse()
                        .as_mat4()
                        .to_cols_array_2d(),
                    eye: [0.0; 4],
                    forward: [sun_dir.x as f32, sun_dir.y as f32, sun_dir.z as f32, 0.0],
                    sun_dir: [0.0; 4],
                    sun_params: [0.0; 4],
                    background: [0.0; 4],
                    sky: [0.0; 4],
                    ground_color: [0.0; 4],
                    horizon: [0.0; 4],
                    parallel: 1,
                    _pad: [0; 3],
                };
                let light_buffer = create_buffer_init(
                    device,
                    "drydock-render light camera",
                    bytemuck::bytes_of(&light_camera),
                    wgpu::BufferUsages::UNIFORM,
                );
                let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("drydock-render light camera"),
                    layout: &self.camera_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: light_buffer.as_entire_binding(),
                    }],
                });
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("drydock-render shadow map"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &layer_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &light_bind_group, &[]);
                pass.set_pipeline(&self.shadow_pipeline);
                for batch in &scene.batches {
                    pass.set_vertex_buffer(0, batch.vertex_buffer.slice(..));
                    if let Some(index_buffer) = &batch.index_buffer {
                        pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..batch.index_count, 0, 0..1);
                    } else {
                        pass.draw(0..batch.vertex_count, 0..1);
                    }
                }
            }
        }
        let fallback_shadow_uniform = ShadowUniform {
            light_view_proj: [glam::DMat4::IDENTITY.as_mat4().to_cols_array_2d(); SHADOW_CASCADES],
            far: [0.0; 4],
            texel: [0.0; 4],
            bias: [0.0; 4],
            params: [0.0; 4],
        };
        let (shadow_view, shadow_uniform) = match &shadow_setup {
            Some((_, view, uniform)) => (view, *uniform),
            None => (&self.fallback_shadow_view, fallback_shadow_uniform),
        };
        let shadow_bind_group = self.shadow_bind_group(device, shadow_view, &shadow_uniform);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("drydock-render"),
                color_attachments: &[Some(color_attachment)],
                depth_stencil_attachment: Some(depth_attachment),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &camera_bind_group, &[]);
            pass.set_bind_group(2, &shadow_bind_group, &[]);

            if style.sky.is_some() || style.ground.is_some() {
                let sky_material = self.material_bind_group(
                    device,
                    scene,
                    GpuMaterial {
                        color: [1.0; 4],
                        opacity: 1.0,
                        unlit: true,
                        texture: None,
                    },
                );
                pass.set_pipeline(&self.sky_pipeline);
                pass.set_bind_group(1, &sky_material, &[]);
                pass.draw(0..3, 0..1);
            }

            if draw_ground {
                pass.set_pipeline(&self.ground_pipeline);
                let ground_material = self.material_bind_group(
                    device,
                    scene,
                    GpuMaterial {
                        color: [1.0; 4],
                        opacity: 1.0,
                        unlit: true,
                        texture: None,
                    },
                );
                pass.set_bind_group(1, &ground_material, &[]);
                pass.draw(0..3, 0..1);
            }

            pass.set_pipeline(&self.opaque_pipeline);
            for batch in scene.batches.iter().filter(|batch| !batch.transparent) {
                let material = batch.material.unwrap_or_else(|| GpuMaterial {
                    color: linear_color(style.default_face),
                    opacity: style.default_face[3],
                    unlit: false,
                    texture: None,
                });
                self.draw(device, &mut pass, scene, batch, material);
            }

            pass.set_pipeline(&self.opaque_back_pipeline);
            let back = style.default_back.unwrap_or(style.default_face);
            for batch in scene.batches.iter().filter(|batch| !batch.transparent) {
                let material = batch.material.unwrap_or_else(|| GpuMaterial {
                    color: linear_color(back),
                    opacity: back[3],
                    unlit: false,
                    texture: None,
                });
                self.draw(device, &mut pass, scene, batch, material);
            }

            pass.set_pipeline(&self.line_pipeline);
            for batch in &scene.lines {
                let material = batch.material.unwrap_or_else(|| GpuMaterial {
                    color: linear_color(style.default_line),
                    opacity: style.default_line[3],
                    unlit: true,
                    texture: None,
                });
                self.draw(device, &mut pass, scene, batch, material);
            }

            if let Some(extra_buffer) = &extra_buffer {
                pass.set_pipeline(&self.extra_line_pipeline);
                pass.set_vertex_buffer(0, extra_buffer.slice(..));
                let mut start = 0;
                while start < extra.len() {
                    let color = extra[start].color;
                    let mut end = start + 1;
                    while end < extra.len() && extra[end].color == color {
                        end += 1;
                    }
                    let material = GpuMaterial {
                        color: linear_color(color),
                        opacity: color[3],
                        unlit: true,
                        texture: None,
                    };
                    let bind_group = self.material_bind_group(device, scene, material);
                    pass.set_bind_group(1, &bind_group, &[]);
                    let first = extra_ranges[start].0;
                    let last = extra_ranges[end - 1].1;
                    if last > first {
                        pass.draw(first..last, 0..1);
                    }
                    start = end;
                }
            }

            pass.set_pipeline(&self.transparent_pipeline);
            let mut transparent: Vec<&GpuBatch> = scene
                .batches
                .iter()
                .filter(|batch| batch.transparent)
                .collect();
            transparent.sort_by(|a, b| {
                let da = (a.center - eye).length();
                let db = (b.center - eye).length();
                db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
            });
            for batch in transparent {
                let material = batch.material.unwrap_or_else(|| GpuMaterial {
                    color: linear_color(style.default_face),
                    opacity: style.default_face[3],
                    unlit: false,
                    texture: None,
                });
                self.draw(device, &mut pass, scene, batch, material);
            }
        }
        queue.submit(Some(encoder.finish()));
    }

    fn material_bind_group(
        &self,
        device: &wgpu::Device,
        scene: &GpuScene,
        material: GpuMaterial,
    ) -> wgpu::BindGroup {
        let uniform = MaterialUniform {
            color: material.color,
            opacity: material.opacity,
            unlit: u32::from(material.unlit),
            has_texture: u32::from(material.texture.is_some()),
            _pad: 0,
        };
        let uniform_buffer = create_buffer_init(
            device,
            "drydock-render material",
            bytemuck::bytes_of(&uniform),
            wgpu::BufferUsages::UNIFORM,
        );
        let texture_view = material
            .texture
            .and_then(|index| scene.textures.get(index))
            .map_or(&self.white_view, |texture| &texture.view);
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("drydock-render material"),
            layout: &self.material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    fn draw(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        scene: &GpuScene,
        batch: &GpuBatch,
        material: GpuMaterial,
    ) {
        let bind_group = self.material_bind_group(device, scene, material);
        pass.set_bind_group(1, &bind_group, &[]);
        pass.set_vertex_buffer(0, batch.vertex_buffer.slice(..));
        if let Some(index_buffer) = &batch.index_buffer {
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..batch.index_count, 0, 0..1);
        } else {
            pass.draw(0..batch.vertex_count, 0..1);
        }
    }
}

fn screen_fraction_to_param(f: f64, w0: f64, w1: f64) -> f64 {
    if (w0 - w1).abs() <= 1e-30 {
        f
    } else {
        (f / w1) / ((1.0 - f) / w0 + f / w1)
    }
}

/// Build screen-sized quads for `extra` lines, splitting them where the clip depth leaves
/// the [0, w] range and cutting dashes on the CPU. Returns the vertices and, per line,
/// the vertex range it occupies.
fn extra_line_geometry(
    extra: &[ExtraLine],
    camera: &Camera,
    view_proj: &glam::DMat4,
    width: u32,
    height: u32,
) -> (Vec<Vertex>, Vec<(u32, u32)>) {
    const MAX_DASHES: usize = 65_536;
    let world_per_pixel = 2.0 * (camera.fov_y * 0.5).tan() / f64::from(height);
    let (forward, right, _) = camera.basis();
    let eye = camera.eye();
    let parallel = camera.projection == Projection::Parallel;
    // Stop a little in front of the eye so the projection never divides by zero.
    let w_min = (camera.distance.abs() * 1e-4).max(1e-9);
    let (width, height) = (f64::from(width), f64::from(height));
    let mut vertices = Vec::new();
    let mut ranges = Vec::with_capacity(extra.len());

    for line in extra {
        let start = vertices.len() as u32;
        let (a, b) = (line.a, line.b);
        let ca = *view_proj * glam::DVec4::new(a.x, a.y, a.z, 1.0);
        let cb = *view_proj * glam::DVec4::new(b.x, b.y, b.z, 1.0);
        let dw = cb.w - ca.w;
        let dz = cb.z - ca.z;

        let (t0, t1) = if parallel {
            (0.0, 1.0)
        } else {
            let (mut lo, mut hi): (f64, f64) = (0.0, 1.0);
            if dw.abs() <= 1e-30 {
                if ca.w <= w_min {
                    ranges.push((start, start));
                    continue;
                }
            } else {
                let t = (w_min - ca.w) / dw;
                if dw > 0.0 {
                    lo = lo.max(t);
                } else {
                    hi = hi.min(t);
                }
            }
            if hi <= lo {
                ranges.push((start, start));
                continue;
            }
            (lo, hi)
        };

        let direction = (b - a).normalize();
        let mut side = if parallel {
            direction.cross(forward)
        } else {
            direction.cross((a + b) * 0.5 - eye)
        };
        if side.length_squared() <= 1e-24 {
            side = direction.cross(right);
        }
        if side.length_squared() <= 1e-24 {
            side = DVec3::Z;
        }
        let side = side.normalize();
        let half_width = f64::from(line.width_px) * 0.5;

        let screen_at = |t: f64| -> DVec2 {
            let clip = ca + (cb - ca) * t;
            DVec2::new(
                (clip.x / clip.w + 1.0) * 0.5 * width,
                (1.0 - clip.y / clip.w) * 0.5 * height,
            )
        };

        // Parameters where the clip depth crosses the near plane (z = 0) or the far
        // plane (z = w). Each piece on one side keeps the shader's clamp exact.
        let mut cuts = vec![t0, t1];
        if dz.abs() > 1e-30 {
            let t = -ca.z / dz;
            if t > t0 && t < t1 {
                cuts.push(t);
            }
        }
        let depth_span = dz - dw;
        if depth_span.abs() > 1e-30 {
            let t = (ca.w - ca.z) / depth_span;
            if t > t0 && t < t1 {
                cuts.push(t);
            }
        }
        cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        cuts.dedup_by(|x, y| (*x - *y).abs() <= 1e-12);

        let dash = line.dash_px.and_then(|[on, off]| {
            (on.is_finite() && off.is_finite() && on > 0.0 && off > 0.0)
                .then_some((f64::from(on), f64::from(off)))
        });
        let mut spans: Vec<(f64, f64)> = Vec::new();
        match dash {
            None => spans.push((t0, t1)),
            Some((on, off)) => {
                let length = screen_at(t0).distance(screen_at(t1));
                if !length.is_finite() || length <= 1e-9 {
                    spans.push((t0, t1));
                } else {
                    let w0 = ca.w + dw * t0;
                    let w1 = ca.w + dw * t1;
                    let span = t1 - t0;
                    let mut k = 0;
                    while k < MAX_DASHES {
                        let start_px = k as f64 * (on + off);
                        if start_px >= length {
                            break;
                        }
                        let f0 = start_px / length;
                        let f1 = ((start_px + on) / length).min(1.0);
                        let u0 = screen_fraction_to_param(f0, w0, w1);
                        let u1 = screen_fraction_to_param(f1, w0, w1);
                        let (ta, tb) = (t0 + u0 * span, t0 + u1 * span);
                        if tb > ta {
                            spans.push((ta, tb));
                        }
                        k += 1;
                    }
                }
            }
        }

        for (ta, tb) in spans {
            let mut bounds = vec![ta, tb];
            bounds.extend(cuts.iter().copied().filter(|c| *c > ta && *c < tb));
            bounds.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            for pair in bounds.windows(2) {
                let (u0, u1) = (pair[0], pair[1]);
                if u1 - u0 <= 1e-12 {
                    continue;
                }
                let p0 = a + (b - a) * u0;
                let p1 = a + (b - a) * u1;
                let d0 = if parallel {
                    camera.distance.abs()
                } else {
                    ca.w + dw * u0
                };
                let d1 = if parallel {
                    camera.distance.abs()
                } else {
                    ca.w + dw * u1
                };
                if d0 <= 0.0 || d1 <= 0.0 {
                    continue;
                }
                let o0 = side * (world_per_pixel * d0 * half_width);
                let o1 = side * (world_per_pixel * d1 * half_width);
                for position in [p0 + o0, p0 - o0, p1 - o1, p0 + o0, p1 - o1, p1 + o1] {
                    vertices.push(Vertex {
                        position: [position.x as f32, position.y as f32, position.z as f32],
                        normal: [0.0; 3],
                        uv: [0.0; 2],
                    });
                }
            }
        }
        ranges.push((start, vertices.len() as u32));
    }
    (vertices, ranges)
}
