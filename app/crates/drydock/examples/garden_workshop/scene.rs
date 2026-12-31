// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The garden workshop scene (`docs/specs/m22-readme-model.md`).

use std::f64::consts::{FRAC_PI_2, PI};

use drydock::look::ROBOTO;
use drydock::text_tool::{place_loops, text_frame};
use drydock_dae::text_outline;
use drydock_kernel::board::{BoardParams, EndCut, PanelParams, PartParams};
use drydock_kernel::model::{
    BodyId, DefinitionId, DefinitionInfo, Instance, InstanceId, Material, MaterialId, Model,
    ModelEdit, UndoStack,
};
use drydock_kernel::paint::{Side, paint};
use drydock_kernel::pushpull::push_pull;
use drydock_kernel::select::Entity;
use drydock_kernel::shapes;
use drydock_kernel::stock_items::{StockId, StockItem};
use drydock_kernel::sun::{Geolocation, LocalTime, ShadowSettings};
use drydock_kernel::tags::TagId;
use drydock_kernel::text3d::{TextMode, text_3d};
use drydock_kernel::tools::{Target, draw_segments};
use drydock_kernel::units::{LengthFormat, Unit};
use glam::{DMat4, DVec3};

const IN: f64 = 0.0254;
/// The top of the floor slab.
const FLOOR: f64 = 0.10;

fn add_material(model: &mut Model, log: &mut ModelEdit, name: &str, color: [f32; 4]) -> MaterialId {
    model.add_material(Material::new(name, color), log)
}

fn add_definition(model: &mut Model, log: &mut ModelEdit, name: &str, group: bool) -> DefinitionId {
    model.add_definition(
        DefinitionInfo {
            name: name.into(),
            group,
        },
        log,
    )
}

fn add_instance(
    model: &mut Model,
    body: BodyId,
    definition: DefinitionId,
    transform: DMat4,
    name: &str,
) -> InstanceId {
    model
        .add_instance(
            body,
            Instance {
                definition,
                transform,
                name: name.into(),
                material: None,
            },
            &mut ModelEdit::new(),
        )
        .expect("a valid instance")
}

/// Draw a rectangle on `z` and push it up to make a box in an empty body.
fn build_box(model: &mut Model, body: BodyId, lo: DVec3, hi: DVec3) {
    let rect = shapes::rectangle(lo, hi, DVec3::X, DVec3::Y).expect("a rectangle");
    let segments: Vec<_> = (0..4).map(|i| (rect[i], rect[(i + 1) % 4])).collect();
    let mut undo = UndoStack::new();
    {
        let mut target = Target {
            model,
            body,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut target, &segments, "Rectangle").expect("draw a rectangle");
    }
    let face = model
        .body(body)
        .expect("the body")
        .geometry()
        .faces()
        .next()
        .expect("a face")
        .0;
    push_pull(model, body, face, hi.z - lo.z, &mut undo, "Push/Pull").expect("push the face");
}

fn paint_all(model: &mut Model, body: BodyId, material: MaterialId) {
    let targets: Vec<Entity> = model
        .body(body)
        .expect("the body")
        .geometry()
        .faces()
        .map(|(id, _)| Entity::Face(id))
        .collect();
    if !targets.is_empty() {
        let mut undo = UndoStack::new();
        paint(
            model,
            body,
            &targets,
            Side::Front,
            Some(material),
            &mut undo,
            "Paint",
        )
        .expect("paint the faces");
    }
}

fn make_box_definition(
    model: &mut Model,
    name: &str,
    lo: DVec3,
    hi: DVec3,
    material: MaterialId,
) -> DefinitionId {
    let mut log = ModelEdit::new();
    let definition = add_definition(model, &mut log, name, false);
    let body = BodyId::Definition(definition);
    build_box(model, body, lo, hi);
    paint_all(model, body, material);
    definition
}

