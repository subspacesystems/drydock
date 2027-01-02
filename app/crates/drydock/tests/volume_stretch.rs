// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m23-volume-stretch: Entity Info's Volume is the volume of the instance as placed
//! (`docs/specs/m23-volume-stretch.md`).

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_6;

use drydock::entity_info::{EntityInfoPanel, entity_info_panel};
use drydock::solid_ui::placed_volume;
use drydock_kernel::editpath::EditPath;
use drydock_kernel::model::*;
use drydock_kernel::select::Entity;
use drydock_kernel::topology::*;
use drydock_kernel::units::{LengthFormat, Unit};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use glam::{DMat4, DVec3};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [2, 3, 7, 6],
    [1, 2, 6, 5],
    [3, 0, 4, 7],
];

/// A group in `body` holding a box of side `s`, placed by `transform`.
fn add_box(model: &mut Model, body: BodyId, s: f64, transform: DMat4) -> InstanceId {
    let mut log = ModelEdit::new();
    let definition = model.add_definition(
        DefinitionInfo {
            name: "Box".into(),
            group: true,
        },
        &mut log,
    );
    let points = [
        v(0.0, 0.0, 0.0),
        v(s, 0.0, 0.0),
        v(s, s, 0.0),
        v(0.0, s, 0.0),
        v(0.0, 0.0, s),
        v(s, 0.0, s),
        v(s, s, s),
        v(0.0, s, s),
    ];
    model
        .edit_geometry(BodyId::Definition(definition), &mut log, |ctx, edit| {
            let vs: Vec<VertexId> = points.iter().map(|&p| ctx.insert_vertex(p, edit)).collect();
            let mut edges = BTreeMap::new();
            for quad in &FACES {
                let mut uses = Vec::new();
                for i in 0..4 {
                    let (a, b) = (quad[i], quad[(i + 1) % 4]);
                    let key = (a.min(b), a.max(b));
                    let e = *edges
                        .entry(key)
                        .or_insert_with(|| ctx.insert_edge(vs[key.0], vs[key.1], edit).unwrap());
                    uses.push(if a < b {
                        EdgeUse::forward(e)
                    } else {
                        EdgeUse::backward(e)
                    });
                }
                ctx.insert_face(
                    Face {
                        outer: Loop { uses },
                        inner: vec![],
                    },
                    edit,
                )
                .unwrap();
            }
        })
        .unwrap();
    model
        .add_instance(
            body,
            Instance {
                definition,
                transform,
                name: String::new(),
                material: None,
            },
            &mut log,
        )
        .unwrap()
}

struct State {
    panel: EntityInfoPanel,
    model: Model,
    path: EditPath,
    selection: Vec<Entity>,
}

/// Entity Info as the app drives it: the context is set from the path before each frame.
fn harness(mut model: Model, path: EditPath, id: InstanceId) -> Harness<'static, State> {
    let format = LengthFormat::Decimal {
        unit: Unit::Millimeter,
        decimals: 2,
    };
    model
        .set_length_format(format, &mut ModelEdit::new())
        .unwrap();
    let mut h = Harness::new_ui_state(
        |ui, state: &mut State| {
            state.panel.set_context(&state.model, &state.path);
            let body = state.path.body(&state.model).unwrap();
            entity_info_panel(ui, &mut state.panel, &state.model, body, &state.selection);
        },
        State {
            panel: EntityInfoPanel::default(),
            model,
            path,
            selection: vec![Entity::Instance(id)],
        },
    );
    h.run();
    h
}

/// A 10 mm box (1000 mm³) at the root, placed by `transform`, shows `volume`.
fn assert_root_volume(transform: DMat4, volume: &str) {
    let mut model = Model::new();
    let id = add_box(&mut model, BodyId::Root, 0.01, transform);
    let h = harness(model, EditPath::root(), id);
    h.get_by_label("Volume");
    h.get_by_label(volume);
}

#[test]
fn placed_volume_is_the_volume_times_the_absolute_determinant() {
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} != {b}");
    close(placed_volume(2.0, DMat4::IDENTITY), 2.0);
    close(
        placed_volume(2.0, DMat4::from_scale(v(3.0, 3.0, 3.0))),
        54.0,
    );
    close(
        placed_volume(2.0, DMat4::from_scale(v(-1.5, 1.0, 1.0))),
        3.0,
    );
    let moved = DMat4::from_translation(v(4.0, 5.0, 6.0)) * DMat4::from_rotation_y(FRAC_PI_6);
    close(placed_volume(2.0, moved), 2.0);
}

#[test]
fn uniform_scale_counts() {
    assert_root_volume(DMat4::from_scale(v(2.0, 2.0, 2.0)), "8000mm³");
}

#[test]
fn one_axis_stretch_counts() {
    assert_root_volume(DMat4::from_scale(v(1.2, 1.0, 1.0)), "1200mm³");
}

#[test]
fn a_mirrored_instance_stays_positive() {
    assert_root_volume(DMat4::from_scale(v(-1.0, 1.0, 1.0)), "1000mm³");
    assert_root_volume(DMat4::from_scale(v(1.0, -2.0, 1.0)), "2000mm³");
}

#[test]
fn rotating_and_moving_change_nothing() {
    let transform = DMat4::from_translation(v(1.0, 2.0, 3.0)) * DMat4::from_rotation_z(FRAC_PI_6);
    assert_root_volume(transform, "1000mm³");
}

#[test]
fn a_stretched_then_turned_instance_keeps_its_stretch() {
    let transform = DMat4::from_rotation_x(FRAC_PI_6) * DMat4::from_scale(v(1.0, 1.0, 3.0));
    assert_root_volume(transform, "3000mm³");
}

/// Two copies of a group that holds a box stretched 3x along z: one copy stretched 2x along
/// x, the other mirrored.
fn two_copies() -> (Model, InstanceId, InstanceId, InstanceId) {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    let definition = model.add_definition(
        DefinitionInfo {
            name: "Outer".into(),
            group: true,
        },
        &mut log,
    );
    let inner = add_box(
        &mut model,
        BodyId::Definition(definition),
        0.01,
        DMat4::from_scale(v(1.0, 1.0, 3.0)),
    );
    let mut place = |transform: DMat4| {
        model
            .add_instance(
                BodyId::Root,
                Instance {
                    definition,
                    transform,
                    name: String::new(),
                    material: None,
                },
                &mut log,
            )
            .unwrap()
    };
    let stretched = place(DMat4::from_scale(v(2.0, 1.0, 1.0)));
    let mirrored = place(DMat4::from_scale(v(-1.0, 1.0, 1.0)));
    (model, stretched, mirrored, inner)
}

#[test]
fn the_open_parents_scale_counts_and_follows_the_context() {
    let (model, stretched, mirrored, inner) = two_copies();
    let first = EditPath::root().open(&model, stretched).unwrap();
    let second = EditPath::root().open(&model, mirrored).unwrap();
    let mut h = harness(model, first, inner);
    h.get_by_label("6000mm³");
    // Same model, body and selection: only the context differs.
    h.state_mut().path = second;
    h.run();
    h.get_by_label("3000mm³");
    assert!(h.query_by_label("6000mm³").is_none());
}
