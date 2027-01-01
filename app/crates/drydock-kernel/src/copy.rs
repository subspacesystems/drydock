// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Copy: take a snapshot of a selection (the clipboard) and put copies of it into a body,
//! stuck to the geometry there, as one undo step. Used by Move with copy and by
//! Cut / Copy / Paste.
//!
//! Behaviour: `docs/specs/m4-copy.md`.

use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat4, DVec3};

use crate::board::PartParams;
use crate::component::unique_definition_name;
use crate::explode::{ExplodeError, explode_inner};
use crate::geom;
use crate::meta::{AttrValue, Source, SourceTarget};
use crate::model::{
    Body, BodyId, DefinitionId, DefinitionInfo, FaceMaterials, Instance, InstanceId, Material,
    MaterialId, Model, ModelEdit, ModelError, ModelRecord, ModelViolation, UndoStack, has_entity,
};
use crate::paint::unique_material_name;
use crate::select::Entity;
use crate::stock_items::{StockId, StockRecord, unique_stock_name};
use crate::topology::{
    CurveId, EdgeId, EdgeUse, Face, FaceId, Loop, TopoError, VertexId, Violation,
};

/// Why a copy, extract or insert was refused. The model and the undo stack are unchanged.
#[derive(Clone, Debug, PartialEq)]
pub enum CopyError {
    /// Nothing is selected, or the clipboard holds nothing.
    Empty,
    /// The body doesn't have this edge, face or instance (the first one in selection order).
    Missing(Entity),
    /// The matrix is not finite, not affine, or (nearly) singular.
    BadMatrix,
    /// The model refused a record (also: the body doesn't exist, or a cycle of instances).
    Model(ModelError),
    /// The result would add these `Model::validate` violations (a source's own violations are
    /// carried, not added).
    Invalid(Vec<ModelViolation>),
}

/// A self-contained snapshot of a selection: its geometry, face materials and instances in
/// the source body's coordinates, with every definition and material they reach.
#[derive(Clone, Debug, PartialEq)]
pub struct Clipboard {
    model: Model,
}

impl Clipboard {
    /// The snapshot as a model: its root holds the copied selection; its definitions and
    /// materials are exact copies of the source's, under the source's ids.
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Whether the snapshot has no edge, face or instance.
    pub fn is_empty(&self) -> bool {
        let root = self.model.root();
        root.geometry().edge_count() == 0
            && root.geometry().face_count() == 0
            && root.instances().next().is_none()
    }

    /// The smallest axis-aligned box (min, max) around every copied vertex and every vertex
    /// the copied instances show, in the source body's coordinates; `None` if there are none.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let root = self.model.root();
        let mut selection = Vec::new();
        selection.extend(root.geometry().edges().map(|(id, _)| Entity::Edge(id)));
        selection.extend(root.geometry().faces().map(|(id, _)| Entity::Face(id)));
        selection.extend(root.instances().map(|(id, _)| Entity::Instance(id)));
        crate::tools::scale::bounds(&self.model, BodyId::Root, &selection)
            .map(|bounds| (bounds.min, bounds.max))
    }
}

pub(crate) fn copy_loop(loop_: &Loop, edges: &BTreeMap<EdgeId, EdgeId>) -> Loop {
    Loop {
        uses: loop_
            .uses
            .iter()
            .map(|use_| EdgeUse {
                edge: edges[&use_.edge],
                reversed: use_.reversed,
            })
            .collect(),
    }
}

pub(crate) fn copy_face(face: &Face, edges: &BTreeMap<EdgeId, EdgeId>) -> Face {
    Face {
        outer: copy_loop(&face.outer, edges),
        inner: face.inner.iter().map(|l| copy_loop(l, edges)).collect(),
    }
}

fn add_loop_edges(loop_: &Loop, edges: &mut BTreeSet<EdgeId>) {
    edges.extend(loop_.uses.iter().map(|use_| use_.edge));
}

fn reachable_definitions(
    model: &Model,
    roots: impl IntoIterator<Item = DefinitionId>,
) -> BTreeSet<DefinitionId> {
    let mut found = BTreeSet::new();
    let mut stack: Vec<DefinitionId> = roots.into_iter().collect();
    while let Some(definition) = stack.pop() {
        if !found.insert(definition) {
            continue;
        }
        if let Some(body) = model.body(BodyId::Definition(definition)) {
            stack.extend(body.instances().map(|(_, instance)| instance.definition));
        }
    }
    found
}

/// Definitions with every definition their instances place before them.
fn definition_order(model: &Model, roots: &BTreeSet<DefinitionId>) -> Vec<DefinitionId> {
    fn visit(
        model: &Model,
        definition: DefinitionId,
        seen: &mut BTreeSet<DefinitionId>,
        order: &mut Vec<DefinitionId>,
    ) {
        if !seen.insert(definition) {
            return;
        }
        if let Some(body) = model.body(BodyId::Definition(definition)) {
            for (_, instance) in body.instances() {
                visit(model, instance.definition, seen, order);
            }
        }
        order.push(definition);
    }

    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for &definition in roots {
        visit(model, definition, &mut seen, &mut order);
    }
    order
}

