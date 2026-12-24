// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! What the speed example times, and how (`docs/specs/m17-bench.md`).

// Only while this is a skeleton: delete this with the last `unimplemented!`.
#![allow(unused)]

use std::hint::black_box;
use std::time::{Duration, Instant};

use drydock::document::Document;
use drydock::fit_check::display_scene;
use drydock_dae::RestView;
use drydock_kernel::editpath::EditPath;
use drydock_kernel::infer::infer_in;
use drydock_kernel::model::{BodyId, Model, ModelEdit, UndoStack};
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::Unit;
use drydock_render::Renderer;

use crate::models::{Hover, Size, long_line, placed, probe, short_line, stacked};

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
        unimplemented!("m17-bench")
    }

    /// The fastest sample. Zero without samples.
    pub fn fastest(&self) -> Duration {
        unimplemented!("m17-bench")
    }

    /// The slowest sample. Zero without samples.
    pub fn slowest(&self) -> Duration {
        unimplemented!("m17-bench")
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
    unimplemented!("m17-bench")
}

/// Inference on hover, through `infer_in` at the root path as the app calls it.
pub fn infer_timings(size: &Size, samples: usize) -> Vec<Timing> {
    unimplemented!("m17-bench")
}

/// Drawing one line into the stack: the kernel's `add_edge` alone, and the whole tool step
/// (`draw_segments`, which also validates).
pub fn draw_timings(size: &Size, samples: usize) -> Vec<Timing> {
    unimplemented!("m17-bench")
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
        unimplemented!("m17-bench")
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
    unimplemented!("m17-bench")
}

fn document(model: Model) -> Document {
    let mut document = Document::new_empty();
    document.kernel = Some(model);
    document
}

/// A Markdown table with a row per timing, milliseconds to three decimals.
pub fn table(timings: &[Timing]) -> String {
    unimplemented!("m17-bench")
}