/// Extrude the closed polygon `points` (counter-clockwise from +Z) upward by `height`.
fn make_prism_definition(
    model: &mut Model,
    name: &str,
    points: &[DVec3],
    height: f64,
    material: MaterialId,
) -> DefinitionId {
    let mut log = ModelEdit::new();
    let definition = add_definition(model, &mut log, name, false);
    let body = BodyId::Definition(definition);
    let segments: Vec<_> = (0..points.len())
        .map(|i| (points[i], points[(i + 1) % points.len()]))
        .collect();
    let mut undo = UndoStack::new();
    {
        let mut target = Target {
            model,
            body,
            undo: &mut undo,
            unit: Unit::Meter,
        };
        draw_segments(&mut target, &segments, "Polygon").expect("draw a polygon");
    }
    let face = model
        .body(body)
        .expect("the body")
        .geometry()
        .faces()
        .next()
        .expect("a face")
        .0;
    push_pull(model, body, face, height, &mut undo, "Push/Pull").expect("push the face");
    paint_all(model, body, material);
    definition
}

fn add_part(
    model: &mut Model,
    body: BodyId,
    params: &PartParams,
    transform: DMat4,
    name: &str,
) -> InstanceId {
    let mut log = ModelEdit::new();
    let id = model
        .add_board(body, params, transform, &mut log)
        .expect("a valid board");
    let mut instance = model
        .body(body)
        .expect("the body")
        .instance(id)
        .expect("the instance")
        .clone();
    instance.name = name.into();
    model
        .set_instance(body, id, instance, &mut log)
        .expect("name the instance");
    id
}

struct Palette {
    oak: MaterialId,
    cedar: MaterialId,
    birch: MaterialId,
    wall: MaterialId,
    roof: MaterialId,
    glass: MaterialId,
    sign: MaterialId,
    lettering: MaterialId,
    leaf: MaterialId,
    bark: MaterialId,
    stone: MaterialId,
    door: MaterialId,
}

struct Stock {
    two_by_four: StockId,
    one_by_six: StockId,
    plywood: StockId,
}

fn make_materials(model: &mut Model, log: &mut ModelEdit) -> Palette {
    Palette {
        oak: add_material(model, log, "Oak", [0.58, 0.36, 0.20, 1.0]),
        cedar: add_material(model, log, "Cedar", [0.72, 0.45, 0.25, 1.0]),
        birch: add_material(model, log, "Birch Plywood", [0.85, 0.74, 0.55, 1.0]),
        wall: add_material(model, log, "Sage Paint", [0.55, 0.66, 0.52, 1.0]),
        roof: add_material(model, log, "Slate Roof", [0.28, 0.32, 0.38, 1.0]),
        glass: add_material(model, log, "Glass", [0.65, 0.82, 0.92, 0.35]),
        sign: add_material(model, log, "Sign Board", [0.16, 0.30, 0.32, 1.0]),
        lettering: add_material(model, log, "Lettering", [0.96, 0.85, 0.30, 1.0]),
        leaf: add_material(model, log, "Leaf", [0.25, 0.52, 0.24, 1.0]),
        bark: add_material(model, log, "Bark", [0.38, 0.28, 0.20, 1.0]),
        stone: add_material(model, log, "Path Stone", [0.62, 0.60, 0.56, 1.0]),
        door: add_material(model, log, "Door Red", [0.60, 0.24, 0.20, 1.0]),
    }
}