fn used_materials(body: &Body) -> BTreeSet<MaterialId> {
    let mut used = BTreeSet::new();
    for (_, materials) in body.face_material_entries() {
        used.extend(materials.front);
        used.extend(materials.back);
    }
    used.extend(
        body.instances()
            .filter_map(|(_, instance)| instance.material),
    );
    used
}

fn topo<T>(result: Result<Result<T, TopoError>, ModelError>) -> Result<T, ModelError> {
    result?.map_err(ModelError::Topo)
}

fn same_definition_meta(
    a: &Model,
    a_id: DefinitionId,
    b: &Model,
    b_id: DefinitionId,
    material_map: &BTreeMap<MaterialId, MaterialId>,
) -> bool {
    a.source(SourceTarget::Definition(a_id)) == b.source(SourceTarget::Definition(b_id))
        && a.attrs(a_id).eq(b.attrs(b_id))
        && a.finish(a_id)
            == b.finish(b_id)
                .map(|id| material_map.get(&id).copied().unwrap_or(id))
}

fn carry_definition_meta(
    model: &mut Model,
    to: DefinitionId,
    source_model: &Model,
    from: DefinitionId,
    material_map: &BTreeMap<MaterialId, MaterialId>,
    log: &mut ModelEdit,
) -> Result<(), ModelError> {
    let source = source_model.source(SourceTarget::Definition(from)).cloned();
    model.set_source(SourceTarget::Definition(to), source, log)?;
    let attrs: Vec<(String, AttrValue)> = source_model
        .attrs(from)
        .map(|(key, value)| (key.to_string(), value.clone()))
        .collect();
    for (key, value) in attrs {
        model.set_attr(to, &key, value, log)?;
    }
    let finish = source_model
        .finish(from)
        .map(|id| material_map.get(&id).copied().unwrap_or(id));
    model.set_finish(to, finish, log)?;
    Ok(())
}

fn carry_material_source(
    model: &mut Model,
    to: MaterialId,
    source_model: &Model,
    from: MaterialId,
    log: &mut ModelEdit,
) -> Result<(), ModelError> {
    let source = source_model.source(SourceTarget::Material(from)).cloned();
    model.set_source(SourceTarget::Material(to), source, log)
}

/// Whether two materials are the same for pasting: equal except for this computer's path
/// of a library texture (`docs/specs/m14-library-texture-ref.md`, "Copies").
fn material_matches(a: &Material, b: &Material) -> bool {
    fn key(material: &Material) -> Material {
        let mut key = material.clone();
        if let Some(texture) = key
            .texture
            .as_mut()
            .filter(|texture| texture.blob.is_some())
        {
            texture.path.clear();
        }
        key
    }
    key(a) == key(b)
}

/// Whether two materials are the same look from the same library
/// (`docs/specs/m14-library-material-reuse.md`, "The library rule"): both have a library texture
/// (`Texture::blob`) with the same `sha256`, texture sizes within 1e-6 m on each axis, colors
/// (alpha included) within 0.5/255 on each channel, and both sources are `Some` with the same
/// `library`. Names, local texture paths, blob file names, items and versions don't count.
pub fn same_library_look(
    a: &Material,
    a_source: Option<&Source>,
    b: &Material,
    b_source: Option<&Source>,
) -> bool {
    let (Some(a_source), Some(b_source)) = (a_source, b_source) else {
        return false;
    };
    if a_source.library != b_source.library {
        return false;
    }
    let (Some(a_texture), Some(b_texture)) = (&a.texture, &b.texture) else {
        return false;
    };
    let (Some(a_blob), Some(b_blob)) = (&a_texture.blob, &b_texture.blob) else {
        return false;
    };
    if a_blob.sha256 != b_blob.sha256 {
        return false;
    }
    if (a_texture.size.x - b_texture.size.x).abs() > 1e-6
        || (a_texture.size.y - b_texture.size.y).abs() > 1e-6
    {
        return false;
    }
    let tolerance = 0.5_f32 / 255.0;
    a.color
        .iter()
        .zip(b.color.iter())
        .all(|(x, y)| (x - y).abs() <= tolerance)
}

/// The material of `model` that `material` (with `source`) becomes when it is copied, pasted,
/// imported or added from a library: the lowest-id material that `material_matches` it with an
/// equal source; else the lowest-id one that is the `same_library_look`; else `None` (it is
/// added). Behaviour: `docs/specs/m14-library-material-reuse.md`.
pub fn reusable_material(
    model: &Model,
    material: &Material,
    source: Option<&Source>,
) -> Option<MaterialId> {
    if let Some((id, _)) = model.materials().find(|(id, other)| {
        material_matches(other, material) && model.source(SourceTarget::Material(*id)) == source
    }) {
        return Some(id);
    }
    model.materials().find_map(|(id, other)| {
        let other_source = model.source(SourceTarget::Material(id));
        same_library_look(other, other_source, material, source).then_some(id)
    })
}

fn map_material(
    model: &mut Model,
    clip: &Model,
    id: MaterialId,
    edit: &mut ModelEdit,
) -> Result<MaterialId, ModelError> {
    let material = clip.material(id).ok_or(ModelError::MissingMaterial(id))?;
    let source = clip.source(SourceTarget::Material(id));
    if model
        .material(id)
        .is_some_and(|other| material_matches(other, material))
        && model.source(SourceTarget::Material(id)) == source
    {
        return Ok(id);
    }
    if let Some(target) = reusable_material(model, material, source) {
        return Ok(target);
    }
    let mut material = material.clone();
    material.name = unique_material_name(model, &material.name);
    let new = model.add_material(material, edit);
    carry_material_source(model, new, clip, id, edit)?;
    Ok(new)
}

