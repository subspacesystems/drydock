// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The Entity Info panel: a description of the whole selection in the open body (what it
//! is, its length, area, size and materials, and for one group or component its names),
//! with fields to rename the definition and the instance. Kept apart from `App` so tests
//! can drive it with `egui_kittest`; the panel returns what the user asked for and the app
//! applies it through the editor.
//!
//! It always describes the whole selection and lives in a docked panel or its own window,
//! never at the click position in the viewport.
//!
//! Behaviour: `docs/specs/m6-entity-info.md`.

use drydock_kernel::editpath::EditPath;
use drydock_kernel::model::{BodyId, DefinitionId, InstanceId, MaterialId, Model};
use drydock_kernel::select::Entity;
use drydock_kernel::stock_items::StockId;
use drydock_kernel::tags::TagId;
use drydock_kernel::tools::scale::bounds;
use drydock_kernel::units::Unit;
use eframe::egui::{self, TextWrapMode};
use glam::{DMat4, DVec3};

use crate::helpers::{field_escape, name_field};
use crate::solid_ui::{can_repair, placed_volume, status_rows_numbered};

/// What the selection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoKind {
    Nothing,
    Edges,
    Faces,
    Groups,
    Components,
    Mixed,
}

/// A value over several entities: all the same, or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shared<T> {
    Same(T),
    Varies,
}

/// The names and material of the one selected group or component.
#[derive(Clone, Debug, PartialEq)]
pub struct InstanceInfo {
    pub id: InstanceId,
    pub definition: DefinitionId,
    pub group: bool,
    pub definition_name: String,
    pub instance_name: String,
    pub material: Option<MaterialId>,
    /// Instances of the definition in the whole model.
    pub copies: usize,
}

/// What the panel shows for a selection.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityInfo {
    pub kind: InfoKind,
    /// Selected entities the body has, by kind.
    pub edges: usize,
    pub faces: usize,
    pub instances: usize,
    /// Total length of the edges, in meters, when only edges are selected.
    pub length: Option<f64>,
    /// Total area of the faces (holes left out), in square meters, when only faces are
    /// selected.
    pub area: Option<f64>,
    /// The faces' front and back materials (`None` inside = the default material), when
    /// only faces are selected.
    pub front: Option<Shared<Option<MaterialId>>>,
    pub back: Option<Shared<Option<MaterialId>>>,
    /// Extent along the body's x, y and z of the box around the selection, when it has one.
    pub size: Option<DVec3>,
    /// When the selection is exactly one instance.
    pub instance: Option<InstanceInfo>,
}