fn make_stock(model: &mut Model, log: &mut ModelEdit, palette: &Palette) -> Stock {
    let mut two_by_four = StockItem::board("2x4", 1.5 * IN, 3.5 * IN);
    two_by_four.nominal = "2x4".into();
    two_by_four.kind = drydock_kernel::stock_items::StockKind::Board {
        width: 3.5 * IN,
        lengths: vec![8.0 * 12.0 * IN],
    };
    two_by_four.material = Some(palette.oak);
    let two_by_four = model.add_stock_item(two_by_four, log).expect("2x4");

    let mut one_by_six = StockItem::board("1x6", 0.75 * IN, 5.5 * IN);
    one_by_six.nominal = "1x6".into();
    one_by_six.kind = drydock_kernel::stock_items::StockKind::Board {
        width: 5.5 * IN,
        lengths: vec![8.0 * 12.0 * IN],
    };
    one_by_six.material = Some(palette.cedar);
    let one_by_six = model.add_stock_item(one_by_six, log).expect("1x6");

    let mut plywood = StockItem::sheet("3/4 plywood", 0.75 * IN, 96.0 * IN, 48.0 * IN);
    plywood.nominal = "3/4".into();
    plywood.material = Some(palette.birch);
    let plywood = model.add_stock_item(plywood, log).expect("plywood");

    Stock {
        two_by_four,
        one_by_six,
        plywood,
    }
}

fn build_workshop(model: &mut Model, palette: &Palette, structure: TagId) -> InstanceId {
    let mut log = ModelEdit::new();
    let definition = add_definition(model, &mut log, "Workshop", true);
    let body = BodyId::Definition(definition);

    let piece = |model: &mut Model, name: &str, lo: DVec3, hi: DVec3, material: MaterialId| {
        let def = make_box_definition(model, name, lo, hi, material);
        add_instance(model, body, def, DMat4::IDENTITY, name);
    };

    // Floor slab, back wall and left wall. The walls stand on the slab and don't run into each
    // other: faces in the same plane would flicker.
    piece(
        model,
        "Floor",
        DVec3::new(-2.0, -1.5, 0.0),
        DVec3::new(2.0, 1.5, FLOOR),
        palette.stone,
    );
    piece(
        model,
        "Back Wall",
        DVec3::new(-2.0, 1.38, FLOOR),
        DVec3::new(2.0, 1.5, 2.3),
        palette.wall,
    );
    piece(
        model,
        "Left Wall",
        DVec3::new(-2.0, -1.5, FLOOR),
        DVec3::new(-1.88, 1.38, 2.3),
        palette.wall,
    );

    // Right wall with a window opening.
    piece(
        model,
        "Right Wall Front",
        DVec3::new(1.88, -1.5, FLOOR),
        DVec3::new(2.0, -0.6, 2.3),
        palette.wall,
    );
    piece(
        model,
        "Right Wall Back",
        DVec3::new(1.88, 0.4, FLOOR),
        DVec3::new(2.0, 1.38, 2.3),
        palette.wall,
    );
    piece(
        model,
        "Right Wall Below Window",
        DVec3::new(1.88, -0.6, FLOOR),
        DVec3::new(2.0, 0.4, 0.95),
        palette.wall,
    );
    piece(
        model,
        "Right Wall Above Window",
        DVec3::new(1.88, -0.6, 1.85),
        DVec3::new(2.0, 0.4, 2.3),
        palette.wall,
    );
    piece(
        model,
        "Window Glass",
        DVec3::new(1.92, -0.55, 1.0),
        DVec3::new(1.95, 0.35, 1.8),
        palette.glass,
    );

    // Front wall on the left with a door opening; the right side stays open.
    piece(
        model,
        "Front Wall Left",
        DVec3::new(-1.88, -1.5, FLOOR),
        DVec3::new(-1.55, -1.38, 2.3),
        palette.wall,
    );
    piece(
        model,
        "Front Wall Right",
        DVec3::new(-0.65, -1.5, FLOOR),
        DVec3::new(-0.3, -1.38, 2.3),
        palette.wall,
    );
    piece(
        model,
        "Front Wall Header",
        DVec3::new(-1.55, -1.5, 2.0),
        DVec3::new(-0.65, -1.38, 2.3),
        palette.wall,
    );
    piece(
        model,
        "Door",
        DVec3::new(-1.53, -1.49, FLOOR),
        DVec3::new(-0.67, -1.44, 1.97),
        palette.door,
    );

    // Front and back gables under the pitched roof.
    let gable = make_prism_definition(
        model,
        "Gable",
        &[
            DVec3::new(-2.0, 0.0, 0.0),
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(0.0, 1.2, 0.0),
        ],
        0.12,
        palette.wall,
    );
    let gable_turn = DMat4::from_rotation_x(FRAC_PI_2);
    add_instance(
        model,
        body,
        gable,
        DMat4::from_translation(DVec3::new(0.0, -1.38, 2.3)) * gable_turn,
        "Front Gable",
    );
    add_instance(
        model,
        body,
        gable,
        DMat4::from_translation(DVec3::new(0.0, 1.5, 2.3)) * gable_turn,
        "Back Gable",
    );

    // Pitched roof: two slabs sliding down from the ridge at z = 3.5.
    let slope = (2.2_f64 * 2.2 + 1.25 * 1.25).sqrt();
    let pitch = (1.25_f64).atan2(2.2);
    let roof_right = make_box_definition(
        model,
        "Roof Right",
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(slope, 3.4, 0.08),
        palette.roof,
    );
    add_instance(
        model,
        body,
        roof_right,
        DMat4::from_translation(DVec3::new(0.0, -1.7, 3.5)) * DMat4::from_rotation_y(pitch),
        "Roof Right",
    );
    let roof_left = make_box_definition(
        model,
        "Roof Left",
        DVec3::new(0.0, 0.0, -0.08),
        DVec3::new(slope, 3.4, 0.0),
        palette.roof,
    );
    add_instance(
        model,
        body,
        roof_left,
        DMat4::from_translation(DVec3::new(0.0, -1.7, 3.5)) * DMat4::from_rotation_y(PI - pitch),
        "Roof Left",
    );
    piece(
        model,
        "Ridge Cap",
        DVec3::new(-0.08, -1.75, 3.53),
        DVec3::new(0.08, 1.75, 3.61),
        palette.roof,
    );

    let root = add_instance(model, BodyId::Root, definition, DMat4::IDENTITY, "Workshop");
    assign_tag(model, root, structure);
    root
}

