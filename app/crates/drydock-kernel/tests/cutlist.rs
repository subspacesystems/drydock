// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Cut list parts and rows (`docs/specs/m14-cutlist.md`).

mod cutlist_common;
use cutlist_common::*;

use drydock_kernel::cutlist::{CutRow, Part, Scope, cut_list, parts};
use drydock_kernel::model::*;
use glam::{DMat3, DMat4, DQuat, DVec3};

fn rows(model: &Model) -> Vec<CutRow> {
    cut_list(model, &Scope::Model)
}

fn all_parts(model: &Model) -> Vec<Part> {
    parts(model, &Scope::Model)
}

// -- parts ------------------------------------------------------------------------------

#[test]
fn empty_model_has_no_parts_or_rows() {
    let model = Model::new();
    assert!(all_parts(&model).is_empty());
    assert!(rows(&model).is_empty());
}

#[test]
fn one_board_is_one_part() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    let id = place_root(&mut model, def, DMat4::from_translation(v(5.0, 1.0, 2.0)));
    let got = all_parts(&model);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "Shelf");
    assert_eq!(got[0].definition, def);
    assert_eq!(got[0].path, vec![id]);
    assert_eq!(got[0].material, None);
    assert_size(got[0].size, v(0.8, 0.3, 0.02));
}

#[test]
fn size_is_sorted_longest_first() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Leg", v(0.04, 0.9, 0.06));
    place_root(&mut model, def, DMat4::IDENTITY);
    assert_size(all_parts(&model)[0].size, v(0.9, 0.06, 0.04));
}

#[test]
fn box_off_the_origin_measures_its_own_extent() {
    let mut model = Model::new();
    let def = definition(&mut model, "Block", false);
    box_in(
        &mut model,
        BodyId::Definition(def),
        v(3.0, -2.0, 7.0),
        v(0.5, 0.2, 0.1),
    );
    place_root(&mut model, def, DMat4::IDENTITY);
    assert_size(all_parts(&model)[0].size, v(0.5, 0.2, 0.1));
}

#[test]
fn group_is_a_part_too() {
    let mut model = Model::new();
    let def = definition(&mut model, "Group#1", true);
    box_in(
        &mut model,
        BodyId::Definition(def),
        DVec3::ZERO,
        v(0.3, 0.2, 0.1),
    );
    place_root(&mut model, def, DMat4::IDENTITY);
    let got = all_parts(&model);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "Group#1");
}

#[test]
fn instance_name_wins_over_definition_name() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Board", v(1.0, 0.1, 0.02));
    place(
        &mut model,
        BodyId::Root,
        def,
        DMat4::IDENTITY,
        "Top rail",
        None,
    );
    place(&mut model, BodyId::Root, def, DMat4::IDENTITY, "", None);
    let names: Vec<String> = all_parts(&model).into_iter().map(|p| p.name).collect();
    assert_eq!(names, vec!["Top rail".to_string(), "Board".to_string()]);
}

#[test]
fn rotation_does_not_change_size() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Stile", v(0.7, 0.05, 0.02));
    let turns = [
        DQuat::from_rotation_z(0.7),
        DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2),
        DQuat::from_axis_angle(v(1.0, 2.0, 3.0).normalize(), 1.1),
    ];
    for q in turns {
        place_root(
            &mut model,
            def,
            DMat4::from_rotation_translation(q, v(1.0, 2.0, 3.0)),
        );
    }
    let got = all_parts(&model);
    assert_eq!(got.len(), 3);
    for p in got {
        assert_size(p.size, v(0.7, 0.05, 0.02));
    }
}

#[test]
fn non_uniform_scale_scales_each_axis() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Panel", v(1.0, 0.5, 0.02));
    place_root(&mut model, def, DMat4::from_scale(v(0.5, 3.0, 1.5)));
    // x: 0.5, y: 1.5, z: 0.03
    assert_size(all_parts(&model)[0].size, v(1.5, 0.5, 0.03));
}

#[test]
fn scale_then_rotate_measures_the_scaled_axes() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Panel", v(1.0, 0.5, 0.02));
    let m = DMat4::from_rotation_z(0.4) * DMat4::from_scale(v(2.0, 1.0, 1.0));
    place_root(&mut model, def, m);
    assert_size(all_parts(&model)[0].size, v(2.0, 0.5, 0.02));
}