fn map_materials(
    model: &mut Model,
    clip: &Model,
    edit: &mut ModelEdit,
) -> Result<BTreeMap<MaterialId, MaterialId>, ModelError> {
    let mut material_map = BTreeMap::new();
    for (id, _) in clip.materials() {
        let target = map_material(model, clip, id, edit)?;
        material_map.insert(id, target);
    }
    Ok(material_map)
}

fn map_stock_items(
    model: &mut Model,
    clip: &Model,
    material_map: &BTreeMap<MaterialId, MaterialId>,
    edit: &mut ModelEdit,
) -> Result<BTreeMap<StockId, StockId>, ModelError> {
    let mut stock_map = BTreeMap::new();
    for (id, item) in clip.stock_items() {
        let mut mapped = item.clone();
        if let Some(material) = mapped.material {
            mapped.material = material_map.get(&material).copied();
        }
        let target = if model.stock_item(id) == Some(&mapped) {
            id
        } else if let Some((target, _)) = model.stock_items().find(|(_, other)| *other == &mapped) {
            target
        } else {
            mapped.name = unique_stock_name(model, &mapped.name);
            model.add_stock_item(mapped, edit)?
        };
        stock_map.insert(id, target);
    }
    Ok(stock_map)
}

fn mapped_stock(stock_map: &BTreeMap<StockId, StockId>, stock: StockId) -> StockId {
    stock_map.get(&stock).copied().unwrap_or(stock)
}

fn restock(params: &PartParams, stock: StockId) -> PartParams {
    let mut params = params.clone();
    match &mut params {
        PartParams::Board(board) => board.stock = stock,
        PartParams::Panel(panel) => panel.stock = stock,
    }
    params
}

fn carry_definition_stock(
    model: &mut Model,
    to: DefinitionId,
    source_model: &Model,
    from: DefinitionId,
    stock_map: &BTreeMap<StockId, StockId>,
    log: &mut ModelEdit,
) -> Result<(), ModelError> {
    if let Some(stock) = source_model.made_from(from) {
        model.set_made_from(to, Some(mapped_stock(stock_map, stock)), log)?;
    }
    if let Some(values) = source_model.board_params(from) {
        let values = restock(values, mapped_stock(stock_map, values.stock()));
        let record = ModelRecord::Stock(StockRecord::SetBoard {
            definition: to,
            from: None,
            to: Some(values),
        });
        model.apply(&record)?;
        log.records.push(record);
    }
    Ok(())
}

fn same_definition_stock(
    model: &Model,
    id: DefinitionId,
    clip: &Model,
    clip_id: DefinitionId,
    stock_map: &BTreeMap<StockId, StockId>,
) -> bool {
    let made = clip
        .made_from(clip_id)
        .map(|stock| mapped_stock(stock_map, stock));
    if model.made_from(id) != made {
        return false;
    }
    match (model.board_params(id), clip.board_params(clip_id)) {
        (None, None) => true,
        (Some(a), Some(b)) => *a == restock(b, mapped_stock(stock_map, b.stock())),
        _ => false,
    }
}