/// Describe `selection` in `body`.
pub fn describe(model: &Model, body: BodyId, selection: &[Entity]) -> EntityInfo {
    let Some(target) = model.body(body) else {
        return EntityInfo {
            kind: InfoKind::Nothing,
            edges: 0,
            faces: 0,
            instances: 0,
            length: None,
            area: None,
            front: None,
            back: None,
            size: None,
            instance: None,
        };
    };

    let mut kept = Vec::with_capacity(selection.len());
    let mut edge_ids = Vec::new();
    let mut face_ids = Vec::new();
    let mut instance_ids = Vec::new();
    for entity in selection {
        match *entity {
            Entity::Edge(id) if target.geometry().edge(id).is_some() => {
                edge_ids.push(id);
                kept.push(*entity);
            }
            Entity::Face(id) if target.geometry().face(id).is_some() => {
                face_ids.push(id);
                kept.push(*entity);
            }
            Entity::Instance(id) if target.instance(id).is_some() => {
                instance_ids.push(id);
                kept.push(*entity);
            }
            _ => {}
        }
    }
    let edges = edge_ids.len();
    let faces = face_ids.len();
    let instances = instance_ids.len();

    let kind = match (edges > 0, faces > 0, instances > 0) {
        (false, false, false) => InfoKind::Nothing,
        (true, false, false) => InfoKind::Edges,
        (false, true, false) => InfoKind::Faces,
        (false, false, _) => {
            let groups = instance_ids
                .iter()
                .filter(|id| {
                    target
                        .instance(**id)
                        .and_then(|instance| model.definition(instance.definition))
                        .is_some_and(|definition| definition.group)
                })
                .count();
            if groups == instances {
                InfoKind::Groups
            } else if groups == 0 {
                InfoKind::Components
            } else {
                InfoKind::Mixed
            }
        }
        _ => InfoKind::Mixed,
    };

    let length = (kind == InfoKind::Edges).then(|| {
        let geometry = target.geometry();
        edge_ids
            .iter()
            .filter_map(|id| {
                let edge = geometry.edge(*id)?;
                let a = geometry.vertex(edge.ends[0])?.position;
                let b = geometry.vertex(edge.ends[1])?.position;
                Some((b - a).length())
            })
            .sum()
    });

    let area = (kind == InfoKind::Faces).then(|| {
        let geometry = target.geometry();
        face_ids
            .iter()
            .filter_map(|id| {
                let face = geometry.face(*id)?;
                let outer =
                    drydock_kernel::geom::area_vector(&geometry.loop_points(&face.outer)).length();
                let holes: f64 = face
                    .inner
                    .iter()
                    .map(|hole| {
                        drydock_kernel::geom::area_vector(&geometry.loop_points(hole)).length()
                    })
                    .sum();
                Some(outer - holes)
            })
            .sum()
    });

    let shared =
        |ids: &[drydock_kernel::topology::FaceId],
         side: fn(&drydock_kernel::model::FaceMaterials) -> Option<MaterialId>| {
            let mut materials = ids.iter().map(|id| side(&target.face_materials(*id)));
            let first = materials.next()?;
            let mut shared = Some(first);
            for material in materials {
                if Some(material) != shared {
                    shared = None;
                    break;
                }
            }
            Some(match shared {
                Some(value) => Shared::Same(value),
                None => Shared::Varies,
            })
        };
    let front = (kind == InfoKind::Faces)
        .then(|| shared(&face_ids, |m| m.front))
        .flatten();
    let back = (kind == InfoKind::Faces)
        .then(|| shared(&face_ids, |m| m.back))
        .flatten();

    let size = bounds(model, body, &kept).map(|box_| box_.max - box_.min);

    let instance = if kept.len() == 1 && instances == 1 {
        instance_ids.first().and_then(|id| {
            let instance = target.instance(*id)?;
            let definition = model.definition(instance.definition);
            Some(InstanceInfo {
                id: *id,
                definition: instance.definition,
                group: definition.is_some_and(|definition| definition.group),
                definition_name: definition.map_or_else(String::new, |d| d.name.clone()),
                instance_name: instance.name.clone(),
                material: instance.material,
                copies: model.instances_of(instance.definition).len(),
            })
        })
    } else {
        None
    };

    EntityInfo {
        kind,
        edges,
        faces,
        instances,
        length,
        area,
        front,
        back,
        size,
        instance,
    }
}

/// The panel's title line for `info`: "No Selection", "Edge", "3 Edges", ...
pub fn title(info: &EntityInfo) -> String {
    fn plural(n: usize, one: &str, many: &str) -> String {
        if n == 1 {
            one.to_string()
        } else {
            format!("{n} {many}")
        }
    }
    match info.kind {
        InfoKind::Nothing => "No Selection".to_string(),
        InfoKind::Edges => plural(info.edges, "Edge", "Edges"),
        InfoKind::Faces => plural(info.faces, "Face", "Faces"),
        InfoKind::Groups => plural(info.instances, "Group", "Groups"),
        InfoKind::Components => plural(info.instances, "Component", "Components"),
        InfoKind::Mixed => format!("{} Entities", info.edges + info.faces + info.instances),
    }
}

