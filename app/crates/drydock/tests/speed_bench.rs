// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The speed example (`examples/speed`) times what its case names say, on models that are
//! valid and always the same (`docs/specs/m17-bench.md`). No test here asserts a speed.

use std::path::Path;
use std::time::Duration;

use drydock::fit_check::display_scene;
use drydock_dae::kernel_scene;
use drydock_kernel::editpath::EditPath;
use drydock_kernel::infer::{Snap, infer_in};
use drydock_kernel::model::{BodyId, Model, UndoStack};
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::topology::Context;
use drydock_kernel::units::Unit;
use drydock_render::gpu_report::probe_gpu;
use glam::DVec3;

#[path = "../examples/speed/cases.rs"]
#[allow(dead_code)]
mod cases;
#[path = "../examples/speed/models.rs"]
#[allow(dead_code)]
mod models;

use cases::{Gpu, Timing, draw_timings, infer_timings, measure, scene_timings, table};
use models::{Hover, LAYER_GAP, Size, long_line, placed, probe, short_line, stacked};

const SMALL: Size = Size {
    squares: 4,
    layers: 3,
    copies: 2,
};

fn sizes() -> [Size; 3] {
    [
        SMALL,
        Size {
            squares: 3,
            layers: 1,
            copies: 1,
        },
        Size::QUICK,
    ]
}

/// Vertices, edges and faces.
fn counts(ctx: &Context) -> [usize; 3] {
    [ctx.vertex_count(), ctx.edge_count(), ctx.face_count()]
}

fn stack_counts(size: &Size) -> [usize; 3] {
    let n = size.squares;
    [(n + 1) * (n + 1), 2 * n * (n + 1), n * n].map(|c| c * size.layers)
}

fn only_definition(model: &Model) -> &Context {
    let ids: Vec<_> = model.definitions().map(|(id, _)| id).collect();
    assert_eq!(ids.len(), 1, "one component");
    model
        .body(BodyId::Definition(ids[0]))
        .expect("its body")
        .geometry()
}

fn names(timings: &[Timing]) -> Vec<&str> {
    timings.iter().map(|t| t.name.as_str()).collect()
}

fn timing(ms: &[u64]) -> Timing {
    Timing {
        name: "case".into(),
        samples: ms.iter().map(|&n| Duration::from_millis(n)).collect(),
    }
}

// -- models ------------------------------------------------------------------------

#[test]
fn stacked_is_a_valid_stack_of_grids() {
    for size in sizes() {
        let model = stacked(&size);
        assert_eq!(
            counts(model.root().geometry()),
            stack_counts(&size),
            "{size:?}"
        );
        assert_eq!(model.root().instances().count(), 0);
        assert!(model.validate().is_empty(), "{size:?}");
        let n = size.squares as f64;
        for (_, vertex) in model.root().geometry().vertices() {
            let p = vertex.position;
            assert!((0.0..=n).contains(&p.x) && (0.0..=n).contains(&p.y));
            let layer = p.z / LAYER_GAP;
            assert_eq!(layer, layer.round());
            assert!((0.0..size.layers as f64).contains(&layer));
        }
    }
}

#[test]
fn placed_is_one_component_side_by_side() {
    for size in sizes() {
        let model = placed(&size);
        assert_eq!(counts(model.root().geometry()), [0, 0, 0]);
        assert_eq!(counts(only_definition(&model)), stack_counts(&size));
        assert!(model.validate().is_empty(), "{size:?}");
        let mut at: Vec<DVec3> = model
            .root()
            .instances()
            .map(|(_, i)| i.transform.transform_point3(DVec3::ZERO))
            .collect();
        at.sort_by(|a, b| a.x.total_cmp(&b.x));
        let step = (size.squares + 1) as f64;
        let want: Vec<DVec3> = (0..size.copies)
            .map(|i| DVec3::new(i as f64 * step, 0.0, 0.0))
            .collect();
        assert_eq!(at, want);
    }
}

#[test]
fn every_second_layer_faces_down_and_gets_the_overhang_tint() {
    for size in sizes() {
        for model in [stacked(&size), placed(&size)] {
            let scene = kernel_scene(&model);
            let tinted = display_scene(&scene, Some(45.0), None);
            let material = tinted.materials.iter().position(|m| m.name == "Overhang");
            let triangles: usize = tinted
                .batches
                .iter()
                .filter(|b| material.is_some() && b.material == material)
                .map(|b| b.indices.len() / 3)
                .sum();
            let copies = if model.root().instances().count() == 0 {
                1
            } else {
                size.copies
            };
            let want = 2 * size.squares * size.squares * (size.layers / 2) * copies;
            assert_eq!(triangles, want, "{size:?}");
        }
    }
}