/// Snapshot `selection` of `body`. The model is not changed.
pub fn extract(model: &Model, body: BodyId, selection: &[Entity]) -> Result<Clipboard, CopyError> {
    if selection.is_empty() {
        return Err(CopyError::Empty);
    }
    let Some(source) = model.body(body) else {
        return Err(CopyError::Model(ModelError::MissingBody(body)));
    };
    for &entity in selection {
        if !has_entity(source, entity) {
            return Err(CopyError::Missing(entity));
        }
    }

    let mut faces = BTreeSet::new();
    let mut edges = BTreeSet::new();
    let mut instances = BTreeSet::new();
    for &entity in selection {
        match entity {
            Entity::Face(id) => {
                faces.insert(id);
            }
            Entity::Edge(id) => {
                edges.insert(id);
            }
            Entity::Instance(id) => {
                instances.insert(id);
            }
        }
    }
    for &face in &faces {
        if let Some(face) = source.geometry().face(face) {
            add_loop_edges(&face.outer, &mut edges);
            for hole in &face.inner {
                add_loop_edges(hole, &mut edges);
            }
        }
    }
    let mut vertices = BTreeSet::new();
    for &edge in &edges {
        if let Some(edge) = source.geometry().edge(edge) {
            vertices.extend(edge.ends);
        }
    }

    let definitions = reachable_definitions(
        model,
        instances
            .iter()
            .filter_map(|&id| source.instance(id).map(|instance| instance.definition)),
    );

    let mut materials = BTreeSet::new();
    for &face in &faces {
        let face_materials = source.face_materials(face);
        materials.extend(face_materials.front);
        materials.extend(face_materials.back);
    }
    for &id in &instances {
        if let Some(instance) = source.instance(id) {
            materials.extend(instance.material);
        }
    }
    for &definition in &definitions {
        materials.extend(model.finish(definition));
        if let Some(definition_body) = model.body(BodyId::Definition(definition)) {
            materials.extend(used_materials(definition_body));
        }
    }
    let mut stock_items = BTreeSet::new();
    for &definition in &definitions {
        if let Some(stock) = model.made_from(definition) {
            stock_items.insert(stock);
        }
    }
    for &stock in &stock_items {
        if let Some(material) = model.stock_item(stock).and_then(|item| item.material) {
            materials.insert(material);
        }
    }

    let mut clipboard = Model::new();
    let mut log = ModelEdit::new();
    for &id in &materials {
        if let Some(material) = model.material(id) {
            let record = ModelRecord::AddMaterial(id, material.clone());
            clipboard.apply(&record).map_err(CopyError::Model)?;
            log.records.push(record);
            carry_material_source(&mut clipboard, id, model, id, &mut log)
                .map_err(CopyError::Model)?;
        }
    }
    for &id in &stock_items {
        if let Some(item) = model.stock_item(id) {
            let record = ModelRecord::Stock(StockRecord::AddStock(id, item.clone()));
            clipboard.apply(&record).map_err(CopyError::Model)?;
            log.records.push(record);
        }
    }
    let identity: BTreeMap<MaterialId, MaterialId> = materials.iter().map(|&id| (id, id)).collect();
    for definition in definition_order(model, &definitions) {
        let Some(info) = model.definition(definition) else {
            return Err(CopyError::Model(ModelError::MissingDefinition(definition)));
        };
        let Some(source_body) = model.body(BodyId::Definition(definition)) else {
            return Err(CopyError::Model(ModelError::MissingDefinition(definition)));
        };
        clipboard
            .add_definition_with_body(definition, info.clone(), source_body, &mut log)
            .map_err(CopyError::Model)?;
        carry_definition_meta(
            &mut clipboard,
            definition,
            model,
            definition,
            &identity,
            &mut log,
        )
        .map_err(CopyError::Model)?;
        carry_definition_stock(
            &mut clipboard,
            definition,
            model,
            definition,
            &BTreeMap::new(),
            &mut log,
        )
        .map_err(CopyError::Model)?;
    }

    let source_curves: Vec<crate::curve::Curve> =
        source.geometry().curves().map(|(_, c)| c.clone()).collect();
    let mut vertex_map = BTreeMap::new();
    let mut edge_map = BTreeMap::new();
    let mut face_map = BTreeMap::new();
    topo(clipboard.edit_geometry(BodyId::Root, &mut log, |ctx, log| {
        for &id in &vertices {
            let Some(vertex) = source.geometry().vertex(id) else {
                continue;
            };
            vertex_map.insert(id, ctx.insert_vertex(vertex.position, log));
        }
        for &id in &edges {
            let Some(edge) = source.geometry().edge(id) else {
                continue;
            };
            let a = vertex_map[&edge.ends[0]];
            let b = vertex_map[&edge.ends[1]];
            edge_map.insert(id, ctx.insert_edge(a, b, log)?);
        }
        for &id in &faces {
            let Some(face) = source.geometry().face(id) else {
                continue;
            };
            let new = ctx.insert_face(copy_face(face, &edge_map), log)?;
            face_map.insert(id, new);
        }
        crate::curve::carry(
            ctx,
            &source_curves,
            DMat4::IDENTITY,
            |_, v| vertex_map.get(&v).copied(),
            log,
        );
        Ok(())
    }))
    .map_err(CopyError::Model)?;

    for (&old, &new) in &face_map {
        let materials = source.face_materials(old);
        if materials != FaceMaterials::default() {
            clipboard
                .set_face_materials(BodyId::Root, new, materials, &mut log)
                .map_err(CopyError::Model)?;
        }
    }
    for &id in &instances {
        if let Some(instance) = source.instance(id) {
            clipboard
                .add_instance(BodyId::Root, instance.clone(), &mut log)
                .map_err(CopyError::Model)?;
        }
    }

    Ok(Clipboard { model: clipboard })
}

fn mapped_materials(
    materials: FaceMaterials,
    map: &BTreeMap<MaterialId, MaterialId>,
) -> FaceMaterials {
    let mapped = |id: Option<MaterialId>| id.map(|id| map.get(&id).copied().unwrap_or(id));
    FaceMaterials {
        front: mapped(materials.front),
        back: mapped(materials.back),
        front_map: materials.front_map,
        back_map: materials.back_map,
    }
}

/// The ids `copy_body_into` gave the copies of a source body's entities.
#[derive(Clone, Debug, Default)]
struct BodyIds {
    vertices: BTreeMap<VertexId, VertexId>,
    edges: BTreeMap<EdgeId, EdgeId>,
    faces: BTreeMap<FaceId, FaceId>,
    curves: BTreeMap<CurveId, CurveId>,
    instances: BTreeMap<InstanceId, InstanceId>,
}

