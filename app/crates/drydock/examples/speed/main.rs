// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Timings of the slow paths on large generated models (`docs/specs/m17-bench.md`,
//! `docs/performance.md`). From `app/`:
//!
//! ```sh
//! cargo run --release -p drydock --example speed -- [--quick] [--samples N] [infer|face|draw|scene]...
//! ```

mod cases;
mod models;

use cases::{Gpu, draw_timings, face_timings, infer_timings, scene_timings, table};
use models::Size;

const USAGE: &str = "usage: speed [--quick] [--samples N] [infer|face|draw|scene]...";

fn main() {
    let mut size = Size::FULL;
    let mut samples = 5;
    let mut groups: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--quick" => size = Size::QUICK,
            "--samples" => match args.next().and_then(|n| n.parse().ok()) {
                Some(n) if n > 0 => samples = n,
                _ => usage(),
            },
            "infer" | "face" | "draw" | "scene" => groups.push(arg),
            _ => usage(),
        }
    }
    let wanted = |group: &str| groups.is_empty() || groups.iter().any(|g| g == group);

    if cfg!(debug_assertions) {
        println!("Debug build: these timings don't count. Use --release.\n");
    }
    println!(
        "{} squares a side, {} layers, {} copies, {samples} samples\n",
        size.squares, size.layers, size.copies
    );
    let mut timings = Vec::new();
    if wanted("infer") {
        timings.extend(infer_timings(&size, samples));
    }
    if wanted("face") {
        timings.extend(face_timings(&size, samples));
    }
    if wanted("draw") {
        timings.extend(draw_timings(&size, samples));
    }
    if wanted("scene") {
        let gpu = Gpu::open();
        match &gpu {
            Some(gpu) => println!("Adapter: {}\n", gpu.adapter),
            None => println!("No graphics adapter: scene upload skipped.\n"),
        }
        timings.extend(scene_timings(&size, samples, gpu.as_ref()));
    }
    print!("{}", table(&timings));
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}