#[test]
fn mirrored_instance_has_positive_size() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Side", v(0.6, 0.4, 0.018));
    place_root(&mut model, def, DMat4::from_scale(v(-1.0, 1.0, 1.0)));
    place_root(&mut model, def, DMat4::from_scale(v(1.0, -2.0, -1.0)));
    let got = all_parts(&model);
    assert_size(got[0].size, v(0.6, 0.4, 0.018));
    assert_size(got[1].size, v(0.8, 0.6, 0.018));
}

#[test]
fn assembly_is_not_a_part_but_its_children_are() {
    let mut model = Model::new();
    let (shelf, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    let (side, _) = board(&mut model, "Side", v(0.02, 0.3, 0.9));
    let asm = definition(&mut model, "Bookcase", false);
    let a = BodyId::Definition(asm);
    let s1 = place(&mut model, a, side, DMat4::IDENTITY, "", None);
    let s2 = place(
        &mut model,
        a,
        side,
        DMat4::from_translation(v(0.78, 0.0, 0.0)),
        "",
        None,
    );
    let sh = place(
        &mut model,
        a,
        shelf,
        DMat4::from_translation(v(0.0, 0.0, 0.4)),
        "",
        None,
    );
    let top = place_root(&mut model, asm, DMat4::from_translation(v(1.0, 1.0, 0.0)));
    let got = all_parts(&model);
    assert_eq!(got.len(), 3);
    assert!(got.iter().all(|p| p.definition != asm));
    let paths: Vec<Vec<InstanceId>> = got.iter().map(|p| p.path.clone()).collect();
    assert_eq!(paths, vec![vec![top, s1], vec![top, s2], vec![top, sh]]);
    assert_size(got[0].size, v(0.9, 0.3, 0.02));
    assert_size(got[2].size, v(0.8, 0.3, 0.02));
}

#[test]
fn nested_transforms_accumulate_outer_times_inner() {
    // Inside the assembly the board is turned a quarter about z, so its own y axis lies
    // along the assembly's x axis; the assembly is stretched 2x along its x.
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Rail", v(0.5, 0.1, 0.02));
    let asm = definition(&mut model, "Frame", false);
    place(
        &mut model,
        BodyId::Definition(asm),
        def,
        DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2),
        "",
        None,
    );
    place_root(&mut model, asm, DMat4::from_scale(v(2.0, 1.0, 1.0)));
    // Own x (0.5) maps onto the assembly's y: unscaled. Own y (0.1) onto x: doubled.
    assert_size(all_parts(&model)[0].size, v(0.5, 0.2, 0.02));
}

#[test]
fn three_levels_deep() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Slat", v(0.4, 0.05, 0.01));
    let inner = definition(&mut model, "Inner", false);
    let outer = definition(&mut model, "Outer", false);
    let i = place(
        &mut model,
        BodyId::Definition(inner),
        def,
        DMat4::from_scale(v(1.0, 1.0, 2.0)),
        "",
        None,
    );
    let o = place(
        &mut model,
        BodyId::Definition(outer),
        inner,
        DMat4::from_scale(v(3.0, 1.0, 1.0)),
        "",
        None,
    );
    let r = place_root(&mut model, outer, DMat4::from_translation(v(0.0, 0.0, 1.0)));
    let got = all_parts(&model);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path, vec![r, o, i]);
    assert_size(got[0].size, v(1.2, 0.05, 0.02));
}

#[test]
fn definition_with_faces_and_children_is_a_part_and_children_are_walked() {
    let mut model = Model::new();
    let (knob, _) = board(&mut model, "Knob", v(0.03, 0.03, 0.03));
    let (drawer, _) = board(&mut model, "Drawer front", v(0.5, 0.2, 0.02));
    // The knob sticks far out of the front; the front's size must not grow.
    place(
        &mut model,
        BodyId::Definition(drawer),
        knob,
        DMat4::from_translation(v(0.25, 0.1, 0.5)),
        "",
        None,
    );
    let d = place_root(&mut model, drawer, DMat4::IDENTITY);
    let got = all_parts(&model);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].name, "Drawer front");
    assert_eq!(got[0].path, vec![d]);
    assert_size(got[0].size, v(0.5, 0.2, 0.02));
    assert_eq!(got[1].name, "Knob");
    assert_eq!(got[1].path.len(), 2);
    assert_eq!(got[1].path[0], d);
}