fn copy_body_into(
    model: &mut Model,
    target: BodyId,
    source: &Body,
    definitions: &BTreeMap<DefinitionId, DefinitionId>,
    materials: &BTreeMap<MaterialId, MaterialId>,
    edit: &mut ModelEdit,
) -> Result<BodyIds, ModelError> {
    let source_curve_ids: Vec<CurveId> = source.geometry().curves().map(|(id, _)| id).collect();
    let source_curves: Vec<crate::curve::Curve> =
        source.geometry().curves().map(|(_, c)| c.clone()).collect();
    let mut vertex_map = BTreeMap::new();
    let mut edge_map = BTreeMap::new();
    let mut face_map = BTreeMap::new();
    let mut curve_map = BTreeMap::new();
    topo(model.edit_geometry(target, edit, |ctx, log| {
        for (id, vertex) in source.geometry().vertices() {
            vertex_map.insert(id, ctx.insert_vertex(vertex.position, log));
        }
        for (id, edge) in source.geometry().edges() {
            let a = vertex_map[&edge.ends[0]];
            let b = vertex_map[&edge.ends[1]];
            edge_map.insert(id, ctx.insert_edge(a, b, log)?);
        }
        for (id, face) in source.geometry().faces() {
            let new = ctx.insert_face(copy_face(face, &edge_map), log)?;
            face_map.insert(id, new);
        }
        let carried = crate::curve::carry(
            ctx,
            &source_curves,
            DMat4::IDENTITY,
            |_, v| vertex_map.get(&v).copied(),
            log,
        );
        for (id, new) in source_curve_ids.iter().zip(carried) {
            if let Some(new) = new {
                curve_map.insert(*id, new);
            }
        }
        Ok(())
    }))?;

    for (face, face_materials) in source.face_material_entries() {
        let Some(&new) = face_map.get(&face) else {
            continue;
        };
        let face_materials = mapped_materials(face_materials, materials);
        if face_materials != FaceMaterials::default() {
            model.set_face_materials(target, new, face_materials, edit)?;
        }
    }
    let mut instance_map = BTreeMap::new();
    for (id, instance) in source.instances() {
        let instance = Instance {
            definition: definitions
                .get(&instance.definition)
                .copied()
                .unwrap_or(instance.definition),
            transform: instance.transform,
            name: instance.name.clone(),
            material: instance
                .material
                .map(|id| materials.get(&id).copied().unwrap_or(id)),
        };
        let new = model.add_instance(target, instance, edit)?;
        instance_map.insert(id, new);
    }
    Ok(BodyIds {
        vertices: vertex_map,
        edges: edge_map,
        faces: face_map,
        curves: curve_map,
        instances: instance_map,
    })
}

fn map_violation(violation: &Violation, ids: &BodyIds) -> Option<Violation> {
    let vertex = |id: &VertexId| ids.vertices.get(id).copied();
    let edge = |id: &EdgeId| ids.edges.get(id).copied();
    let face = |id: &FaceId| ids.faces.get(id).copied();
    Some(match violation {
        Violation::StrayVertex(v) => Violation::StrayVertex(vertex(v)?),
        Violation::DuplicateVertex(a, b) => {
            let a = vertex(a)?;
            let b = vertex(b)?;
            Violation::DuplicateVertex(a.min(b), a.max(b))
        }
        Violation::DuplicateEdge(a, b) => {
            let a = edge(a)?;
            let b = edge(b)?;
            Violation::DuplicateEdge(a.min(b), a.max(b))
        }
        Violation::EdgesIntersect(a, b) => {
            let a = edge(a)?;
            let b = edge(b)?;
            Violation::EdgesIntersect(a.min(b), a.max(b))
        }
        Violation::OpenLoop(f) => Violation::OpenLoop(face(f)?),
        Violation::LoopNotSimple(f) => Violation::LoopNotSimple(face(f)?),
        Violation::NonPlanarFace(f) => Violation::NonPlanarFace(face(f)?),
        Violation::HoleOutside(f) => Violation::HoleOutside(face(f)?),
        Violation::HolesTouch(f) => Violation::HolesTouch(face(f)?),
        Violation::HoleWinding(f) => Violation::HoleWinding(face(f)?),
        Violation::DuplicateFace(a, b) => {
            let a = face(a)?;
            let b = face(b)?;
            Violation::DuplicateFace(a.min(b), a.max(b))
        }
        Violation::BadCurve(c) => Violation::BadCurve(*ids.curves.get(c)?),
    })
}

fn map_body_violation(
    violation: &ModelViolation,
    body_map: &BTreeMap<BodyId, (BodyId, BodyIds)>,
    definition_map: &BTreeMap<DefinitionId, DefinitionId>,
) -> Option<ModelViolation> {
    match violation {
        ModelViolation::Geometry(body, violation) => {
            let (body, ids) = body_map.get(body)?;
            Some(ModelViolation::Geometry(
                *body,
                map_violation(violation, ids)?,
            ))
        }
        ModelViolation::BadTransform(body, instance) => {
            let (body, ids) = body_map.get(body)?;
            Some(ModelViolation::BadTransform(
                *body,
                *ids.instances.get(instance)?,
            ))
        }
        ModelViolation::GroupInstances(definition, n) => Some(ModelViolation::GroupInstances(
            *definition_map.get(definition)?,
            *n,
        )),
    }
}

fn map_explode(error: ExplodeError) -> CopyError {
    match error {
        ExplodeError::Model(error) => CopyError::Model(error),
        ExplodeError::Invalid(violations) => CopyError::Invalid(violations),
        ExplodeError::MissingInstance(id) => {
            CopyError::Model(ModelError::MissingInstance(BodyId::Root, id))
        }
        ExplodeError::BadTransform => CopyError::BadMatrix,
    }
}