fn assign_tag(model: &mut Model, instance: InstanceId, tag: TagId) {
    model
        .assign_tag(instance, Some(tag), &mut ModelEdit::new())
        .expect("a valid tag assignment");
}

fn board_params(stock: StockId, length: f64, rip: Option<f64>, ends: [EndCut; 2]) -> PartParams {
    let mut params = BoardParams::new(stock, length);
    params.rip = rip;
    params.ends = ends;
    params.into()
}

fn build_workbench(model: &mut Model, stock: &Stock, furniture: TagId) -> InstanceId {
    let mut log = ModelEdit::new();
    let definition = add_definition(model, &mut log, "Workbench", true);
    let body = BodyId::Definition(definition);

    let leg_params = PartParams::Board(BoardParams::new(stock.two_by_four, 0.87));
    let leg_turn = DMat4::from_rotation_y(-FRAC_PI_2);
    let legs = [
        (-0.7419, -0.33),
        (-0.7419, 0.2411),
        (0.78, -0.33),
        (0.78, 0.2411),
    ];
    for (x, y) in legs {
        add_part(
            model,
            body,
            &leg_params,
            DMat4::from_translation(DVec3::new(x, y, 0.0)) * leg_turn,
            "Leg",
        );
    }

    let rail_params = PartParams::Board(BoardParams::new(stock.two_by_four, 1.4838));
    for y in [-0.33, 0.2411] {
        for z in [0.2619, 0.8319] {
            add_part(
                model,
                body,
                &rail_params,
                DMat4::from_translation(DVec3::new(-0.7419, y, z)),
                "Rail",
            );
        }
    }

    let mitre = [EndCut::new(45.0, 0.0), EndCut::new(45.0, 0.0)];
    let frame_long = board_params(stock.one_by_six, 1.6, Some(0.06), mitre);
    let frame_side = board_params(stock.one_by_six, 0.7, Some(0.06), mitre);
    let top_z = 0.87;
    add_part(
        model,
        body,
        &frame_long,
        DMat4::from_translation(DVec3::new(-0.8, -0.35, top_z)),
        "Frame",
    );
    add_part(
        model,
        body,
        &frame_long,
        DMat4::from_translation(DVec3::new(0.8, 0.35, top_z)) * DMat4::from_rotation_z(PI),
        "Frame",
    );
    add_part(
        model,
        body,
        &frame_side,
        DMat4::from_translation(DVec3::new(-0.8, 0.35, top_z)) * DMat4::from_rotation_z(-FRAC_PI_2),
        "Frame",
    );
    add_part(
        model,
        body,
        &frame_side,
        DMat4::from_translation(DVec3::new(0.8, -0.35, top_z)) * DMat4::from_rotation_z(FRAC_PI_2),
        "Frame",
    );

    let top = PartParams::Panel(PanelParams::new(stock.plywood, 1.48, 0.58));
    add_part(
        model,
        body,
        &top,
        DMat4::from_translation(DVec3::new(-0.74, -0.29, top_z)),
        "Top",
    );
    let shelf = PartParams::Panel(PanelParams::new(stock.plywood, 1.48, 0.60));
    add_part(
        model,
        body,
        &shelf,
        DMat4::from_translation(DVec3::new(-0.74, -0.30, 0.30)),
        "Shelf",
    );

    let root = add_instance(
        model,
        BodyId::Root,
        definition,
        DMat4::from_translation(DVec3::new(1.15, -2.35, 0.0)),
        "Workbench",
    );
    assign_tag(model, root, furniture);
    root
}