/// An area in square meters as text in `unit`'s square.
pub fn format_area(square_meters: f64, unit: Unit) -> String {
    let suffix = match unit {
        Unit::Millimeter => "mm²",
        Unit::Centimeter => "cm²",
        Unit::Meter => "m²",
        Unit::Inch => "in²",
        Unit::Foot => "ft²",
    };
    if !square_meters.is_finite() {
        return format!("0{suffix}");
    }
    let meters = drydock_kernel::units::meters_per(unit);
    let value = square_meters / (meters * meters);
    let mut text = format!("{value:.2}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    format!("{text}{suffix}")
}

/// A material's name for the panel: "Default" for `None`, "Varies", or the material's
/// name (`"?"` when the model doesn't have it).
pub fn material_label(model: &Model, material: Shared<Option<MaterialId>>) -> String {
    match material {
        Shared::Same(None) => "Default".to_string(),
        Shared::Same(Some(id)) => model
            .material(id)
            .map_or_else(|| "?".to_string(), |material| material.name.clone()),
        Shared::Varies => "Varies".to_string(),
    }
}

/// The tag shared by the group and component instances in `selection` that `body` has:
/// `None` when there are none, else `Same(tag)` (`Same(None)` = untagged) or `Varies`.
/// Behaviour: `docs/specs/m10-tags-assign.md`.
pub fn selection_tag(
    model: &Model,
    body: BodyId,
    selection: &[Entity],
) -> Option<Shared<Option<TagId>>> {
    let target = model.body(body)?;
    let mut tags = selection.iter().filter_map(|entity| match *entity {
        Entity::Instance(id) if target.instance(id).is_some() => Some(model.instance_tag(id)),
        _ => None,
    });
    let first = tags.next()?;
    for tag in tags {
        if tag != first {
            return Some(Shared::Varies);
        }
    }
    Some(Shared::Same(first))
}

/// The Tag dropdown's text for `tag`: "No tag", "Mixed", or the tag's name ("?" when the
/// model doesn't have it).
pub fn tag_label(model: &Model, tag: Shared<Option<TagId>>) -> String {
    match tag {
        Shared::Same(None) => "No tag".to_string(),
        Shared::Same(Some(id)) => model
            .tag(id)
            .map_or_else(|| "?".to_string(), |tag| tag.name.clone()),
        Shared::Varies => "Mixed".to_string(),
    }
}

/// The Tag row: the label on the left, then a dropdown as wide as the space left in the
/// row. Long names are truncated in the box and in the menu so they never widen the panel.
fn tag_row(
    ui: &mut egui::Ui,
    shared: Shared<Option<TagId>>,
    model: &Model,
    action: &mut Option<InfoAction>,
) {
    ui.horizontal(|ui| {
        ui.label("Tag");
        let width = ui.available_width().max(60.0);
        let text = tag_label(model, shared);
        let enabled = ui.is_enabled();
        let combo = egui::ComboBox::from_id_salt("entity_info_tag")
            .width(width)
            .truncate()
            .selected_text(text.clone())
            .show_ui(ui, |ui| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                let current = matches!(shared, Shared::Same(None));
                if ui.selectable_label(current, "No tag").clicked() && !current && action.is_none()
                {
                    *action = Some(InfoAction::SetTag(None));
                }
                for id in crate::tags_panel::listed_tags(model) {
                    let Some(tag) = model.tag(id) else {
                        continue;
                    };
                    let current = matches!(shared, Shared::Same(Some(selected)) if selected == id);
                    if ui.selectable_label(current, &tag.name).clicked()
                        && !current
                        && action.is_none()
                    {
                        *action = Some(InfoAction::SetTag(Some(id)));
                    }
                }
            });
        combo.response.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, "Tag");
            info.current_text_value = Some(text.clone());
            info
        });
    });
}

/// What the user asked for in the panel this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum InfoAction {
    RenameDefinition(DefinitionId, String),
    RenameInstance(InstanceId, String),
    /// The Repair button for this group or component (`docs/specs/m7-solid-ui.md`).
    Repair(InstanceId),
    /// A choice in the Tag dropdown: give every selected group and component this tag
    /// (`None` = "No tag").
    SetTag(Option<TagId>),
    /// A choice in the Made from dropdown: the definition is made from this stock item
    /// (`None` = none) (`docs/specs/m14-stock-ui.md`).
    SetMadeFrom(DefinitionId, Option<StockId>),
    /// An edit in the board or panel rows: give this instance these values
    /// (`docs/specs/m14-board-entity-info.md`).
    SetBoard(InstanceId, drydock_kernel::board::PartParams),
    /// As `SetBoard`, for a part that was scaled by hand and whose size was typed: the axes
    /// marked are real sizes in the new values (`Model::set_real_board_params`,
    /// `docs/specs/m21-stock-scale-stale.md`).
    SetBoardReal(InstanceId, drydock_kernel::board::PartParams, [bool; 3]),
}

/// The Made from row for the one selected group or component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeFromState {
    pub definition: DefinitionId,
    /// What the definition is made from now.
    pub stock: Option<StockId>,
    /// The dropdown can be used: the definition is a solid (`SolidReport::is_solid`) and is
    /// not a board or panel (`Model::is_parametric`).
    pub enabled: bool,
}

/// The Made from row for `status` (the solid check of the one selected instance, see
/// `solid_ui::solid_status`): its definition, what it is made from, and whether the row is
/// enabled.
pub fn made_from_state(model: &Model, status: &crate::solid_ui::SolidStatus) -> MadeFromState {
    let definition = status.definition;
    MadeFromState {
        definition,
        stock: model.made_from(definition),
        enabled: status.report.is_solid() && !model.is_parametric(definition),
    }
}