#[test]
fn the_same_size_gives_the_same_model() {
    assert_eq!(stacked(&SMALL), stacked(&SMALL));
    assert_eq!(placed(&SMALL), placed(&SMALL));
}

#[test]
fn full_size_is_large_and_stays_the_same() {
    let full = Size {
        squares: 30,
        layers: 12,
        copies: 4,
    };
    assert_eq!(
        Size::FULL,
        full,
        "recorded timings compare only at one size"
    );
    assert_eq!(stack_counts(&full), [11_532, 22_320, 10_800]);
}

// -- cursors and lines -------------------------------------------------------------

#[test]
fn each_hover_snaps_to_what_it_names() {
    for size in sizes() {
        let top = (size.layers - 1) as f64 * LAYER_GAP;
        for model in [stacked(&size), placed(&size)] {
            for hover in Hover::ALL {
                let found = infer_in(&model, &EditPath::root(), true, &probe(hover, &size))
                    .unwrap_or_else(|| panic!("{hover:?} finds something"));
                let right = match hover {
                    Hover::Corner => matches!(found.snap, Snap::Endpoint(_)),
                    Hover::Edge => matches!(found.snap, Snap::OnEdge(_)),
                    Hover::Face => matches!(found.snap, Snap::OnFace(_)),
                    Hover::Ground => matches!(found.snap, Snap::Ground),
                };
                assert!(right, "{hover:?} at {size:?} found {:?}", found.snap);
                let z = if hover == Hover::Ground { 0.0 } else { top };
                assert!((found.point.z - z).abs() < 1e-6, "{hover:?}: {found:?}");
            }
        }
    }
}

#[test]
fn hover_probes_use_the_apps_snap_radius() {
    for hover in Hover::ALL {
        let probe = probe(hover, &SMALL);
        assert_eq!(probe.radius, drydock::editor::SNAP_RADIUS_PX);
        assert!(probe.anchor.is_none() && probe.lock.is_none());
        let seen = (probe.project)(probe.origin).expect("in view");
        assert!(seen.distance(probe.cursor) < 1e-6);
    }
}

fn draw(size: &Size, (a, b): (DVec3, DVec3)) -> Model {
    let mut model = stacked(size);
    let mut undo = UndoStack::new();
    let mut target = Target {
        model: &mut model,
        body: BodyId::Root,
        undo: &mut undo,
        unit: Unit::Meter,
    };
    draw_segments(&mut target, &[(a, b)], "Line").expect("the line can be drawn");
    model
}

#[test]
fn the_short_line_splits_one_face() {
    for size in sizes() {
        let [vertices, edges, faces] = stack_counts(&size);
        let model = draw(&size, short_line(&size));
        assert_eq!(
            counts(model.root().geometry()),
            [vertices, edges + 1, faces + 1],
            "{size:?}"
        );
        assert!(model.validate().is_empty());
    }
}

#[test]
fn the_long_line_splits_a_whole_row() {
    for size in sizes() {
        let [vertices, edges, faces] = stack_counts(&size);
        let n = size.squares;
        let model = draw(&size, long_line(&size));
        // n + 1 crossed edges become two each, and the line itself is n edges.
        assert_eq!(
            counts(model.root().geometry()),
            [vertices + n + 1, edges + n + 1 + n, faces + n],
            "{size:?}"
        );
        assert!(model.validate().is_empty());
    }
}

// -- timing ------------------------------------------------------------------------

#[test]
fn median_fastest_and_slowest() {
    let odd = timing(&[9, 1, 5]);
    assert_eq!(odd.median(), Duration::from_millis(5));
    assert_eq!(odd.fastest(), Duration::from_millis(1));
    assert_eq!(odd.slowest(), Duration::from_millis(9));
    assert_eq!(timing(&[8, 2, 4, 100]).median(), Duration::from_millis(6));
    let none = timing(&[]);
    assert_eq!(
        [none.median(), none.fastest(), none.slowest()],
        [Duration::ZERO; 3]
    );
}

#[test]
fn measure_runs_one_untimed_round_and_gives_each_round_fresh_state() {
    let mut made = 0;
    let mut seen = Vec::new();
    let timing = measure(
        "count",
        3,
        || {
            made += 1;
            made
        },
        |state| {
            seen.push(*state);
            *state = 0;
        },
    );
    assert_eq!(timing.name, "count");
    assert_eq!(timing.samples.len(), 3);
    assert_eq!(seen, [1, 2, 3, 4], "one warm-up, then three samples");
}

