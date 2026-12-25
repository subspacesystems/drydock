// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What the speed example times, and how (`docs/specs/m17-bench.md`).

use std::hint::black_box;
use std::time::{Duration, Instant};

use drydock::document::Document;
use drydock::editor::SNAP_RADIUS_PX;
use drydock::fit_check::display_scene;
use drydock_dae::RestView;
use drydock_kernel::editpath::EditPath;
use drydock_kernel::infer::{Probe, infer_in, ray_face_in};
use drydock_kernel::model::{BodyId, Model, ModelEdit, UndoStack};
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::Unit;
use drydock_render::Renderer;
use glam::DVec3;

use crate::models::{Hover, Size, camera_view, long_line, placed, probe, short_line, stacked};

/// Overhang angle for the tint case, degrees.
const OVERHANG_DEGREES: f64 = 45.0;

/// The samples of one case, in the order they were taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    pub name: String,
    pub samples: Vec<Duration>,
}

impl Timing {
    /// The middle sample; with an even number, the mean of the middle two. Zero without samples.
    pub fn median(&self) -> Duration {
        if self.samples.is_empty() {
            return Duration::ZERO;
        }
        let mut sorted = self.samples.clone();
        sorted.sort_unstable();
        let mid = sorted.len() / 2;
        if sorted.len() % 2 == 1 {
            sorted[mid]
        } else {
            (sorted[mid - 1] + sorted[mid]) / 2
        }
    }

    /// The fastest sample. Zero without samples.
    pub fn fastest(&self) -> Duration {
        self.samples.iter().min().copied().unwrap_or(Duration::ZERO)
    }

    /// The slowest sample. Zero without samples.
    pub fn slowest(&self) -> Duration {
        self.samples.iter().max().copied().unwrap_or(Duration::ZERO)
    }
}

/// Times `run` `samples` times, after one untimed round. Each round gets a fresh `setup()`;
/// making it, and dropping it and what `run` returns, are not timed.
pub fn measure<S, R>(
    name: &str,
    samples: usize,
    mut setup: impl FnMut() -> S,
    mut run: impl FnMut(&mut S) -> R,
) -> Timing {
    // One untimed round, so nothing cold (caches, allocators) lands in the samples.
    let mut state = setup();
    drop(black_box(run(&mut state)));
    drop(state);
    let mut taken = Vec::with_capacity(samples);
    for _ in 0..samples {
        let mut state = setup();
        let start = Instant::now();
        let result = run(&mut state);
        let elapsed = start.elapsed();
        // Making, using and dropping the state and the result stay outside the clock.
        drop(black_box(result));
        drop(state);
        taken.push(elapsed);
    }
    Timing {
        name: name.to_string(),
        samples: taken,
    }
}

/// The hover's name in a case name, in full (`infer stacked edge`).
fn hover_word(hover: Hover) -> &'static str {
    match hover {
        Hover::Corner => "corner",
        Hover::Edge => "edge",
        Hover::Face => "face",
        Hover::Ground => "ground",
    }
}

/// Inference on hover, through `infer_in` at the root path as the app calls it.
pub fn infer_timings(size: &Size, samples: usize) -> Vec<Timing> {
    let stacked = stacked(size);
    let placed = placed(size);
    let mut timings = Vec::new();
    for (name, base) in [("stacked", &stacked), ("placed", &placed)] {
        for hover in Hover::ALL {
            let probe = probe(hover, size);
            timings.push(measure(
                &format!("infer {name} {}", hover_word(hover)),
                samples,
                || {
                    let model = base.clone();
                    // Warm the flattened copy's cache, so the samples only time inference.
                    infer_in(&model, &EditPath::root(), true, &probe);
                    model
                },
                |model| black_box(infer_in(model, &EditPath::root(), true, &probe)),
            ));
        }
        // A fresh clone has a new cache key, so this includes the flattening.
        let corner = probe(Hover::Corner, size);
        timings.push(measure(
            &format!("infer {name} first"),
            samples,
            || base.clone(),
            |model| black_box(infer_in(model, &EditPath::root(), true, &corner)),
        ));
    }
    for (name, base) in [("stacked", &stacked), ("placed", &placed)] {
        for (word, parallel) in [("perspective", false), ("parallel", true)] {
            let (view, cursor) = camera_view(size, parallel);
            let projector = view.projector();
            let project = |p: DVec3| projector.project(p);
            let (origin, dir) = view.ray(cursor);
            let centers: [DVec3; 0] = [];
            let probe = Probe {
                cursor,
                origin,
                dir,
                parallel,
                project: &project,
                radius: SNAP_RADIUS_PX,
                anchor: None,
                axes: [DVec3::X, DVec3::Y, DVec3::Z],
                centers: &centers,
                lock: None,
            };
            timings.push(measure(
                &format!("infer {name} {word}"),
                samples,
                || {
                    let model = base.clone();
                    infer_in(&model, &EditPath::root(), true, &probe);
                    model
                },
                |model| black_box(infer_in(model, &EditPath::root(), true, &probe)),
            ));
        }
    }
    timings
}