fn insert_inner(
    model: &mut Model,
    body: BodyId,
    clipboard: &Clipboard,
    matrix: DMat4,
    edit: &mut ModelEdit,
) -> Result<Vec<Entity>, CopyError> {
    let clip = clipboard.model();
    let material_map = map_materials(model, clip, edit).map_err(CopyError::Model)?;
    let stock_map = map_stock_items(model, clip, &material_map, edit).map_err(CopyError::Model)?;

    let definitions: BTreeSet<DefinitionId> = clip.definitions().map(|(id, _)| id).collect();
    let mut definition_map = BTreeMap::new();
    for definition in definition_order(clip, &definitions) {
        let Some(info) = clip.definition(definition) else {
            continue;
        };
        let Some(clip_body) = clip.body(BodyId::Definition(definition)) else {
            continue;
        };
        let materials_self = used_materials(clip_body)
            .iter()
            .all(|id| material_map.get(id).copied() == Some(*id));
        let definitions_self = clip_body.instances().all(|(_, instance)| {
            definition_map.get(&instance.definition).copied() == Some(instance.definition)
        });
        let reuse = !info.group
            && model.definition(definition) == Some(info)
            && model.body(BodyId::Definition(definition)) == Some(clip_body)
            && materials_self
            && definitions_self
            && same_definition_meta(model, definition, clip, definition, &material_map)
            && same_definition_stock(model, definition, clip, definition, &stock_map);
        if reuse {
            definition_map.insert(definition, definition);
        } else {
            let info = DefinitionInfo {
                name: unique_definition_name(model, &info.name, info.group),
                group: info.group,
            };
            let new = model.add_definition(info, edit);
            carry_definition_meta(model, new, clip, definition, &material_map, edit)
                .map_err(CopyError::Model)?;
            carry_definition_stock(model, new, clip, definition, &stock_map, edit)
                .map_err(CopyError::Model)?;
            definition_map.insert(definition, new);
            copy_body_into(
                model,
                BodyId::Definition(new),
                clip_body,
                &definition_map,
                &material_map,
                edit,
            )
            .map_err(CopyError::Model)?;
        }
    }

    let root = clip.root();
    if root.geometry().vertex_count() == 0
        && root.geometry().edge_count() == 0
        && root.geometry().face_count() == 0
    {
        let mut result = Vec::new();
        for (_, instance) in root.instances() {
            let copy = Instance {
                definition: definition_map
                    .get(&instance.definition)
                    .copied()
                    .unwrap_or(instance.definition),
                transform: matrix * instance.transform,
                name: instance.name.clone(),
                material: instance
                    .material
                    .map(|id| material_map.get(&id).copied().unwrap_or(id)),
            };
            let id = model
                .add_instance(body, copy, edit)
                .map_err(CopyError::Model)?;
            result.push(Entity::Instance(id));
        }
        result.sort();
        return Ok(result);
    }

    let holder = model.add_definition(
        DefinitionInfo {
            name: "Clipboard".into(),
            group: true,
        },
        edit,
    );
    copy_body_into(
        model,
        BodyId::Definition(holder),
        clip.root(),
        &definition_map,
        &material_map,
        edit,
    )
    .map_err(CopyError::Model)?;
    let instance = model
        .add_instance(
            body,
            Instance {
                definition: holder,
                transform: matrix,
                name: String::new(),
                material: None,
            },
            edit,
        )
        .map_err(CopyError::Model)?;
    explode_inner(model, body, instance, edit).map_err(map_explode)
}

fn rollback(model: &mut Model, edit: &ModelEdit) {
    let _ = model.apply_edit(&edit.inverse());
}

/// Put a copy of `clipboard` into `body`, each point at `matrix · p`, as one undo step
/// labelled `label`. Returns the entities of `body` that came from it, sorted.
pub fn insert(
    model: &mut Model,
    body: BodyId,
    clipboard: &Clipboard,
    matrix: DMat4,
    undo: &mut UndoStack,
    label: &str,
) -> Result<Vec<Entity>, CopyError> {
    if model.body(body).is_none() {
        return Err(CopyError::Model(ModelError::MissingBody(body)));
    }
    if clipboard.is_empty() {
        return Err(CopyError::Empty);
    }
    if geom::bad_matrix(&matrix) {
        return Err(CopyError::BadMatrix);
    }

    let before = model.validate_bodies(&[body]);
    let mut edit = ModelEdit::new();
    match insert_inner(model, body, clipboard, matrix, &mut edit) {
        Ok(entities) => {
            let added: Vec<ModelViolation> = model
                .validate_bodies(&[body])
                .into_iter()
                .filter(|violation| !before.contains(violation))
                .collect();
            if !added.is_empty() {
                rollback(model, &edit);
                return Err(CopyError::Invalid(added));
            }
            undo.push(label, edit);
            Ok(entities)
        }
        Err(error) => {
            rollback(model, &edit);
            Err(error)
        }
    }
}