/// The Made from dropdown's text: `None` for no stock item, the item's name, `?` for an id
/// the model doesn't have.
pub fn made_from_label(model: &Model, stock: Option<StockId>) -> String {
    match stock {
        None => "None".to_string(),
        Some(id) => model
            .stock_item(id)
            .map(|item| item.name.clone())
            .unwrap_or_else(|| "?".to_string()),
    }
}

/// The Made from row: the label on the left, then a dropdown of the model's stock items.
fn made_from_row(
    ui: &mut egui::Ui,
    state: &MadeFromState,
    model: &Model,
    action: &mut Option<InfoAction>,
) {
    let text = made_from_label(model, state.stock);
    ui.add_enabled_ui(state.enabled, |ui| {
        ui.horizontal(|ui| {
            ui.label("Made from");
            let width = ui.available_width().max(60.0);
            let enabled = ui.is_enabled();
            let combo = egui::ComboBox::from_id_salt("entity_info_made_from")
                .width(width)
                .truncate()
                .selected_text(text.clone())
                .show_ui(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                    let current = state.stock.is_none();
                    if ui.selectable_label(current, "None").clicked()
                        && !current
                        && action.is_none()
                    {
                        *action = Some(InfoAction::SetMadeFrom(state.definition, None));
                    }
                    for (id, item) in model.stock_items() {
                        let current = state.stock == Some(id);
                        if ui.selectable_label(current, &item.name).clicked()
                            && !current
                            && action.is_none()
                        {
                            *action = Some(InfoAction::SetMadeFrom(state.definition, Some(id)));
                        }
                    }
                });
            combo.response.widget_info(|| {
                let mut info =
                    egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, "Made from");
                info.current_text_value = Some(text.clone());
                info
            });
        });
    });
}

/// The panel's state between frames: the name fields' text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityInfoPanel {
    pub definition_name: String,
    pub instance_name: String,
    /// The instance and the names the fields were last filled from.
    pub shown: Option<(InstanceId, String, String)>,
    /// The last description, so a frame doesn't redo it (`docs/specs/m6-panel-speed.md`).
    pub cache: DescribeCache,
    /// The last solid check, so a frame doesn't redo it (`docs/specs/m7-solid-ui.md`).
    pub solid: crate::solid_ui::SolidCache,
    /// The board and panel fields' text (`crate::board_info`).
    pub board: crate::board_info::BoardForm,
    /// Maps the open body's coordinates to world coordinates (`set_context`).
    pub context: DMat4,
}

impl EntityInfoPanel {
    /// Remember where the open body of `path` is placed, for the rows that measure an
    /// instance as placed (`docs/specs/m23-volume-stretch.md`).
    pub fn set_context(&mut self, model: &Model, path: &EditPath) {
        self.context = path.transform(model).unwrap_or(DMat4::IDENTITY);
    }
}

/// The last `describe` result, reused while the model (`Model::cache_key`), the body and
/// the selection are the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DescribeCache {
    key: Option<((u64, u64), BodyId, Vec<Entity>)>,
    info: Option<EntityInfo>,
    computed: u64,
}

impl DescribeCache {
    /// `describe(model, body, selection)`, computed only when one of them changed since
    /// the last call.
    pub fn get(&mut self, model: &Model, body: BodyId, selection: &[Entity]) -> &EntityInfo {
        let key = (model.cache_key(), body, selection.to_vec());
        if !self.key.as_ref().is_some_and(|current| *current == key) {
            self.info = Some(describe(model, body, selection));
            self.key = Some(key);
            self.computed += 1;
        }
        self.info
            .as_ref()
            .expect("the description exists once the key does")
    }

    /// How many times `get` computed a description.
    pub fn computed(&self) -> u64 {
        self.computed
    }
}