fn build_sign(model: &mut Model, palette: &Palette, structure: TagId) -> InstanceId {
    let mut log = ModelEdit::new();
    let definition = add_definition(model, &mut log, "Sign", true);
    let body = BodyId::Definition(definition);
    build_box(
        model,
        body,
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(2.0, 0.06, 0.46),
    );

    let front = {
        let ctx = model.body(body).expect("the body").geometry();
        ctx.faces()
            .map(|(id, _)| id)
            .find(|&id| {
                ctx.face_plane(id)
                    .is_some_and(|plane| plane.normal.dot(-DVec3::Y) > 0.99)
            })
            .expect("the front face")
    };
    let frame =
        text_frame(model.body(body).expect("the body").geometry(), front).expect("a text frame");
    let size = 0.30;
    let outline = text_outline(ROBOTO, "WORKSHOP", size, size / 200.0).expect("an outline");
    let loops = place_loops(&outline, &frame, DVec3::new(1.0, 0.0, 0.23));
    let mut undo = UndoStack::new();
    let text = text_3d(
        model,
        body,
        front,
        &loops,
        TextMode::Emboss,
        0.035,
        &mut undo,
        "3D Text",
    )
    .expect("embossed letters");

    paint_all(model, body, palette.sign);
    let letter_faces: Vec<Entity> = text
        .caps
        .iter()
        .chain(&text.sides)
        .map(|&id| Entity::Face(id))
        .collect();
    paint(
        model,
        body,
        &letter_faces,
        Side::Front,
        Some(palette.lettering),
        &mut undo,
        "Paint",
    )
    .expect("paint the letters");

    let root = add_instance(
        model,
        BodyId::Root,
        definition,
        DMat4::from_translation(DVec3::new(-1.0, -1.55, 2.34)),
        "Sign",
    );
    assign_tag(model, root, structure);
    root
}