/// `extract` then `insert` into the same body: copies `selection` of `body` to `matrix`
/// times where it is, as one undo step. Returns the copy's entities, sorted.
pub fn copy_selection(
    model: &mut Model,
    body: BodyId,
    selection: &[Entity],
    matrix: DMat4,
    undo: &mut UndoStack,
    label: &str,
) -> Result<Vec<Entity>, CopyError> {
    let clipboard = extract(model, body, selection)?;
    insert(model, body, &clipboard, matrix, undo, label)
}

/// Add the contents of `source`'s root (its geometry, face materials and instances, with
/// every definition and material they reach) to `model` as a new component definition,
/// as one undo step labelled `label`. The definition is named `name` made unique by
/// `unique_definition_name` (blank = "Component"); points keep their coordinates. No
/// instance is placed. Returns the new definition.
///
/// The source's own `validate` violations are carried along, in the copies of the bodies
/// they were in; only violations the import itself adds refuse it. `Err(Empty)` when
/// `source`'s root has no edge, face or instance. On any error the model and the undo stack
/// are unchanged. `source` is not changed.
pub fn import_component(
    model: &mut Model,
    source: &Model,
    name: &str,
    undo: &mut UndoStack,
    label: &str,
) -> Result<DefinitionId, CopyError> {
    import_inner(model, source, name, undo, label, None)
}

fn import_inner(
    model: &mut Model,
    source: &Model,
    name: &str,
    undo: &mut UndoStack,
    label: &str,
    unwrap: Option<DefinitionId>,
) -> Result<DefinitionId, CopyError> {
    let source_root = source.root();
    if source_root.geometry().edge_count() == 0
        && source_root.geometry().face_count() == 0
        && source_root.instances().next().is_none()
    {
        return Err(CopyError::Empty);
    }

    let selection: Vec<Entity> = source_root
        .geometry()
        .edges()
        .map(|(id, _)| Entity::Edge(id))
        .chain(
            source_root
                .geometry()
                .faces()
                .map(|(id, _)| Entity::Face(id)),
        )
        .chain(source_root.instances().map(|(id, _)| Entity::Instance(id)))
        .collect();
    let clipboard = extract(source, BodyId::Root, &selection)?;
    let clip = clipboard.model();
    let carried = clip.validate();

    let before = model.validate();
    let mut edit = ModelEdit::new();
    let mut body_map: BTreeMap<BodyId, (BodyId, BodyIds)> = BTreeMap::new();

    let material_map = match map_materials(model, clip, &mut edit) {
        Ok(map) => map,
        Err(error) => {
            rollback(model, &edit);
            return Err(CopyError::Model(error));
        }
    };
    let stock_map = match map_stock_items(model, clip, &material_map, &mut edit) {
        Ok(map) => map,
        Err(error) => {
            rollback(model, &edit);
            return Err(CopyError::Model(error));
        }
    };

    let (component, definitions) = match unwrap {
        Some(definition) => {
            let Some(clip_body) = clip.body(BodyId::Definition(definition)) else {
                rollback(model, &edit);
                return Err(CopyError::Empty);
            };
            if clip_body.geometry().edge_count() == 0
                && clip_body.geometry().face_count() == 0
                && clip_body.instances().next().is_none()
            {
                rollback(model, &edit);
                return Err(CopyError::Empty);
            }
            let component = model.add_definition(
                DefinitionInfo {
                    name: unique_definition_name(model, name, false),
                    group: false,
                },
                &mut edit,
            );
            if let Err(error) =
                carry_definition_meta(model, component, clip, definition, &material_map, &mut edit)
            {
                rollback(model, &edit);
                return Err(CopyError::Model(error));
            }
            if let Some(material) = source
                .root()
                .instances()
                .next()
                .and_then(|(_, instance)| instance.material)
            {
                let material = material_map.get(&material).copied().unwrap_or(material);
                if let Err(error) = model.set_finish(component, Some(material), &mut edit) {
                    rollback(model, &edit);
                    return Err(CopyError::Model(error));
                }
            }
            if let Err(error) =
                carry_definition_stock(model, component, clip, definition, &stock_map, &mut edit)
            {
                rollback(model, &edit);
                return Err(CopyError::Model(error));
            }
            let mut definitions = reachable_definitions(clip, [definition]);
            definitions.remove(&definition);
            (component, definitions)
        }
        None => {
            let component = model.add_definition(
                DefinitionInfo {
                    name: unique_definition_name(model, name, false),
                    group: false,
                },
                &mut edit,
            );
            let definitions: BTreeSet<DefinitionId> =
                clip.definitions().map(|(id, _)| id).collect();
            (component, definitions)
        }
    };
    let mut definition_map = BTreeMap::new();
    for definition in definition_order(clip, &definitions) {
        let Some(info) = clip.definition(definition) else {
            continue;
        };
        let Some(clip_body) = clip.body(BodyId::Definition(definition)) else {
            continue;
        };
        let new = model.add_definition(
            DefinitionInfo {
                name: unique_definition_name(model, &info.name, info.group),
                group: info.group,
            },
            &mut edit,
        );
        if let Err(error) =
            carry_definition_meta(model, new, clip, definition, &material_map, &mut edit)
        {
            rollback(model, &edit);
            return Err(CopyError::Model(error));
        }
        if let Err(error) =
            carry_definition_stock(model, new, clip, definition, &stock_map, &mut edit)
        {
            rollback(model, &edit);
            return Err(CopyError::Model(error));
        }
        definition_map.insert(definition, new);
        let ids = match copy_body_into(
            model,
            BodyId::Definition(new),
            clip_body,
            &definition_map,
            &material_map,
            &mut edit,
        ) {
            Ok(ids) => ids,
            Err(error) => {
                rollback(model, &edit);
                return Err(CopyError::Model(error));
            }
        };
        body_map.insert(
            BodyId::Definition(definition),
            (BodyId::Definition(new), ids),
        );
    }

    if let Some(definition) = unwrap {
        let Some(clip_body) = clip.body(BodyId::Definition(definition)) else {
            rollback(model, &edit);
            return Err(CopyError::Model(ModelError::MissingDefinition(definition)));
        };
        let ids = match copy_body_into(
            model,
            BodyId::Definition(component),
            clip_body,
            &definition_map,
            &material_map,
            &mut edit,
        ) {
            Ok(ids) => ids,
            Err(error) => {
                rollback(model, &edit);
                return Err(CopyError::Model(error));
            }
        };
        definition_map.insert(definition, component);
        body_map.insert(
            BodyId::Definition(definition),
            (BodyId::Definition(component), ids),
        );
    } else {
        let ids = match copy_body_into(
            model,
            BodyId::Definition(component),
            clip.root(),
            &definition_map,
            &material_map,
            &mut edit,
        ) {
            Ok(ids) => ids,
            Err(error) => {
                rollback(model, &edit);
                return Err(CopyError::Model(error));
            }
        };
        body_map.insert(BodyId::Root, (BodyId::Definition(component), ids));
    }

    let carried: Vec<ModelViolation> = carried
        .iter()
        .filter_map(|violation| map_body_violation(violation, &body_map, &definition_map))
        .collect();
    let added: Vec<ModelViolation> = model
        .validate()
        .into_iter()
        .filter(|violation| !before.contains(violation) && !carried.contains(violation))
        .collect();
    if !added.is_empty() {
        rollback(model, &edit);
        return Err(CopyError::Invalid(added));
    }

    undo.push(label, edit);
    Ok(component)
}