#[test]
fn measure_does_not_time_setup_or_drops() {
    struct Slow;
    impl Drop for Slow {
        fn drop(&mut self) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    let timing = measure(
        "slow around",
        2,
        || {
            std::thread::sleep(Duration::from_millis(200));
            Slow
        },
        |_| Slow,
    );
    // The fastest sample, so that one hiccup on a busy machine doesn't fail the test.
    assert!(timing.fastest() < Duration::from_millis(150), "{timing:?}");
    let timing = measure(
        "slow inside",
        1,
        || (),
        |()| std::thread::sleep(Duration::from_millis(20)),
    );
    assert!(timing.fastest() >= Duration::from_millis(20), "{timing:?}");
}

#[test]
fn the_infer_cases() {
    let timings = infer_timings(&SMALL, 2);
    assert_eq!(
        names(&timings),
        [
            "infer stacked corner",
            "infer stacked edge",
            "infer stacked face",
            "infer stacked ground",
            "infer stacked first",
            "infer placed corner",
            "infer placed edge",
            "infer placed face",
            "infer placed ground",
            "infer placed first",
            "infer stacked perspective",
            "infer stacked parallel",
            "infer placed perspective",
            "infer placed parallel",
        ]
    );
    assert!(timings.iter().all(|t| t.samples.len() == 2));
}

#[test]
fn the_draw_cases() {
    let timings = draw_timings(&SMALL, 2);
    assert_eq!(
        names(&timings),
        [
            "add_edge short",
            "draw_segments short",
            "add_edge long",
            "draw_segments long",
        ]
    );
    assert!(timings.iter().all(|t| t.samples.len() == 2));
}

#[test]
fn the_scene_cases() {
    let timings = scene_timings(&SMALL, 2, None);
    assert_eq!(names(&timings), ["scene rebuild", "scene tint"]);

    let gpu = Gpu::open();
    assert_eq!(gpu.is_some(), probe_gpu().usable);
    let Some(gpu) = gpu else {
        eprintln!("no graphics adapter: upload case not checked");
        return;
    };
    assert!(!gpu.adapter.is_empty());
    let timings = scene_timings(&SMALL, 2, Some(&gpu));
    assert_eq!(
        names(&timings),
        ["scene rebuild", "scene tint", "scene upload"]
    );
    assert!(timings.iter().all(|t| t.samples.len() == 2));
}

#[test]
fn the_table_is_markdown_in_milliseconds() {
    let mut second = timing(&[2]);
    second.name = "other".into();
    second.samples[0] += Duration::from_micros(345);
    assert_eq!(
        table(&[timing(&[1, 3, 8]), second]),
        "| Case | Median (ms) | Fastest (ms) | Slowest (ms) |\n\
         | --- | --: | --: | --: |\n\
         | case | 3.000 | 1.000 | 8.000 |\n\
         | other | 2.345 | 2.345 | 2.345 |\n"
    );
}

#[test]
fn the_skeleton_is_gone() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/speed");
    for file in ["main.rs", "models.rs", "cases.rs"] {
        let source = std::fs::read_to_string(dir.join(file)).expect(file);
        for left in ["unimplemented!", "allow("] {
            assert!(!source.contains(left), "{file} still has {left}");
        }
    }
}

// -- the record --------------------------------------------------------------------

#[test]
fn the_recorded_timings_cover_every_case() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/performance.md");
    let doc = std::fs::read_to_string(path).expect("docs/performance.md");
    assert!(doc.contains("cargo run --release -p drydock --example speed"));
    for name in [
        "infer stacked corner",
        "infer stacked edge",
        "infer stacked face",
        "infer stacked ground",
        "infer stacked first",
        "infer placed corner",
        "infer placed edge",
        "infer placed face",
        "infer placed ground",
        "infer placed first",
        "infer stacked perspective",
        "infer stacked parallel",
        "infer placed perspective",
        "infer placed parallel",
        "add_edge short",
        "draw_segments short",
        "add_edge long",
        "draw_segments long",
        "scene rebuild",
        "scene tint",
        "scene upload",
    ] {
        let row = doc
            .lines()
            .find(|l| l.starts_with(&format!("| {name} |")))
            .unwrap_or_else(|| panic!("no row for {name}"));
        let median = row.split('|').nth(2).unwrap_or_default().trim();
        assert!(median.parse::<f64>().is_ok(), "{name}: median in {row:?}");
    }
}