/// Drawing one line into the stack: the kernel's `add_edge` alone, and the whole tool step
/// (`draw_segments`, which also validates).
pub fn draw_timings(size: &Size, samples: usize) -> Vec<Timing> {
    let stacked = stacked(size);
    let mut timings = Vec::new();
    for (line, word) in [(short_line(size), "short"), (long_line(size), "long")] {
        timings.push(measure(
            &format!("add_edge {word}"),
            samples,
            || stacked.clone(),
            |model| {
                let mut log = ModelEdit::new();
                let result = model.edit_geometry(BodyId::Root, &mut log, |ctx, edit| {
                    ctx.add_edge(line.0, line.1, edit)
                });
                black_box(result)
            },
        ));
        timings.push(measure(
            &format!("draw_segments {word}"),
            samples,
            || (stacked.clone(), UndoStack::new()),
            |(model, undo)| {
                let mut target = Target {
                    model,
                    body: BodyId::Root,
                    undo,
                    unit: Unit::Meter,
                };
                black_box(draw_segments(&mut target, &[line], "Line"))
            },
        ));
    }
    timings
}

/// A device for the upload case.
pub struct Gpu {
    pub adapter: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

impl Gpu {
    /// The default adapter; `None` when there is none, or it gives no device.
    pub fn open() -> Option<Gpu> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .ok()?;
        let name = adapter.get_info().name;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        let renderer = Renderer::new(&device);
        Some(Gpu {
            adapter: name,
            device,
            queue,
            renderer,
        })
    }

    /// Hands pending uploads to the device and waits, so buffers don't pile up.
    fn drain(&self) {
        self.queue.submit([]);
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

/// What the app does to the scene after an edit: rebuild it, tint it when overhangs are on,
/// upload it. Without `gpu` there is no upload case.
pub fn scene_timings(size: &Size, samples: usize, gpu: Option<&Gpu>) -> Vec<Timing> {
    let model = placed(size);
    let rebuild = |document: &mut Document| {
        document.refresh_editing(&EditPath::root(), RestView::Faded);
        black_box(())
    };
    let mut timings = vec![measure(
        "scene rebuild",
        samples,
        || document(model.clone()),
        rebuild,
    )];
    timings.push(measure(
        "scene tint",
        samples,
        || {
            let mut document = document(model.clone());
            rebuild(&mut document);
            document
        },
        |document| {
            // `into_owned` moves the tinted scene out; overhangs are on, so it is already owned.
            black_box(display_scene(&document.scene, Some(OVERHANG_DEGREES), None).into_owned())
        },
    ));
    if let Some(gpu) = gpu {
        timings.push(measure(
            "scene upload",
            samples,
            || {
                // Hand pending uploads to the device, so buffers don't pile up over rounds.
                gpu.drain();
                let mut document = document(model.clone());
                rebuild(&mut document);
                document
            },
            |document| {
                black_box(
                    gpu.renderer
                        .upload(&gpu.device, &gpu.queue, &document.scene),
                )
            },
        ));
    }
    timings
}

fn document(model: Model) -> Document {
    let mut document = Document::new_empty();
    document.kernel = Some(model);
    document
}

/// A Markdown table with a row per timing, milliseconds to three decimals.
pub fn table(timings: &[Timing]) -> String {
    let mut out = String::from(
        "| Case | Median (ms) | Fastest (ms) | Slowest (ms) |\n| --- | --: | --: | --: |\n",
    );
    for timing in timings {
        out.push_str(&format!(
            "| {} | {:.3} | {:.3} | {:.3} |\n",
            timing.name,
            timing.median().as_secs_f64() * 1000.0,
            timing.fastest().as_secs_f64() * 1000.0,
            timing.slowest().as_secs_f64() * 1000.0
        ));
    }
    out
}

/// The face under the cursor, as Push/Pull asks for it on every pointer move
/// (`docs/specs/m17-hover-face.md`): in the stack, and in the first of the placed copies, open.
pub fn face_timings(size: &Size, samples: usize) -> Vec<Timing> {
    let stacked = stacked(size);
    let placed = placed(size);
    let root = EditPath::root();
    let first = placed
        .body(BodyId::Root)
        .and_then(|body| body.instances().next())
        .map(|(id, _)| {
            EditPath::root()
                .open(&placed, id)
                .expect("first instance opens")
        })
        .expect("a placed copy");
    let probe = probe(Hover::Face, size);
    let (origin, dir) = (probe.origin, probe.dir);
    let mut timings = Vec::new();
    for (name, base, path) in [("stacked", &stacked, &root), ("placed", &placed, &first)] {
        timings.push(measure(
            &format!("face {name}"),
            samples,
            || {
                let model = base.clone();
                // Warm the flattened copy's cache, so the samples only time the lookup.
                ray_face_in(&model, path, true, origin, dir);
                model
            },
            |model| black_box(ray_face_in(model, path, true, origin, dir)),
        ));
        // A fresh clone has a new cache key, so this includes the flattening.
        timings.push(measure(
            &format!("face {name} first"),
            samples,
            || base.clone(),
            |model| black_box(ray_face_in(model, path, true, origin, dir)),
        ));
    }
    timings
}