/// The definition a library component's model stands for: `Some(d)` when `source`'s root has
/// no edges and no faces and exactly one instance, and that instance's definition `d` is a
/// component (not a group). Otherwise `None`. Behaviour: `docs/specs/m14-library-insert-unwrap.md`.
pub fn sole_definition(source: &Model) -> Option<DefinitionId> {
    let root = source.root();
    if root.geometry().edge_count() != 0 || root.geometry().face_count() != 0 {
        return None;
    }
    let mut instances = root.instances();
    let (_, instance) = instances.next()?;
    if instances.next().is_some() {
        return None;
    }
    let definition = instance.definition;
    let info = source.definition(definition)?;
    if info.group { None } else { Some(definition) }
}

/// Import a library component's model. When `sole_definition(source)` is `Some(d)`, `d`
/// itself becomes the new component definition: named `name` made unique by
/// `unique_definition_name` (blank = "Component"), holding a copy of `d`'s body, keeping `d`'s
/// own source, attributes, "made from" and board parameters, with every definition, material
/// and stock item it reaches brought along as `import_component` brings them; the root
/// instance and its transform are not copied. `Err(Empty)` when `d`'s body has no edge, face
/// or instance. Every other `source` goes to `import_component` unchanged. One undo step
/// labelled `label`; on any error the model and the undo stack are unchanged. Behaviour:
/// `docs/specs/m14-library-insert-unwrap.md`.
pub fn import_library_item(
    model: &mut Model,
    source: &Model,
    name: &str,
    undo: &mut UndoStack,
    label: &str,
) -> Result<DefinitionId, CopyError> {
    match sole_definition(source) {
        Some(definition) => import_inner(model, source, name, undo, label, Some(definition)),
        None => import_component(model, source, name, undo, label),
    }
}

/// Give `definition`, already in `model`, the finish of the library item `source`, when it has
/// none: `source` has a [`sole_definition`] and its root instance has a material. That material
/// comes in as a face material would, and becomes the finish, in one undo step labelled
/// `label`. `Ok(false)`, with no undo step, when there is nothing to do. Behaviour:
/// `docs/specs/m22-library-instance-material.md`.
pub fn adopt_finish(
    model: &mut Model,
    definition: DefinitionId,
    source: &Model,
    undo: &mut UndoStack,
    label: &str,
) -> Result<bool, CopyError> {
    if model.definition(definition).is_none() {
        return Err(CopyError::Model(ModelError::MissingDefinition(definition)));
    }
    if model.finish(definition).is_some() || sole_definition(source).is_none() {
        return Ok(false);
    }
    let Some(material) = source
        .root()
        .instances()
        .next()
        .and_then(|(_, instance)| instance.material)
    else {
        return Ok(false);
    };
    let mut edit = ModelEdit::new();
    let target = match map_material(model, source, material, &mut edit) {
        Ok(target) => target,
        Err(error) => {
            rollback(model, &edit);
            return Err(CopyError::Model(error));
        }
    };
    if let Err(error) = model.set_finish(definition, Some(target), &mut edit) {
        rollback(model, &edit);
        return Err(CopyError::Model(error));
    }
    undo.push(label, edit);
    Ok(true)
}