#[test]
fn loose_edges_and_guides_do_not_count() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Top", v(1.0, 0.5, 0.03));
    let body = BodyId::Definition(def);
    polyline_in(&mut model, body, &[v(-4.0, 0.0, 0.0), v(4.0, 0.0, 9.0)]);
    guide_point_in(&mut model, body, v(20.0, 20.0, 20.0));
    place_root(&mut model, def, DMat4::IDENTITY);
    let wire = definition(&mut model, "Wire", false);
    polyline_in(
        &mut model,
        BodyId::Definition(wire),
        &[v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(1.0, 1.0, 0.0)],
    );
    place_root(&mut model, wire, DMat4::IDENTITY);
    let got = all_parts(&model);
    assert_eq!(got.len(), 1);
    assert_size(got[0].size, v(1.0, 0.5, 0.03));
}

#[test]
fn faces_in_the_root_are_not_parts() {
    let mut model = Model::new();
    box_in(&mut model, BodyId::Root, DVec3::ZERO, v(1.0, 1.0, 1.0));
    assert!(all_parts(&model).is_empty());
    assert!(rows(&model).is_empty());
}

#[test]
fn empty_definition_is_not_a_part() {
    let mut model = Model::new();
    let def = definition(&mut model, "Nothing", false);
    place_root(&mut model, def, DMat4::IDENTITY);
    assert!(all_parts(&model).is_empty());
}

#[test]
fn parts_walk_depth_first_in_ascending_id_order() {
    let mut model = Model::new();
    let (a, _) = board(&mut model, "A", v(0.3, 0.2, 0.1));
    let (b, _) = board(&mut model, "B", v(0.3, 0.2, 0.1));
    let asm = definition(&mut model, "Asm", false);
    let x = place_root(&mut model, a, DMat4::IDENTITY);
    let y = place_root(&mut model, asm, DMat4::IDENTITY);
    let y1 = place(
        &mut model,
        BodyId::Definition(asm),
        b,
        DMat4::IDENTITY,
        "",
        None,
    );
    let y2 = place(
        &mut model,
        BodyId::Definition(asm),
        a,
        DMat4::IDENTITY,
        "",
        None,
    );
    let z = place_root(&mut model, b, DMat4::IDENTITY);
    let paths: Vec<Vec<InstanceId>> = all_parts(&model).into_iter().map(|p| p.path).collect();
    assert_eq!(paths, vec![vec![x], vec![y, y1], vec![y, y2], vec![z]]);
}

#[test]
fn hidden_instances_and_their_contents_are_left_out() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Jig", v(0.3, 0.2, 0.1));
    let (keep, _) = board(&mut model, "Keep", v(0.3, 0.2, 0.1));
    let asm = definition(&mut model, "Asm", false);
    let inner = place(
        &mut model,
        BodyId::Definition(asm),
        def,
        DMat4::IDENTITY,
        "",
        None,
    );
    place(
        &mut model,
        BodyId::Definition(asm),
        keep,
        DMat4::IDENTITY,
        "",
        None,
    );
    place_root(&mut model, asm, DMat4::IDENTITY);
    let hidden_root = place_root(&mut model, asm, DMat4::IDENTITY);
    let lone = place_root(&mut model, def, DMat4::IDENTITY);
    hide(&mut model, inner);
    hide(&mut model, hidden_root);
    hide(&mut model, lone);
    let names: Vec<String> = all_parts(&model).into_iter().map(|p| p.name).collect();
    assert_eq!(names, vec!["Keep".to_string()]);
}

// -- scope ------------------------------------------------------------------------------

#[test]
fn selection_scope_takes_only_the_given_root_instances() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Board", v(1.0, 0.1, 0.02));
    let asm = definition(&mut model, "Asm", false);
    let nested = place(
        &mut model,
        BodyId::Definition(asm),
        def,
        DMat4::IDENTITY,
        "",
        None,
    );
    let a = place_root(&mut model, def, DMat4::IDENTITY);
    let b = place_root(&mut model, def, DMat4::IDENTITY);
    let c = place_root(&mut model, asm, DMat4::IDENTITY);
    // Given out of order, with a repeat, a nested id and an unknown id.
    let scope = Scope::Instances(vec![c, a, nested, c, InstanceId(9999)]);
    let paths: Vec<Vec<InstanceId>> = parts(&model, &scope).into_iter().map(|p| p.path).collect();
    assert_eq!(paths, vec![vec![a], vec![c, nested]]);
    let got = cut_list(&model, &scope);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].quantity, 2);
    let only_b = cut_list(&model, &Scope::Instances(vec![b]));
    assert_eq!(only_b.len(), 1);
    assert_eq!(only_b[0].quantity, 1);
}

