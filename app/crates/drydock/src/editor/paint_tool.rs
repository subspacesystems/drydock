// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use super::*;
use drydock_kernel::model::Material;
use drydock_kernel::paint;

impl Editor {
    /// Add `material` (name made unique) as one undo step "New Material" and make it the
    /// Paint Bucket's current material. `None` with a message when the kernel refuses.
    /// Behaviour: `docs/specs/m4-app-materials.md`.
    pub fn create_material(&mut self, model: &mut Model, material: Material) -> Option<MaterialId> {
        match paint::create_material(model, material, &mut self.undo, "New Material") {
            Ok(id) => {
                self.material = Some(id);
                self.message = None;
                Some(id)
            }
            Err(_) => {
                self.message = Some("Can't make that material".to_string());
                None
            }
        }
    }

    /// Replace material `id` as one undo step "Edit Material". True when accepted (also
    /// when nothing changed); false with a message when refused.
    /// Behaviour: `docs/specs/m4-app-materials.md`.
    pub fn edit_material(
        &mut self,
        model: &mut Model,
        id: MaterialId,
        mut material: Material,
    ) -> bool {
        if let Some(before) = model.material(id).cloned() {
            material.keep_library_texture(&before);
        }
        match paint::edit_material(model, id, material, &mut self.undo, "Edit Material") {
            Ok(()) => {
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't change that material".to_string());
                false
            }
        }
    }

    /// Remove materials nothing uses as one undo step "Purge Materials"; resets the current
    /// material if it went. Returns how many were removed.
    /// Behaviour: `docs/specs/m4-app-materials.md`.
    pub fn purge_materials(&mut self, model: &mut Model) -> usize {
        match paint::purge_materials(model, &mut self.undo, "Purge Materials") {
            Ok(removed) => {
                if removed.is_empty() {
                    self.message = Some("No unused materials".to_string());
                    return 0;
                }
                if let Some(current) = self.material
                    && removed.contains(&current)
                {
                    self.material = None;
                }
                self.message = None;
                removed.len()
            }
            Err(_) => {
                self.message = Some("Can't purge materials".to_string());
                0
            }
        }
    }

    /// The Paint Bucket's current material (`None` = the default material).
    pub fn material(&self) -> Option<MaterialId> {
        self.material
    }

    /// Choose the Paint Bucket's material; kept across tool changes.
    pub fn set_material(&mut self, material: Option<MaterialId>) {
        self.material = material;
    }

    /// Arm the eyedropper: the next click on a face or instance, in any tool, makes its
    /// material current. Esc or a tool change disarms.
    pub fn arm_eyedropper(&mut self) {
        self.eyedropper_armed = true;
        self.paste = None;
        self.placing = None;
        self.text = None;
    }

    /// Disarm the eyedropper with no other effect (`docs/specs/m6-eyedropper-2.md`).
    pub fn disarm_eyedropper(&mut self) {
        self.eyedropper_armed = false;
    }

    /// True while the eyedropper waits for a click.
    pub fn eyedropper_armed(&self) -> bool {
        self.eyedropper_armed
    }

    /// The side of `entity` the camera sees at `cursor`.
    fn seen_side(&self, model: &Model, view: &Viewport, cursor: DVec2, entity: Entity) -> Side {
        match entity {
            Entity::Face(face) => {
                let (_, dir) = self.body_ray(view, cursor);
                let plane = model
                    .body(self.body(model))
                    .and_then(|body| body.geometry().face_plane(face));
                match plane {
                    Some(plane) if dir.dot(plane.normal) > 0.0 => Side::Back,
                    _ => Side::Front,
                }
            }
            Entity::Edge(_) | Entity::Instance(_) => Side::Front,
        }
    }

    /// The material drawn under the cursor, or `None` when an edge of the open body is
    /// there or the ray meets no face.
    fn material_at(
        &self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> Option<Option<MaterialId>> {
        if matches!(self.pick_at(model, view, cursor), Some(Entity::Edge(_))) {
            return None;
        }
        let (origin, dir) = self.body_ray(view, cursor);
        let projector = view.projector();
        let project = |p: DVec3| projector.project(self.to_world(p));
        let centers: [DVec3; 0] = [];
        let axes = self.body_axes();
        let probe = Probe {
            cursor,
            origin,
            dir,
            parallel: view.camera.projection == Projection::Parallel,
            project: &project,
            radius: SNAP_RADIUS_PX,
            anchor: None,
            axes,
            centers: &centers,
            lock: None,
        };
        infer::material_in(model, &self.path, !self.hide_rest, &probe)
    }

    /// Eyedropper click: sample the material drawn under the cursor and make it current,
    /// keeping the active tool. Edges and empty space keep waiting.
    pub(super) fn click_eyedropper(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> bool {
        let Some(material) = self.material_at(model, view, cursor) else {
            return false;
        };
        self.material = material;
        self.message = None;
        self.eyedropper_armed = false;
        false
    }

    /// Paint Bucket click: paint the clicked side, or the selection when the clicked
    /// entity is selected; Alt samples instead. Behaviour: `docs/specs/m4-app-paint.md`.
    pub(super) fn click_paint(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) -> bool {
        if mods.alt {
            if let Some(material) = self.material_at(model, view, cursor) {
                self.material = material;
                self.message = None;
            }
            return false;
        }
        let Some(entity) = self.pick_at(model, view, cursor) else {
            return false;
        };
        let seen = self.seen_side(model, view, cursor, entity);
        if matches!(entity, Entity::Edge(_)) && !self.selection.contains(&entity) {
            return false;
        }
        let targets = if self.selection.contains(&entity) {
            self.selection.clone()
        } else {
            vec![entity]
        };
        match paint::paint(
            model,
            self.body(model),
            &targets,
            seen,
            self.material,
            &mut self.undo,
            "Paint",
        ) {
            Ok(n) => {
                self.message = None;
                n > 0
            }
            Err(_) => {
                self.message = Some("Can't paint that".to_string());
                false
            }
        }
    }
}