/// Draw the panel into `ui` for `selection` in `body`, lengths and areas in `model`'s length
/// format (`docs/specs/m6-units-ui.md`). `Some` on the frame the user renames something.
pub fn entity_info_panel(
    ui: &mut egui::Ui,
    panel: &mut EntityInfoPanel,
    model: &Model,
    body: BodyId,
    selection: &[Entity],
) -> Option<InfoAction> {
    let format = model.length_format();
    let info = panel.cache.get(model, body, selection).clone();
    let board = crate::board_info::board_info(model, body, selection);
    let mut action = None;

    if let Some(instance) = &info.instance {
        let current = Some((
            instance.id,
            instance.definition_name.clone(),
            instance.instance_name.clone(),
        ));
        if panel.shown != current {
            panel.definition_name = instance.definition_name.clone();
            panel.instance_name = instance.instance_name.clone();
            panel.shown = current;
        }
    } else {
        panel.shown = None;
        panel.definition_name.clear();
        panel.instance_name.clear();
    }

    ui.label(title(&info));

    if info.kind == InfoKind::Edges {
        number_row(
            ui,
            "Length",
            &drydock_kernel::units::format_with(info.length.unwrap_or(0.0), format),
        );
    }

    if info.kind == InfoKind::Faces {
        number_row(
            ui,
            "Area",
            &drydock_kernel::units::format_area_with(info.area.unwrap_or(0.0), format),
        );
        value_row(
            ui,
            "Front",
            &material_label(model, info.front.unwrap_or(Shared::Same(None))),
        );
        value_row(
            ui,
            "Back",
            &material_label(model, info.back.unwrap_or(Shared::Same(None))),
        );
    }

    if let Some(instance) = &info.instance {
        if instance.group {
            let response = name_field(ui, "Name", &mut panel.definition_name);
            commit_definition(ui, panel, instance, response, &mut action);
        } else {
            let response = name_field(ui, "Definition", &mut panel.definition_name);
            commit_definition(ui, panel, instance, response, &mut action);
            let response = name_field(ui, "Instance", &mut panel.instance_name);
            commit_instance(ui, panel, instance, response, &mut action);
        }
        value_row(
            ui,
            "Material",
            &material_label(model, Shared::Same(instance.material)),
        );
        if !instance.group {
            number_row(ui, "In model", &instance.copies.to_string());
        }
    }

    if let Some(shared) = selection_tag(model, body, selection) {
        tag_row(ui, shared, model, &mut action);
    }

    let solid = panel.solid.get(model, body, selection).cloned();
    if let Some(mut status) = solid {
        let placement = model
            .body(body)
            .and_then(|b| b.instance(status.instance))
            .map(|instance| panel.context * instance.transform)
            .unwrap_or(panel.context);
        if let Some(volume) = status.report.volume {
            status.report.volume = Some(placed_volume(volume, placement));
        }
        for (label, value, numeric) in status_rows_numbered(&status, format) {
            if numeric {
                number_row(ui, &label, &value);
            } else {
                value_row(ui, &label, &value);
            }
        }
        let button = ui.add_enabled(can_repair(&status), egui::Button::new("Repair"));
        if button.clicked() && action.is_none() {
            action = Some(InfoAction::Repair(status.instance));
        }
        made_from_row(ui, &made_from_state(model, &status), model, &mut action);
    }

    if let Some(board) = &board {
        crate::board_info::board_rows(ui, &mut panel.board, board, model, &mut action);
    }

    if board.is_none()
        && let Some(size) = info.size
    {
        number_row(
            ui,
            "Width",
            &drydock_kernel::units::format_with(size.x, format),
        );
        number_row(
            ui,
            "Depth",
            &drydock_kernel::units::format_with(size.y, format),
        );
        number_row(
            ui,
            "Height",
            &drydock_kernel::units::format_with(size.z, format),
        );
    }

    if action.is_some() {
        panel.shown = None;
    }
    action
}

fn value_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.label(value);
    });
}

/// A `value_row` whose value is a number: monospace, the label stays proportional
/// (`docs/specs/m10-brand-numbers.md`).
fn number_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.monospace(value);
    });
}

fn commit_definition(
    ui: &egui::Ui,
    panel: &mut EntityInfoPanel,
    instance: &InstanceInfo,
    response: egui::Response,
    action: &mut Option<InfoAction>,
) {
    if field_escape(ui, &response) {
        panel.definition_name = instance.definition_name.clone();
    } else if response.lost_focus() {
        let name = panel.definition_name.trim();
        if name.is_empty() || name == instance.definition_name {
            panel.definition_name = instance.definition_name.clone();
        } else if action.is_none() {
            *action = Some(InfoAction::RenameDefinition(
                instance.definition,
                name.to_string(),
            ));
        }
    }
}

fn commit_instance(
    ui: &egui::Ui,
    panel: &mut EntityInfoPanel,
    instance: &InstanceInfo,
    response: egui::Response,
    action: &mut Option<InfoAction>,
) {
    if field_escape(ui, &response) {
        panel.instance_name = instance.instance_name.clone();
    } else if response.lost_focus() {
        let name = panel.instance_name.trim();
        if name == instance.instance_name {
            panel.instance_name = instance.instance_name.clone();
        } else if action.is_none() {
            *action = Some(InfoAction::RenameInstance(instance.id, name.to_string()));
        }
    }
}