#[test]
fn empty_selection_has_no_parts() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Board", v(1.0, 0.1, 0.02));
    place_root(&mut model, def, DMat4::IDENTITY);
    assert!(parts(&model, &Scope::Instances(vec![])).is_empty());
    assert!(cut_list(&model, &Scope::Instances(vec![])).is_empty());
}

// -- materials --------------------------------------------------------------------------

#[test]
fn instance_material_paints_unpainted_faces() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let (def, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    place(
        &mut model,
        BodyId::Root,
        def,
        DMat4::IDENTITY,
        "",
        Some(oak),
    );
    assert_eq!(all_parts(&model)[0].material, Some(oak));
}

#[test]
fn most_front_area_wins() {
    // 1 x 1 x 0.01 board: top and bottom are 1 m² each, the four edges 0.04 m² together.
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let pine = material(&mut model, "Pine");
    let (def, faces) = board(&mut model, "Panel", v(1.0, 1.0, 0.01));
    let body = BodyId::Definition(def);
    // Top painted pine; the rest falls back to the instance's oak: oak 1.04 > pine 1.
    paint_front(&mut model, body, faces[1], Some(pine));
    place(
        &mut model,
        BodyId::Root,
        def,
        DMat4::IDENTITY,
        "",
        Some(oak),
    );
    assert_eq!(all_parts(&model)[0].material, Some(oak));
    // Bottom pine too: pine 2 > oak 0.04.
    paint_front(&mut model, body, faces[0], Some(pine));
    assert_eq!(all_parts(&model)[0].material, Some(pine));
}

#[test]
fn back_sides_do_not_count() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let walnut = material(&mut model, "Walnut");
    let (def, faces) = board(&mut model, "Panel", v(1.0, 1.0, 0.01));
    let body = BodyId::Definition(def);
    for &f in &faces {
        paint_back(&mut model, body, f, Some(walnut));
    }
    paint_front(&mut model, body, faces[2], Some(oak));
    place_root(&mut model, def, DMat4::IDENTITY);
    // Fronts: oak 0.01 m², default (None) the rest: the default covers the most.
    assert_eq!(all_parts(&model)[0].material, None);
}

#[test]
fn unpainted_everywhere_is_none() {
    let mut model = Model::new();
    material(&mut model, "Oak");
    let (def, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    place_root(&mut model, def, DMat4::IDENTITY);
    assert_eq!(all_parts(&model)[0].material, None);
}

#[test]
fn nearest_enclosing_instance_material_is_inherited() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let pine = material(&mut model, "Pine");
    let (def, _) = board(&mut model, "Slat", v(0.4, 0.05, 0.01));
    let asm = definition(&mut model, "Crate", false);
    let a = BodyId::Definition(asm);
    place(&mut model, a, def, DMat4::IDENTITY, "", None);
    place(&mut model, a, def, DMat4::IDENTITY, "", Some(pine));
    place(
        &mut model,
        BodyId::Root,
        asm,
        DMat4::IDENTITY,
        "",
        Some(oak),
    );
    let got: Vec<Option<MaterialId>> = all_parts(&model).into_iter().map(|p| p.material).collect();
    assert_eq!(got, vec![Some(oak), Some(pine)]);
}

#[test]
fn face_material_beats_instance_material() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let pine = material(&mut model, "Pine");
    let (def, faces) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    for &f in &faces {
        paint_front(&mut model, BodyId::Definition(def), f, Some(pine));
    }
    place(
        &mut model,
        BodyId::Root,
        def,
        DMat4::IDENTITY,
        "",
        Some(oak),
    );
    assert_eq!(all_parts(&model)[0].material, Some(pine));
}

#[test]
fn material_area_is_measured_after_the_transform() {
    // A unit cube: top and bottom (2 m²) pine, the four sides (4 m²) oak. Squashed to
    // 1 cm high the sides cover only 0.04 m².
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let pine = material(&mut model, "Pine");
    let (def, faces) = board(&mut model, "Cube", v(1.0, 1.0, 1.0));
    let body = BodyId::Definition(def);
    for (i, &f) in faces.iter().enumerate() {
        paint_front(&mut model, body, f, Some(if i < 2 { pine } else { oak }));
    }
    let a = place_root(&mut model, def, DMat4::IDENTITY);
    assert_eq!(all_parts(&model)[0].material, Some(oak));
    let mut edit = ModelEdit::new();
    let mut inst = model.root().instance(a).unwrap().clone();
    inst.transform = DMat4::from_scale(v(1.0, 1.0, 0.01));
    model
        .set_instance(BodyId::Root, a, inst, &mut edit)
        .unwrap();
    assert_eq!(all_parts(&model)[0].material, Some(pine));
}