fn build_outdoors(model: &mut Model, palette: &Palette, garden: TagId) -> Vec<InstanceId> {
    let trunk = make_box_definition(
        model,
        "TreeTrunk",
        DVec3::new(-0.09, -0.09, 0.0),
        DVec3::new(0.09, 0.09, 1.0),
        palette.bark,
    );
    let crown_points = shapes::circle(DVec3::new(0.0, 0.0, 0.95), DVec3::Z, DVec3::X, 0.55, 8);
    let crown = make_prism_definition(model, "TreeCrown", &crown_points, 1.35, palette.leaf);

    let mut log = ModelEdit::new();
    let tree = add_definition(model, &mut log, "Tree", false);
    let tree_body = BodyId::Definition(tree);
    add_instance(model, tree_body, trunk, DMat4::IDENTITY, "Trunk");
    add_instance(model, tree_body, crown, DMat4::IDENTITY, "Crown");

    let trees = [
        (DVec3::new(-3.3, 0.8, 0.0), 0.3, 1.0),
        (DVec3::new(3.6, 2.2, 0.0), 1.1, 1.15),
        (DVec3::new(-3.2, -2.3, 0.0), 2.0, 0.85),
    ];
    let mut placed = Vec::new();
    for (center, turn, scale) in trees {
        let transform = DMat4::from_translation(center)
            * DMat4::from_rotation_z(turn)
            * DMat4::from_scale(DVec3::splat(scale));
        let id = add_instance(model, BodyId::Root, tree, transform, "Tree");
        assign_tag(model, id, garden);
        placed.push(id);
    }

    let post = make_box_definition(
        model,
        "FencePost",
        DVec3::new(-0.07, -0.07, 0.0),
        DVec3::new(0.07, 0.07, 1.1),
        palette.cedar,
    );
    for y in [-2.8, -1.9, -1.0, -0.1, 0.8] {
        let id = add_instance(
            model,
            BodyId::Root,
            post,
            DMat4::from_translation(DVec3::new(3.0, y, 0.0)),
            "Fence Post",
        );
        assign_tag(model, id, garden);
        placed.push(id);
    }

    let paving = make_box_definition(
        model,
        "PavingStone",
        DVec3::new(-0.25, -0.20, 0.0),
        DVec3::new(0.25, 0.20, 0.05),
        palette.stone,
    );
    let stones = [
        (DVec3::new(-1.05, -1.95, 0.0), 0.0),
        (DVec3::new(-1.10, -2.45, 0.0), 0.05),
        (DVec3::new(-1.02, -2.95, 0.0), -0.04),
        (DVec3::new(-0.95, -3.45, 0.0), 0.02),
    ];
    for (center, turn) in stones {
        let id = add_instance(
            model,
            BodyId::Root,
            paving,
            DMat4::from_translation(center) * DMat4::from_rotation_z(turn),
            "Paving Stone",
        );
        assign_tag(model, id, garden);
        placed.push(id);
    }
    placed
}

fn apply_settings(model: &mut Model) {
    let mut log = ModelEdit::new();
    let shadows = ShadowSettings {
        time: LocalTime::new(2026, 6, 21, 10, 0).expect("a summer morning"),
        shadows: true,
        on_ground: true,
        ..ShadowSettings::default()
    };
    model
        .set_shadow_settings(shadows, &mut log)
        .expect("valid shadow settings");
    model
        .set_geolocation(
            Geolocation {
                latitude: 47.6,
                longitude: -122.3,
                north_angle: 0.0,
                utc_offset: -7.0,
            },
            &mut log,
        )
        .expect("a valid geolocation");
    model
        .set_length_format(LengthFormat::Architectural { denominator: 16 }, &mut log)
        .expect("a valid length format");
}

/// The whole example model. The same every call: no clock, random numbers or environment.
pub fn build() -> Model {
    let mut model = Model::new();
    let mut log = ModelEdit::new();
    let palette = make_materials(&mut model, &mut log);
    let stock = make_stock(&mut model, &mut log, &palette);
    let structure = model.add_tag("Structure", &mut log).expect("a tag");
    let furniture = model.add_tag("Furniture", &mut log).expect("a tag");
    let garden = model.add_tag("Garden", &mut log).expect("a tag");

    build_workshop(&mut model, &palette, structure);
    build_workbench(&mut model, &stock, furniture);
    build_sign(&mut model, &palette, structure);
    build_outdoors(&mut model, &palette, garden);
    apply_settings(&mut model);
    model
}