#[test]
fn tie_prefers_a_material_over_the_default() {
    // Unit cube: three faces oak, three unpainted (3 m² each).
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let (def, faces) = board(&mut model, "Cube", v(1.0, 1.0, 1.0));
    for &f in &faces[..3] {
        paint_front(&mut model, BodyId::Definition(def), f, Some(oak));
    }
    place_root(&mut model, def, DMat4::IDENTITY);
    assert_eq!(all_parts(&model)[0].material, Some(oak));
}

#[test]
fn tie_between_materials_takes_the_lower_id() {
    let mut model = Model::new();
    let first = material(&mut model, "Zebrawood");
    let second = material(&mut model, "Ash");
    assert!(first < second);
    let (def, faces) = board(&mut model, "Cube", v(1.0, 1.0, 1.0));
    for (i, &f) in faces.iter().enumerate() {
        let m = if i % 2 == 0 { second } else { first };
        paint_front(&mut model, BodyId::Definition(def), f, Some(m));
    }
    place_root(&mut model, def, DMat4::IDENTITY);
    assert_eq!(all_parts(&model)[0].material, Some(first));
}

// -- rows -------------------------------------------------------------------------------

#[test]
fn copies_share_a_row() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    for i in 0..3 {
        place_root(
            &mut model,
            def,
            DMat4::from_translation(v(0.0, 0.0, 0.3 * i as f64)),
        );
    }
    let got = rows(&model);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "Shelf");
    assert_eq!(got[0].material, None);
    assert_eq!(got[0].quantity, 3);
    assert_size(got[0].size, v(0.8, 0.3, 0.02));
}

#[test]
fn turned_copies_share_a_row() {
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Side", v(0.02, 0.3, 0.9));
    place_root(&mut model, def, DMat4::IDENTITY);
    place_root(
        &mut model,
        def,
        DMat4::from_rotation_y(std::f64::consts::FRAC_PI_2),
    );
    place_root(&mut model, def, DMat4::from_scale(v(-1.0, 1.0, 1.0)));
    let got = rows(&model);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].quantity, 3);
}

#[test]
fn different_definitions_with_same_name_material_and_size_share_a_row() {
    let mut model = Model::new();
    let (a, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    let (b, _) = board(&mut model, "Other", v(0.3, 0.02, 0.8));
    place_root(&mut model, a, DMat4::IDENTITY);
    place(&mut model, BodyId::Root, b, DMat4::IDENTITY, "Shelf", None);
    let got = rows(&model);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].quantity, 2);
}

#[test]
fn different_names_materials_or_sizes_make_rows() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let (def, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    let (long, _) = board(&mut model, "Shelf", v(0.801, 0.3, 0.02));
    place_root(&mut model, def, DMat4::IDENTITY);
    place(&mut model, BodyId::Root, def, DMat4::IDENTITY, "Top", None);
    place(
        &mut model,
        BodyId::Root,
        def,
        DMat4::IDENTITY,
        "",
        Some(oak),
    );
    place_root(&mut model, long, DMat4::IDENTITY);
    let got = rows(&model);
    assert_eq!(got.len(), 4);
    assert!(got.iter().all(|r| r.quantity == 1));
}

#[test]
fn sizes_within_tolerance_share_a_row_and_keep_the_first_size() {
    let mut model = Model::new();
    let (a, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    let (b, _) = board(&mut model, "Shelf", v(0.800_004, 0.3, 0.020_003));
    place_root(&mut model, a, DMat4::IDENTITY);
    place_root(&mut model, b, DMat4::IDENTITY);
    let got = rows(&model);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].quantity, 2);
    assert_size(got[0].size, v(0.8, 0.3, 0.02));
    // The other way round, the row takes the other board's size.
    let mut model = Model::new();
    let (a, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    let (b, _) = board(&mut model, "Shelf", v(0.800_004, 0.3, 0.020_003));
    place_root(&mut model, b, DMat4::IDENTITY);
    place_root(&mut model, a, DMat4::IDENTITY);
    assert_size(rows(&model)[0].size, v(0.800_004, 0.3, 0.020_003));
}

#[test]
fn row_order_material_name_then_thickness_width_length_then_name() {
    let mut model = Model::new();
    let pine = material(&mut model, "Pine");
    let oak = material(&mut model, "Oak");
    let (thin, _) = board(&mut model, "Thin", v(1.0, 0.1, 0.01));
    let (thick, _) = board(&mut model, "Thick", v(0.5, 0.05, 0.03));
    let (wide, _) = board(&mut model, "Wide", v(0.5, 0.2, 0.01));
    let (long, _) = board(&mut model, "Long", v(2.0, 0.1, 0.01));
    let r = BodyId::Root;
    let id = DMat4::IDENTITY;
    // Placed in scrambled order.
    place(&mut model, r, thin, id, "", None);
    place(&mut model, r, thin, id, "", Some(pine));
    place(&mut model, r, long, id, "", Some(oak));
    place(&mut model, r, thin, id, "", Some(oak));
    place(&mut model, r, thick, id, "", Some(oak));
    place(&mut model, r, wide, id, "", Some(oak));
    place(&mut model, r, thin, id, "Another", Some(oak));
    let got: Vec<(String, Option<MaterialId>)> = rows(&model)
        .into_iter()
        .map(|row| (row.name, row.material))
        .collect();
    let want = vec![
        ("Thick".to_string(), Some(oak)),
        ("Wide".to_string(), Some(oak)),
        ("Long".to_string(), Some(oak)),
        ("Another".to_string(), Some(oak)),
        ("Thin".to_string(), Some(oak)),
        ("Thin".to_string(), Some(pine)),
        ("Thin".to_string(), None),
    ];
    assert_eq!(got, want);
}

#[test]
fn same_material_names_order_by_id() {
    let mut model = Model::new();
    let first = material(&mut model, "Oak");
    let second = material(&mut model, "Oak");
    let (def, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    place(
        &mut model,
        BodyId::Root,
        def,
        DMat4::IDENTITY,
        "",
        Some(second),
    );
    place(
        &mut model,
        BodyId::Root,
        def,
        DMat4::IDENTITY,
        "",
        Some(first),
    );
    let got: Vec<Option<MaterialId>> = rows(&model).into_iter().map(|r| r.material).collect();
    assert_eq!(got, vec![Some(first), Some(second)]);
}

#[test]
fn quantities_add_up_to_the_part_count() {
    let mut model = Model::new();
    let oak = material(&mut model, "Oak");
    let (shelf, _) = board(&mut model, "Shelf", v(0.8, 0.3, 0.02));
    let (side, _) = board(&mut model, "Side", v(0.02, 0.3, 0.9));
    let asm = definition(&mut model, "Case", false);
    let a = BodyId::Definition(asm);
    for x in [0.0, 0.78] {
        place(
            &mut model,
            a,
            side,
            DMat4::from_translation(v(x, 0.0, 0.0)),
            "",
            None,
        );
    }
    for z in [0.0, 0.3, 0.6, 0.88] {
        place(
            &mut model,
            a,
            shelf,
            DMat4::from_translation(v(0.02, 0.0, z)),
            "",
            None,
        );
    }
    place(
        &mut model,
        BodyId::Root,
        asm,
        DMat4::IDENTITY,
        "",
        Some(oak),
    );
    place(
        &mut model,
        BodyId::Root,
        asm,
        DMat4::from_translation(v(2.0, 0.0, 0.0)),
        "",
        Some(oak),
    );
    let got = rows(&model);
    assert_eq!(got.len(), 2);
    // Same thickness and width: the longer sides come first.
    assert_eq!(got[0].name, "Side");
    assert_eq!(got[0].quantity, 4);
    assert_eq!(got[1].name, "Shelf");
    assert_eq!(got[1].quantity, 8);
    assert!(got.iter().all(|r| r.material == Some(oak)));
    assert_eq!(
        got.iter().map(|r| r.quantity).sum::<usize>(),
        all_parts(&model).len()
    );
}

#[test]
fn shear_is_ignored_beyond_column_lengths() {
    // The size uses only the lengths of the transform's basis columns.
    let mut model = Model::new();
    let (def, _) = board(&mut model, "Odd", v(1.0, 0.5, 0.1));
    let m = DMat3::from_cols(v(1.0, 0.0, 0.0), v(0.6, 0.8, 0.0), v(0.0, 0.0, 1.0));
    place_root(&mut model, def, DMat4::from_mat3(m));
    assert_size(all_parts(&model)[0].size, v(1.0, 0.5, 0.1));
}
