// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Drawing and selection in the viewport: runs inference and the kernel's tools on the
//! model's root body, and keeps the selection, the undo stack and the typed text of the
//! measurement box. No egui, no GPU: the window code feeds it pointer and key events.
//!
//! Behaviour: `docs/specs/m2-app-editor.md`, shape tools: `docs/specs/m2-app-shapes.md`,
//! Push/Pull: `docs/specs/m3-app-pushpull.md`, Rotate: `docs/specs/m3-app-rotate.md`,
//! Move: `docs/specs/m3-app-move.md`, Scale and Flip: `docs/specs/m3-app-scale-flip.md`,
//! Tape: `docs/specs/m3-app-tape.md`, Paint Bucket: `docs/specs/m4-app-paint.md`.

mod board_draw;
mod clipboard_ops;
mod component_ops;
mod edge_reference;
mod import_ops;
mod library_ops;
mod move_tool;
mod offset_tool;
mod paint_tool;
mod pushpull_tool;
mod resize_tool;
mod rotate_tool;
mod scale_tool;
mod stock_ops;
mod tag_ops;
mod tape_tool;
mod text_cache;
mod texture_tool;

pub use library_ops::existing_library_material;

use scale_tool::format_factors;

use std::collections::BTreeSet;

use crate::board_tool::{self, BoardTool};
use crate::follow_tool::{FollowTool, Under};
use crate::panel_tool::PanelTool;
use drydock_kernel::board::{BoardParams, PartParams};
use drydock_kernel::click::{self, ClickMods};
use drydock_kernel::copy::Clipboard;
use drydock_kernel::editpath::EditPath;
use drydock_kernel::erase::erase;
use drydock_kernel::infer::{self, Inference, Probe, Snap};
use drydock_kernel::model::{
    BodyId, DefinitionId, Instance, InstanceId, MaterialId, Model, ModelEdit, UndoStack,
};
use drydock_kernel::paint::Side;
use drydock_kernel::select::{self, BoxMode, Entity};
use drydock_kernel::sun::{Geolocation, ShadowSettings};
use drydock_kernel::tape::Guide;
use drydock_kernel::text3d;
use drydock_kernel::texture::TextureMap;
use drydock_kernel::tools::arc::ArcTool;
use drydock_kernel::tools::arc3::Arc3Tool;
use drydock_kernel::tools::circle::CircleTool;
use drydock_kernel::tools::line::LineTool;
use drydock_kernel::tools::plane::DrawPlane;
use drydock_kernel::tools::rectangle::RectTool;
use drydock_kernel::tools::resize::ResizeTool;
use drydock_kernel::tools::rotate::{RotateStage, RotateTool};
use drydock_kernel::tools::scale::{Bounds, Handle, ScaleStage, ScaleTool};
use drydock_kernel::tools::tape::{TapeStage, TapeTool};
use drydock_kernel::tools::translate::MoveTool;
use drydock_kernel::tools::{Input, Target, ToolError};
use drydock_kernel::topology::{EdgeId, FaceId};
use drydock_kernel::transform;
use drydock_kernel::units::{self, LengthFormat, Unit};
use drydock_view::{Camera, Projection, Projector};
use glam::{DMat4, DVec2, DVec3};

use crate::input::{EditKey, Modifiers, Tool};
use crate::texture_handles::Grip;

/// A change to how a texture lies on a face, in texture space (meters).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextureOp {
    /// Slide the image by this much.
    Move(DVec2),
    /// Turn the image by `angle` radians (counter-clockwise on the image) about `about`.
    Rotate { angle: f64, about: DVec2 },
    /// Stretch the image by `factor` (per axis, > 0) about `about`.
    Scale { factor: DVec2, about: DVec2 },
    /// Back to the default placement.
    Reset,
}

/// Snap radius for inference and picking, pixels.
pub const SNAP_RADIUS_PX: f64 = 10.0;

const TOL: f64 = drydock_kernel::geom::LINEAR_TOL;

const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

fn unit_or(v: DVec3, fallback: DVec3) -> DVec3 {
    let len = v.length();
    if len.is_finite() && len > 0.0 {
        v / len
    } else {
        fallback
    }
}

/// The draw plane for a shape on a plane with unit normal `n`: `u` horizontal unless the
/// plane is, `u × v = n`; the ground gives `(X, Y)`.
pub fn plane_for_normal(n: DVec3) -> DrawPlane {
    if n.z.abs() >= 1.0 - 1e-9 {
        let u = DVec3::X;
        let v = n.cross(u);
        DrawPlane { u, v }
    } else {
        let u = unit_or(DVec3::Z.cross(n), DVec3::X);
        let v = n.cross(u);
        DrawPlane { u, v }
    }
}

fn is_shape(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Rectangle | Tool::Circle | Tool::Arc | Tool::Arc3
    )
}

fn is_drawing(tool: Tool) -> bool {
    tool == Tool::Line || is_shape(tool)
}

fn takes_text(tool: Tool) -> bool {
    is_drawing(tool)
        || tool == Tool::Board
        || tool == Tool::Panel
        || tool == Tool::PushPull
        || tool == Tool::Rotate
        || tool == Tool::Move
        || tool == Tool::Scale
        || tool == Tool::Tape
        || tool == Tool::Offset
}

/// The camera and the viewport size, (width, height) in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub camera: Camera,
    pub size_px: (f64, f64),
}

impl Viewport {
    fn size(&self) -> (f64, f64) {
        let (w, h) = self.size_px;
        if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            (w, h)
        } else {
            (1.0, 1.0)
        }
    }

    fn aspect(&self) -> f64 {
        let (w, h) = self.size();
        w / h
    }

    /// The ray through the pixel `cursor_px`: (origin, unit direction).
    pub fn ray(&self, cursor_px: DVec2) -> (DVec3, DVec3) {
        let (w, h) = self.size();
        let aspect = self.aspect();
        let n = DVec2::new(2.0 * cursor_px.x / w - 1.0, 1.0 - 2.0 * cursor_px.y / h);
        let q = self.camera.target_plane_point(n, aspect);
        let (forward, _, _) = self.camera.basis();
        match self.camera.projection {
            Projection::Perspective => {
                let origin = self.camera.eye();
                let dir = unit_or(q - origin, forward);
                (origin, dir)
            }
            Projection::Parallel => {
                let origin = q - forward * (1000.0 * self.camera.distance);
                (origin, forward)
            }
        }
    }

    /// A `ScreenProjector` for this viewport as it is now.
    pub fn projector(&self) -> ScreenProjector {
        let (w, h) = self.size();
        ScreenProjector {
            camera: self.camera.projector(w / h),
            width: w,
            height: h,
        }
    }

    /// The pixel a world point appears at; `None` when it is behind a perspective camera.
    pub fn project(&self, p: DVec3) -> Option<DVec2> {
        self.projector().project(p)
    }
}

/// `Viewport::project` with the camera worked out once, for projecting many points
/// (`docs/specs/m17-hover-camera.md`).
#[derive(Clone, Copy, Debug)]
pub struct ScreenProjector {
    camera: Projector,
    width: f64,
    height: f64,
}

impl ScreenProjector {
    /// The same result as `Viewport::project` on the viewport this came from.
    pub fn project(&self, p: DVec3) -> Option<DVec2> {
        let (n, _) = self.camera.project(p)?;
        let c = DVec2::new(
            (n.x + 1.0) / 2.0 * self.width,
            (1.0 - n.y) / 2.0 * self.height,
        );
        c.is_finite().then_some(c)
    }
}

struct PushState {
    face: FaceId,
    start: DVec3,
    normal: DVec3,
    distance: f64,
    loops: Vec<Vec<DVec3>>,
}

#[derive(Clone, Copy)]
struct LastPush {
    face: FaceId,
    distance: f64,
    undo_count: usize,
}

/// An offset in progress: the face, a point on the reference edge, that edge's outward
/// direction in the face plane, and the signed distance the next click would use.
struct OffsetState {
    face: FaceId,
    edge_point: DVec3,
    outward: DVec3,
    distance: f64,
    segments: Vec<(DVec3, DVec3)>,
}

#[derive(Clone, Copy)]
struct PasteState {
    point: Option<DVec3>,
}

/// 3D Text waiting for its click: what to place and the face under the cursor with the point
/// on it (open body coordinates).
#[derive(Clone, Debug)]
struct TextState {
    options: crate::text_tool::TextOptions,
    hover: Option<(FaceId, DVec3)>,
}

#[derive(Clone, Copy)]
struct PlaceState {
    definition: DefinitionId,
    point: Option<DVec3>,
}

/// The texture handles mode: the face and side they act on, the map at grab time, the
/// grabbed image copy's texture-space pin `base`, and the last valid preview map.
#[derive(Clone, Debug)]
struct TextureHandleState {
    face: FaceId,
    side: Side,
    map: TextureMap,
    base: DVec2,
    size: DVec2,
    plane: drydock_kernel::geom::Plane,
    hover: Option<Grip>,
    held: Option<Grip>,
    /// The plane point under the click that grabbed a Slide grip.
    grab: Option<DVec3>,
    preview: TextureMap,
}

pub struct Editor {
    tool: Tool,
    selection: Vec<Entity>,
    undo: UndoStack,
    typed: String,
    hint: Option<Inference>,
    arrow_lock: Option<usize>,
    shift_lock: Option<DVec3>,
    /// A Shift lock through the reference point: index into `Probe::axes`.
    shift_point_lock: Option<usize>,
    edge_reference: Option<[DVec3; 2]>,
    /// The hovered point whose axes Line and Move offer, in the open body's coordinates.
    point_reference: Option<DVec3>,
    plane_lock: Option<usize>,
    message: Option<String>,
    line: LineTool,
    rect: RectTool,
    circle: CircleTool,
    arc: ArcTool,
    arc3: Arc3Tool,
    push: Option<PushState>,
    push_hover: Option<FaceId>,
    follow: FollowTool,
    board: BoardTool,
    panel: PanelTool,
    last_push: Option<LastPush>,
    offset: Option<OffsetState>,
    offset_hover: Option<FaceId>,
    last_offset: Option<f64>,
    rotate: RotateTool,
    rotate_segments: Vec<(DVec3, DVec3)>,
    translate: MoveTool,
    move_copy: bool,
    move_segments: Vec<(DVec3, DVec3)>,
    scale: ScaleTool,
    scale_hover: Option<Handle>,
    resize: ResizeTool,
    resize_hover: Option<usize>,
    resize_segments: Vec<(DVec3, DVec3)>,
    tape: TapeTool,
    tape_point_guides: bool,
    scale_segments: Vec<(DVec3, DVec3)>,
    /// The boards and panels of the scale in progress, as they would be (`board_scale::part_lines`).
    scale_part_lines: Vec<(DVec3, DVec3)>,
    material: Option<MaterialId>,
    eyedropper_armed: bool,
    clipboard: Option<Clipboard>,
    paste: Option<PasteState>,
    placing: Option<PlaceState>,
    text: Option<TextState>,
    text_cache: std::cell::RefCell<text_cache::TextCache>,
    texture_handles: Option<TextureHandleState>,
    path: EditPath,
    /// Cumulative world transforms of the path's steps; the last one maps the open body to
    /// the world. Kept next to the path so the getters can map points without the model.
    transforms: Vec<DMat4>,
    hide_rest: bool,
    freeform: Option<crate::freeform::HeldFreeform>,
    /// The outcome of the last confirmed Grow or Shrink by Clearance, until taken.
    offset_outcome: Option<crate::clearance_offset::OffsetOutcome>,
}

fn click_mods(mods: Modifiers) -> ClickMods {
    ClickMods {
        shift: mods.shift,
        ctrl: mods.ctrl,
        alt: mods.alt,
    }
}

fn error_message(error: &ToolError) -> &'static str {
    match error {
        ToolError::Parse(_) => "Not a length",
        ToolError::NotStarted => "Click a start point first",
        ToolError::NoDirection => "Move the cursor to show the direction",
        ToolError::Geometry(_) | ToolError::Model(_) => "Can't draw that here",
    }
}

fn box_edges(bounds: Bounds) -> Vec<(DVec3, DVec3)> {
    let corner = |i: usize| {
        DVec3::new(
            if i & 1 != 0 {
                bounds.max.x
            } else {
                bounds.min.x
            },
            if i & 2 != 0 {
                bounds.max.y
            } else {
                bounds.min.y
            },
            if i & 4 != 0 {
                bounds.max.z
            } else {
                bounds.min.z
            },
        )
    };
    let mut edges = Vec::with_capacity(12);
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                edges.push((corner(i), corner(i | bit)));
            }
        }
    }
    edges
}

impl Editor {
    /// Select tool, nothing selected, empty undo stack.
    pub fn new() -> Editor {
        Editor {
            tool: Tool::Select,
            selection: Vec::new(),
            undo: UndoStack::new(),
            typed: String::new(),
            hint: None,
            arrow_lock: None,
            shift_lock: None,
            shift_point_lock: None,
            edge_reference: None,
            point_reference: None,
            plane_lock: None,
            message: None,
            line: LineTool::new(),
            rect: RectTool::new(plane_for_normal(DVec3::Z)),
            circle: CircleTool::new(plane_for_normal(DVec3::Z)),
            arc: ArcTool::new(plane_for_normal(DVec3::Z)),
            arc3: Arc3Tool::new(plane_for_normal(DVec3::Z)),
            push: None,
            push_hover: None,
            follow: FollowTool::new(),
            board: BoardTool::new(),
            panel: PanelTool::new(),
            last_push: None,
            offset: None,
            offset_hover: None,
            last_offset: None,
            rotate: RotateTool::new(plane_for_normal(DVec3::Z)),
            rotate_segments: Vec::new(),
            translate: MoveTool::new(),
            move_copy: false,
            move_segments: Vec::new(),
            scale: ScaleTool::new(),
            scale_hover: None,
            resize: ResizeTool::new(),
            resize_hover: None,
            resize_segments: Vec::new(),
            tape: TapeTool::new(),
            tape_point_guides: false,
            scale_segments: Vec::new(),
            scale_part_lines: Vec::new(),
            material: None,
            eyedropper_armed: false,
            clipboard: None,
            paste: None,
            placing: None,
            text: None,
            text_cache: Default::default(),
            texture_handles: None,
            path: EditPath::root(),
            transforms: Vec::new(),
            hide_rest: false,
            freeform: None,
            offset_outcome: None,
        }
    }

    /// The open body: `path`'s body, or the root when the path doesn't resolve.
    fn body(&self, model: &Model) -> BodyId {
        self.path.body(model).unwrap_or(BodyId::Root)
    }

    /// The open body's world transform (identity at the root).
    fn world(&self) -> DMat4 {
        self.transforms.last().copied().unwrap_or(DMat4::IDENTITY)
    }

    fn to_world(&self, point: DVec3) -> DVec3 {
        self.world().transform_point3(point)
    }

    fn to_body(&self, point: DVec3) -> DVec3 {
        self.world().inverse().transform_point3(point)
    }

    fn dir_to_world(&self, dir: DVec3) -> DVec3 {
        self.world().transform_vector3(dir)
    }

    fn dir_to_body(&self, dir: DVec3) -> DVec3 {
        self.world().inverse().transform_vector3(dir)
    }

    fn body_axes(&self) -> [DVec3; 3] {
        AXES.map(|axis| unit_or(self.dir_to_body(axis), axis))
    }

    /// The cursor ray in the open body's coordinates.
    fn body_ray(&self, view: &Viewport, cursor: DVec2) -> (DVec3, DVec3) {
        let (origin, dir) = view.ray(cursor);
        (self.to_body(origin), unit_or(self.dir_to_body(dir), dir))
    }

    /// The open body's own face under the ray, from inference's cached copy.
    fn ray_face_at(&self, model: &Model, origin: DVec3, dir: DVec3) -> Option<(FaceId, f64)> {
        infer::ray_face_in(model, &self.path, !self.hide_rest, origin, dir)
    }

    /// Rebuild the cached world transforms by walking the path from the root.
    fn recompute_transforms(&mut self, model: &Model) {
        self.transforms.clear();
        let mut body = BodyId::Root;
        let mut transform = DMat4::IDENTITY;
        for &step in &self.path.steps {
            let Some(instance) = model.body(body).and_then(|b| b.instance(step)) else {
                break;
            };
            transform *= instance.transform;
            self.transforms.push(transform);
            body = BodyId::Definition(instance.definition);
        }
    }

    /// Drop steps that no longer resolve; clear the selection when the path got shorter.
    fn refresh_path(&mut self, model: &Model) {
        let prefix = self.path.valid_prefix(model);
        let shortened = prefix.steps.len() < self.path.steps.len();
        self.path = prefix;
        self.recompute_transforms(model);
        if shortened {
            self.selection.clear();
            self.clear_edge_reference();
            self.clear_point_reference();
        }
    }

    fn infer_with(
        &self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
        anchor: Option<DVec3>,
        lock: Option<DVec3>,
    ) -> Option<Inference> {
        self.infer_with_reference(model, view, cursor, anchor, lock, None)
    }

    fn infer_with_reference(
        &self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
        anchor: Option<DVec3>,
        lock: Option<DVec3>,
        reference: Option<infer::Reference>,
    ) -> Option<Inference> {
        self.with_probe(view, cursor, anchor, lock, |probe| match reference {
            Some(reference) => {
                infer::infer_with_reference(model, &self.path, !self.hide_rest, probe, &reference)
            }
            None => infer::infer_in(model, &self.path, !self.hide_rest, probe),
        })
    }

    fn with_probe<R>(
        &self,
        view: &Viewport,
        cursor: DVec2,
        anchor: Option<DVec3>,
        lock: Option<DVec3>,
        f: impl FnOnce(&Probe<'_>) -> R,
    ) -> R {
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
            anchor,
            axes,
            centers: &centers,
            lock,
        };
        f(&probe)
    }

    fn pick_with(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Entity> {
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
            anchor: self.inference_anchor(),
            axes,
            centers: &centers,
            lock: self.lock_body(),
        };
        infer::pick_in(model, &self.path, !self.hide_rest, &probe)
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// Switch tools; the shape in progress, the typed text and the locks are dropped.
    pub fn set_tool(&mut self, tool: Tool) {
        self.end_texture_handles();
        self.eyedropper_armed = false;
        self.tool = tool;
        self.freeform = None;
        self.paste = None;
        self.placing = None;
        self.text = None;
        self.line = LineTool::new();
        self.idle_shapes();
        self.typed.clear();
        self.arrow_lock = None;
        self.shift_lock = None;
        self.clear_edge_reference();
        self.clear_point_reference();
        self.plane_lock = None;
        self.hint = None;
        self.message = None;
        self.push = None;
        self.push_hover = None;
        self.idle_offset();
        self.follow.reset();
        self.board.reset();
        self.panel.reset();
        self.rotate = RotateTool::new(plane_for_normal(DVec3::Z));
        self.rotate_segments.clear();
        self.translate = MoveTool::new();
        self.move_copy = false;
        self.move_segments.clear();
        self.scale = ScaleTool::new();
        self.scale_hover = None;
        self.scale_segments.clear();
        self.scale_part_lines.clear();
        self.resize = ResizeTool::new();
        self.resize_hover = None;
        self.resize_segments.clear();
        self.tape = TapeTool::new();
    }

    /// Sorted, no duplicates; only entities of the root body.
    pub fn selection(&self) -> &[Entity] {
        &self.selection
    }

    /// Make `entities` the selection (no checks; the caller names things in the open body).
    pub fn select(&mut self, entities: Vec<Entity>) {
        self.selection = entities;
    }

    pub fn undo_stack(&self) -> &UndoStack {
        &self.undo
    }

    /// The cursor moved over the viewport. Never changes the model (the tools need it
    /// mutably).
    pub fn pointer_move(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
    ) {
        self.refresh_path(model);
        if self.freeform.is_some() {
            return;
        }
        if self.eyedropper_armed {
            // The armed eyedropper is a tool of its own: no inference or preview of the
            // tool underneath.
            self.hint = None;
            return;
        }
        if self.texture_handles.is_some() {
            if self
                .texture_handles
                .as_ref()
                .is_some_and(|state| state.held.is_some())
            {
                if let Some(op) = self.held_texture_op(model, view, cursor, mods) {
                    self.preview_texture_op(op);
                }
            } else {
                let hover = self.texture_grip_at(model, view, cursor);
                if let Some(state) = self.texture_handles.as_mut() {
                    state.hover = hover;
                }
            }
            self.hint = None;
            return;
        }
        if self.paste.is_some() {
            if let Some(inf) = self.infer_move_at(model, view, cursor) {
                self.hint = Some(inf);
                if let Some(paste) = self.paste.as_mut() {
                    paste.point = Some(inf.point);
                }
            }
            return;
        }
        if self.text.is_some() {
            let (origin, dir) = self.body_ray(view, cursor);
            let hover = self
                .ray_face_at(model, origin, dir)
                .map(|(face, t)| (face, origin + dir * t));
            if let Some(state) = self.text.as_mut() {
                state.hover = hover;
            }
            self.hint = None;
            return;
        }
        if self.placing.is_some() {
            if let Some(inf) = self.infer_move_at(model, view, cursor) {
                self.hint = Some(inf);
                if let Some(placing) = self.placing.as_mut() {
                    placing.point = Some(inf.point);
                }
            }
            return;
        }
        if is_shape(self.tool) {
            let (origin, dir) = self.body_ray(view, cursor);
            match self.infer_shape_at(model, view, cursor) {
                Some(inf) => {
                    if self.shape_idle() {
                        self.pick_shape_plane(model, origin, dir);
                    }
                    let point = self.shape_input_point(inf, origin, dir);
                    self.hint = Some(Inference { point, ..inf });
                    let _ = self.handle_shape(Input::Move(point), model);
                }
                None => self.hint = None,
            }
            return;
        }
        if self.tool == Tool::Panel {
            let (origin, dir) = self.body_ray(view, cursor);
            match self.infer_shape_at(model, view, cursor) {
                Some(inf) => {
                    if self.shape_idle() {
                        self.pick_shape_plane(model, origin, dir);
                    }
                    let point = self.shape_input_point(inf, origin, dir);
                    self.hint = Some(Inference { point, ..inf });
                    if self.panel.start.is_some() {
                        self.panel.cursor = Some(point);
                    }
                }
                None => self.hint = None,
            }
            return;
        }
        if self.tool == Tool::PushPull {
            self.move_push(model, view, cursor);
            return;
        }
        if self.tool == Tool::Offset {
            self.move_offset(model, view, cursor);
            return;
        }
        if self.tool == Tool::Rotate {
            self.move_rotate(model, view, cursor);
            return;
        }
        if self.tool == Tool::Move {
            self.update_shift_lock(mods);
            self.move_move(model, view, cursor);
            return;
        }
        if self.tool == Tool::Scale {
            self.move_scale(model, view, cursor, mods);
            return;
        }
        if self.tool == Tool::Tape {
            self.move_tape(model, view, cursor);
            return;
        }
        if self.tool == Tool::Board {
            self.update_shift_lock(mods);
            match self.infer_at(model, view, cursor) {
                Some(inf) => {
                    self.hint = Some(inf);
                    if let Some((start, _)) = self.board.start {
                        let length = (inf.point - start).length();
                        self.board.toward = Some(inf.point);
                        self.board.size = if length <= TOL {
                            None
                        } else {
                            board_tool::effective_stock(self.board.stock, model).and_then(|stock| {
                                let params = PartParams::Board(BoardParams::new(stock, length));
                                model.board_size(&params).ok()
                            })
                        };
                    }
                }
                None => self.hint = None,
            }
            return;
        }
        if self.tool != Tool::Line {
            self.hint = None;
            return;
        }
        self.update_shift_lock(mods);
        let inf = self.infer_at(model, view, cursor);
        match inf {
            Some(inf) => {
                self.update_edge_reference(model, view, cursor, &inf);
                self.hint = Some(inf);
                let unit = model.length_format().input_unit();
                let body = self.body(model);
                let mut target = Target {
                    model,
                    body,
                    undo: &mut self.undo,
                    unit,
                };
                let _ = self.line.handle(Input::Move(inf.point), &mut target);
            }
            None => self.hint = None,
        }
    }

    /// A click; `count` is 1, 2 (double click) or 3 (triple click). True when the model
    /// changed.
    pub fn click(
        &mut self,
        model: &mut Model,
        view: &Viewport,
        cursor: DVec2,
        mods: Modifiers,
        count: u32,
    ) -> bool {
        self.refresh_path(model);
        if self.freeform.is_some() {
            return false;
        }
        if self.eyedropper_armed {
            return self.click_eyedropper(model, view, cursor);
        }
        if self.texture_handles.is_some() {
            return self.click_texture_handles(model, view, cursor, mods);
        }
        if self.paste.is_some() {
            return self.click_paste(model, view, cursor);
        }
        if self.text.is_some() {
            return self.click_text(model);
        }
        if self.placing.is_some() {
            return self.click_place(model, view, cursor);
        }
        if matches!(
            self.tool,
            Tool::PushPull | Tool::Offset | Tool::Move | Tool::FollowMe | Tool::Erase
        ) && let Some(question) = self.held_question(model, view, cursor)
        {
            self.push_hover = None;
            self.offset_hover = None;
            self.freeform = Some(crate::freeform::HeldFreeform {
                question,
                action: crate::freeform::HeldAction::Click {
                    view: *view,
                    cursor,
                    mods,
                    count,
                },
            });
            return false;
        }
        match self.tool {
            Tool::Line => {
                let before_anchor = self.line.anchor();
                let before = self.undo.undo_count();
                let Some(inf) = self.infer_at(model, view, cursor) else {
                    return false;
                };
                self.hint = Some(inf);
                let result = {
                    let unit = model.length_format().input_unit();
                    let body = self.body(model);
                    let mut target = Target {
                        model,
                        body,
                        undo: &mut self.undo,
                        unit,
                    };
                    self.line.handle(Input::Click(inf.point), &mut target)
                };
                match result {
                    Ok(()) => {
                        self.message = None;
                        self.arrow_lock = None;
                        self.shift_lock = None;
                        self.clear_point_lock();
                    }
                    Err(error) => self.message = Some(error_message(&error).to_string()),
                }
                self.drop_edge_reference_if_anchor_changed(before_anchor);
                let changed = self.undo.undo_count() != before;
                if changed {
                    self.prune(model);
                }
                changed
            }
            Tool::Select => {
                let hit = self.pick_at(model, view, cursor);
                if count == 2
                    && let Some(Entity::Instance(instance)) = hit
                {
                    self.open_instance(model, instance);
                    return false;
                }
                if count == 2 && hit.is_none() && !self.path.is_root() {
                    self.close_path();
                    return false;
                }
                let mods = click_mods(mods);
                self.selection = match hit {
                    Some(entity) if count >= 2 => {
                        let body = self.body(model);
                        let ctx = model
                            .body(body)
                            .map(|body| body.geometry())
                            .unwrap_or(model.root().geometry());
                        let picked = if count == 2 {
                            select::bounded(ctx, entity)
                        } else {
                            select::connected(ctx, entity)
                        };
                        click::apply(&self.selection, &picked, mods)
                    }
                    _ => click::apply_click(&self.selection, hit, mods),
                };
                false
            }
            Tool::Orbit | Tool::Pan | Tool::Zoom | Tool::Library => false,
            Tool::PushPull => self.click_push(model, view, cursor, count),
            Tool::Offset => self.click_offset(model, view, cursor),
            Tool::Board => self.click_board(model, view, cursor),
            Tool::Panel => self.click_panel(model, view, cursor),
            Tool::Rotate => self.click_rotate(model, view, cursor),
            Tool::Move => self.click_move(model, view, cursor),
            Tool::Scale => self.click_scale(model, view, cursor, mods, count),
            Tool::Tape => self.click_tape(model, view, cursor),
            Tool::Erase => self.click_erase(model, view, cursor),
            Tool::Paint => self.click_paint(model, view, cursor, mods),
            Tool::FollowMe => {
                let body = self.body(model);
                let under = Under {
                    face: self
                        .face_under(model, view, cursor)
                        .map(|(face, _, _)| face),
                    entity: self.pick_at(model, view, cursor),
                };
                let changed = self.follow.click(model, body, under, &mut self.undo);
                self.message = self.follow.message().map(str::to_owned);
                if changed {
                    self.prune(model);
                }
                changed
            }
            Tool::Rectangle | Tool::Circle | Tool::Arc | Tool::Arc3 => {
                let before = self.undo.undo_count();
                let (origin, dir) = self.body_ray(view, cursor);
                let Some(inf) = self.infer_shape_at(model, view, cursor) else {
                    self.hint = None;
                    return false;
                };
                if self.shape_idle() {
                    self.pick_shape_plane(model, origin, dir);
                }
                let point = self.shape_input_point(inf, origin, dir);
                self.hint = Some(Inference { point, ..inf });
                let result = self.handle_shape(Input::Click(point), model);
                match result {
                    Ok(()) => self.message = None,
                    Err(error) => self.message = Some(error_message(&error).to_string()),
                }
                let changed = self.undo.undo_count() != before;
                if changed {
                    self.prune(model);
                }
                changed
            }
        }
    }

    /// A selection box dragged from `start` to `end` (pixels) and released.
    pub fn box_select(
        &mut self,
        model: &Model,
        view: &Viewport,
        start: DVec2,
        end: DVec2,
        mods: Modifiers,
    ) {
        self.refresh_path(model);
        if self.tool != Tool::Select {
            return;
        }
        let projector = view.projector();
        let project = |p: DVec3| projector.project(self.to_world(p));
        let picked = select::box_select(
            model,
            self.body(model),
            &project,
            start,
            end,
            BoxMode::from_drag(start, end),
        );
        self.selection = click::apply(&self.selection, &picked, click_mods(mods));
    }

    /// Typed characters for the measurement box. True when they were taken.
    pub fn text(&mut self, text: &str) -> bool {
        if self.texture_handles.is_some() {
            return false;
        }
        if !takes_text(self.tool) {
            return false;
        }
        let filtered: String = text.chars().filter(|c| !c.is_control()).collect();
        if self.typed.is_empty() {
            let Some(first) = filtered.chars().next() else {
                return false;
            };
            if !matches!(first, '0'..='9' | '.' | '-' | '+' | ',') {
                return false;
            }
        }
        if filtered.is_empty() {
            return false;
        }
        self.typed.push_str(&filtered);
        true
    }

    /// An editor key. True when the model changed.
    pub fn key(&mut self, key: EditKey, model: &mut Model) -> bool {
        self.refresh_path(model);
        if key == EditKey::Cancel {
            self.clear_edge_reference();
            self.clear_point_reference();
        }
        if key == EditKey::Cancel && self.eyedropper_armed {
            self.eyedropper_armed = false;
            return false;
        }
        if self.texture_handles.is_some() {
            match key {
                EditKey::Cancel => {
                    let held = self
                        .texture_handles
                        .as_ref()
                        .is_some_and(|state| state.held.is_some());
                    if held {
                        if let Some(state) = self.texture_handles.as_mut() {
                            state.held = None;
                            state.grab = None;
                            state.hover = None;
                        }
                    } else {
                        self.end_texture_handles();
                    }
                    return false;
                }
                EditKey::Enter => {
                    self.end_texture_handles();
                    return false;
                }
                EditKey::Undo | EditKey::Redo => {
                    if let Some(state) = self.texture_handles.as_mut() {
                        state.held = None;
                        state.grab = None;
                        state.hover = None;
                    }
                }
                _ => {}
            }
        }
        match key {
            EditKey::Cancel => {
                self.follow.reset();
                self.board.reset();
                self.panel.reset();
                if self.paste.take().is_some() {
                    self.hint = None;
                    return false;
                }
                if self.text.take().is_some() {
                    self.hint = None;
                    return false;
                }
                if self.placing.take().is_some() {
                    self.hint = None;
                    return false;
                }
                self.line = LineTool::new();
                self.idle_shapes();
                self.idle_rotate();
                self.idle_move();
                self.idle_scale();
                self.idle_tape();
                self.typed.clear();
                self.arrow_lock = None;
                self.shift_lock = None;
                self.clear_point_lock();
                self.plane_lock = None;
                self.message = None;
                self.push = None;
                self.idle_offset();
                if matches!(self.tool, Tool::PushPull | Tool::Offset) {
                    self.hint = None;
                }
                if matches!(
                    self.tool,
                    Tool::Select | Tool::Orbit | Tool::Pan | Tool::Zoom
                ) && !self.path.is_root()
                {
                    self.close_path();
                }
                false
            }
            EditKey::Enter => {
                if self.tool == Tool::FollowMe {
                    let body = self.body(model);
                    let changed = self.follow.apply(model, body, &mut self.undo);
                    self.message = self.follow.message().map(str::to_owned);
                    if changed {
                        self.prune(model);
                    }
                    return changed;
                }
                if self.typed.is_empty() {
                    return false;
                }
                let text = std::mem::take(&mut self.typed);
                if self.tool == Tool::PushPull {
                    return self.enter_push(text, model);
                }
                if self.tool == Tool::Rotate {
                    return self.enter_rotate(text, model);
                }
                if self.tool == Tool::Move {
                    return self.enter_move(text, model);
                }
                if self.tool == Tool::Scale {
                    return self.enter_scale(text, model);
                }
                if self.tool == Tool::Tape {
                    return self.enter_tape(text, model);
                }
                if self.tool == Tool::Offset {
                    return self.enter_offset(text, model);
                }
                if self.tool == Tool::Board {
                    return self.enter_board(text, model);
                }
                if self.tool == Tool::Panel {
                    return self.enter_panel(text, model);
                }
                if !is_drawing(self.tool) {
                    return false;
                }
                let before = self.undo.undo_count();
                let before_anchor = (self.tool == Tool::Line)
                    .then(|| self.line.anchor())
                    .flatten();
                let result = if self.tool == Tool::Line {
                    let unit = model.length_format().input_unit();
                    let body = self.body(model);
                    let mut target = Target {
                        model,
                        body,
                        undo: &mut self.undo,
                        unit,
                    };
                    self.line.handle(Input::Typed(text), &mut target)
                } else {
                    self.handle_shape(Input::Typed(text), model)
                };
                match result {
                    Ok(()) => {
                        self.message = None;
                        if self.tool == Tool::Line {
                            self.arrow_lock = None;
                            self.shift_lock = None;
                            self.clear_point_lock();
                        }
                    }
                    Err(error) => self.message = Some(error_message(&error).to_string()),
                }
                if self.tool == Tool::Line {
                    self.drop_edge_reference_if_anchor_changed(before_anchor);
                }
                let changed = self.undo.undo_count() != before;
                if changed {
                    self.prune(model);
                }
                changed
            }
            EditKey::Backspace => {
                if !self.typed.is_empty() {
                    self.typed.pop();
                    return false;
                }
                if matches!(self.tool, Tool::Select | Tool::Erase) {
                    self.erase_selection(model)
                } else {
                    false
                }
            }
            EditKey::Undo => {
                self.clear_point_reference();
                self.line = LineTool::new();
                self.idle_shapes();
                self.idle_rotate();
                self.idle_move();
                self.idle_scale();
                self.idle_tape();
                self.typed.clear();
                self.push = None;
                self.idle_offset();
                self.follow.reset();
                self.board.reset();
                self.panel.reset();
                if matches!(self.tool, Tool::PushPull | Tool::Offset) {
                    self.hint = None;
                }
                match self.undo.undo(model) {
                    Ok(Some(_)) => {
                        self.prune(model);
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        self.message = Some("Can't undo".to_string());
                        false
                    }
                }
            }
            EditKey::Redo => {
                self.clear_point_reference();
                self.line = LineTool::new();
                self.idle_shapes();
                self.idle_rotate();
                self.idle_move();
                self.idle_scale();
                self.idle_tape();
                self.typed.clear();
                self.push = None;
                self.idle_offset();
                self.follow.reset();
                self.board.reset();
                self.panel.reset();
                if matches!(self.tool, Tool::PushPull | Tool::Offset) {
                    self.hint = None;
                }
                match self.undo.redo(model) {
                    Ok(Some(_)) => {
                        self.prune(model);
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        self.message = Some("Can't redo".to_string());
                        false
                    }
                }
            }
            EditKey::Lock(i) => {
                let plane_idle = if is_shape(self.tool) || self.tool == Tool::Panel {
                    self.shape_idle()
                } else if self.tool == Tool::Rotate {
                    self.rotate.stage() == RotateStage::Center
                } else {
                    false
                };
                if plane_idle && i < AXES.len() {
                    if self.plane_lock == Some(i) {
                        self.plane_lock = None;
                    } else {
                        self.plane_lock = Some(i);
                    }
                } else if matches!(self.tool, Tool::Line | Tool::Board | Tool::Move)
                    && i < AXES.len()
                {
                    self.clear_point_lock();
                    if self.arrow_lock == Some(i) {
                        self.arrow_lock = None;
                    } else {
                        self.arrow_lock = Some(i);
                    }
                }
                false
            }
        }
    }

    /// The measurement box's typed text.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// The measurement box's label and value for the shape in progress, lengths in
    /// `model`'s length format.
    pub fn measurement(&self, model: &Model) -> Option<(&'static str, String)> {
        let scale = self.world().to_scale_rotation_translation().0;
        let factor = scale.length() / 3f64.sqrt();
        let format = model.length_format();
        let length = |value: f64| units::format_with(value * factor, format);
        match self.tool {
            Tool::Line => {
                let value = match self.line.length() {
                    Some(value) => length(value),
                    None => String::new(),
                };
                Some(("Length", value))
            }
            Tool::Rectangle => {
                let value = match self.rect.size() {
                    Some((w, h)) => format!("{}, {}", length(w), length(h)),
                    None => String::new(),
                };
                Some(("Dimensions", value))
            }
            // The tool's measurement box: `("Dimensions", ..)`, empty until the first corner is
            // placed.
            Tool::Panel => {
                let value = match (self.panel.start, self.panel.cursor) {
                    (Some(start), Some(cursor)) => {
                        let plane = self.panel.plane;
                        let d = cursor - start;
                        format!(
                            "{}, {}",
                            length(d.dot(plane.u).abs()),
                            length(d.dot(plane.v).abs())
                        )
                    }
                    _ => String::new(),
                };
                Some(("Dimensions", value))
            }
            Tool::Board => {
                let value = match (self.board.start, self.board.toward) {
                    (Some((start, _)), Some(toward)) => length((toward - start).length()),
                    _ => String::new(),
                };
                Some(("Length", value))
            }
            Tool::Circle => {
                if self.circle.anchor().is_none() {
                    Some(("Segments", self.circle.segments().to_string()))
                } else {
                    let value = match self.circle.radius() {
                        Some(value) => length(value),
                        None => String::new(),
                    };
                    Some(("Radius", value))
                }
            }
            Tool::Arc => match self.arc.placed() {
                0 => Some(("Segments", self.arc.segments().to_string())),
                1 => {
                    let value = match self.arc.radius() {
                        Some(value) => length(value),
                        None => String::new(),
                    };
                    Some(("Radius", value))
                }
                _ => {
                    let value = match self.arc.sweep() {
                        Some(value) => format!("{:.1}°", value.to_degrees()),
                        None => String::new(),
                    };
                    Some(("Angle", value))
                }
            },
            Tool::Arc3 => match self.arc3.placed() {
                0 => Some(("Segments", self.arc3.segments().to_string())),
                1 => {
                    let value = match self.arc3.chord() {
                        Some(value) => length(value),
                        None => String::new(),
                    };
                    Some(("Length", value))
                }
                _ => {
                    let value = match (self.arc3.radius(), self.arc3.chord(), self.arc3.preview()) {
                        (Some(r), Some(c), Some(points)) if points.len() >= 2 => {
                            let a = points[0];
                            let b = points[points.len() - 1];
                            let mid = points[points.len() / 2];
                            let d = b - a;
                            let distance = if d.length() > TOL {
                                (mid - a).cross(d).length() / d.length()
                            } else {
                                f64::INFINITY
                            };
                            let h0 = (r * r - c * c / 4.0).max(0.0).sqrt();
                            let bulge = if distance > r { r + h0 } else { r - h0 };
                            length(bulge)
                        }
                        _ => String::new(),
                    };
                    Some(("Bulge", value))
                }
            },
            Tool::PushPull => {
                let value = match self.push.as_ref() {
                    Some(push) => Some(length(push.distance.abs())),
                    None => self
                        .last_push
                        .as_ref()
                        .map(|last| length(last.distance.abs())),
                };
                Some(("Distance", value.unwrap_or_default()))
            }
            Tool::Offset => {
                let value = match self.offset.as_ref() {
                    Some(offset) => Some(length(offset.distance.abs())),
                    None => self.last_offset.map(|distance| length(distance.abs())),
                };
                Some(("Distance", value.unwrap_or_default()))
            }
            Tool::Rotate => {
                let value = match self.rotate.angle() {
                    Some(angle) => format!("{:.1}°", angle),
                    None => match self.rotate.last_angle(&self.undo) {
                        Some(angle) => format!("{:.1}°", angle),
                        None => String::new(),
                    },
                };
                Some(("Angle", value))
            }
            Tool::Move => {
                let value = match self.translate.offset() {
                    Some(offset) => length(offset.length()),
                    None => match self.translate.last_offset(&self.undo) {
                        Some(offset) => length(offset.length()),
                        None => String::new(),
                    },
                };
                Some(("Distance", value))
            }
            Tool::Scale if self.resizes(model) => Some(self.resize_measurement(model)),
            Tool::Scale => {
                let factors = if self.scale.stage() == ScaleStage::Drag {
                    self.scale.factors()
                } else {
                    self.scale.last_factors(&self.undo)
                };
                let value = match factors {
                    Some(factors) => format_factors(factors),
                    None => String::new(),
                };
                Some(("Scale", value))
            }
            Tool::Tape => {
                let value = match self.tape.stage() {
                    TapeStage::End => self.tape.distance(),
                    TapeStage::Start => self.tape.last_distance(),
                };
                Some(("Length", value.map(length).unwrap_or_default()))
            }
            Tool::Orbit
            | Tool::Pan
            | Tool::Zoom
            | Tool::Select
            | Tool::Erase
            | Tool::Paint
            | Tool::Library
            | Tool::FollowMe => None,
        }
    }

    /// The last inferred point, for the hint.
    pub fn hint(&self) -> Option<Inference> {
        self.hint.map(|hint| Inference {
            point: self.to_world(hint.point),
            ..hint
        })
    }

    /// Whether the inferred point is held to a line, by the arrow keys or Shift, also to a line
    /// through the reference point (`docs/specs/m22-snap-hover-point.md`).
    pub fn is_locked(&self) -> bool {
        self.lock().is_some() || self.shift_point_lock.is_some()
    }

    /// The guide line from the reference point to the inferred point, in world coordinates,
    /// when the answer is on a line through that point.
    pub fn from_point_guide(&self) -> Option<[DVec3; 2]> {
        let hint = self.hint()?;
        hint.from_point?;
        let from = self.point_reference?;
        Some([self.to_world(from), hint.point])
    }

    /// The direction the drawing is locked to, if any.
    pub fn lock(&self) -> Option<DVec3> {
        self.lock_body().map(|dir| self.dir_to_world(dir))
    }

    fn lock_body(&self) -> Option<DVec3> {
        if is_shape(self.tool) {
            return None;
        }
        if let Some(i) = self.arrow_lock {
            return self.body_axes().get(i).copied();
        }
        self.shift_lock
    }

    /// Edges of the shape in progress, as the next click would draw them.
    pub fn preview(&self) -> Vec<(DVec3, DVec3)> {
        self.preview_body()
            .into_iter()
            .map(|(a, b)| (self.to_world(a), self.to_world(b)))
            .collect()
    }

    fn preview_body(&self) -> Vec<(DVec3, DVec3)> {
        match self.tool {
            Tool::Line => self.line.preview().into_iter().collect(),
            Tool::Rectangle => self
                .rect
                .preview()
                .map(|c| (0..4).map(|i| (c[i], c[(i + 1) % 4])).collect())
                .unwrap_or_default(),
            Tool::Circle => self
                .circle
                .preview()
                .map(|p| {
                    let n = p.len();
                    (0..n).map(|i| (p[i], p[(i + 1) % n])).collect()
                })
                .unwrap_or_default(),
            Tool::Arc => self
                .arc
                .preview()
                .map(|p| p.windows(2).map(|w| (w[0], w[1])).collect())
                .unwrap_or_default(),
            Tool::Arc3 => self
                .arc3
                .preview()
                .map(|p| p.windows(2).map(|w| (w[0], w[1])).collect())
                .unwrap_or_default(),
            Tool::Panel => {
                let (Some(start), Some(cursor)) = (self.panel.start, self.panel.cursor) else {
                    return Vec::new();
                };
                let plane = self.panel.plane;
                drydock_kernel::shapes::rectangle(start, cursor, plane.u, plane.v)
                    .map(|c| (0..4).map(|i| (c[i], c[(i + 1) % 4])).collect())
                    .unwrap_or_default()
            }
            Tool::PushPull => {
                let Some(push) = self.push.as_ref() else {
                    return Vec::new();
                };
                let offset = push.normal * push.distance;
                let mut segments = Vec::new();
                for points in &push.loops {
                    let n = points.len();
                    if n < 2 {
                        continue;
                    }
                    for i in 0..n {
                        let a = points[i];
                        let b = points[(i + 1) % n];
                        segments.push((a + offset, b + offset));
                        segments.push((a, a + offset));
                    }
                }
                segments
            }
            Tool::Offset => self
                .offset
                .as_ref()
                .map(|offset| offset.segments.clone())
                .unwrap_or_default(),
            Tool::Rotate => {
                let mut segments = self.rotate.preview();
                if self.rotate.stage() == RotateStage::Angle
                    && let Some(matrix) = self.rotate.matrix()
                {
                    for &(a, b) in &self.rotate_segments {
                        segments.push((matrix.transform_point3(a), matrix.transform_point3(b)));
                    }
                }
                segments
            }
            Tool::Move => {
                let mut segments = self.translate.preview();
                if let Some(matrix) = self.translate.matrix() {
                    for &(a, b) in &self.move_segments {
                        segments.push((matrix.transform_point3(a), matrix.transform_point3(b)));
                    }
                }
                segments
            }
            Tool::Scale if self.resize.drag().is_some() => self.resize_segments.clone(),
            Tool::Scale => {
                if self.scale.stage() != ScaleStage::Drag {
                    return Vec::new();
                }
                let Some(bounds) = self.scale.preview() else {
                    return Vec::new();
                };
                let mut segments = box_edges(bounds);
                segments.extend(&self.scale_part_lines);
                if let Some(matrix) = self.scale.matrix() {
                    for &(a, b) in &self.scale_segments {
                        segments.push((matrix.transform_point3(a), matrix.transform_point3(b)));
                    }
                }
                segments
            }
            Tool::Tape => {
                if self.tape.stage() != TapeStage::End {
                    return Vec::new();
                }
                if self.tape.edge().is_none() {
                    return match (self.tape.start(), self.hint) {
                        (Some(start), Some(hint)) => vec![(start, hint.point)],
                        _ => Vec::new(),
                    };
                }
                let Some((a, b)) = self.tape.edge() else {
                    return Vec::new();
                };
                match self.tape.preview() {
                    Some(Guide::Line { point, dir }) => {
                        let onto = |p: DVec3| point + dir * dir.dot(p - point);
                        vec![(onto(a), onto(b))]
                    }
                    _ => Vec::new(),
                }
            }
            Tool::Orbit
            | Tool::Pan
            | Tool::Zoom
            | Tool::Select
            | Tool::Erase
            | Tool::Paint
            | Tool::Library => Vec::new(),
            Tool::FollowMe => self.follow.preview().to_vec(),
            Tool::Board => {
                let (Some((start, normal)), Some(toward), Some(size)) =
                    (self.board.start, self.board.toward, self.board.size)
                else {
                    return Vec::new();
                };
                let Some(matrix) = board_tool::board_transform_oriented(
                    start,
                    toward,
                    normal,
                    self.board.orientation,
                ) else {
                    return Vec::new();
                };
                box_edges(Bounds {
                    min: DVec3::ZERO,
                    max: size,
                })
                .into_iter()
                .map(|(a, b)| (matrix.transform_point3(a), matrix.transform_point3(b)))
                .collect()
            }
        }
    }

    /// The plane the shape tool draws in (the next shape's while idle); `None` for other tools.
    pub fn draw_plane(&self) -> Option<DrawPlane> {
        match self.tool {
            Tool::Rectangle => Some(self.rect.plane()),
            Tool::Circle => Some(self.circle.plane()),
            Tool::Arc => Some(self.arc.plane()),
            Tool::Arc3 => Some(self.arc3.plane()),
            Tool::Panel => Some(self.panel.plane),
            Tool::Rotate => Some(self.rotate.plane()),
            Tool::Orbit
            | Tool::Pan
            | Tool::Zoom
            | Tool::Select
            | Tool::Line
            | Tool::Board
            | Tool::PushPull
            | Tool::Move
            | Tool::Scale
            | Tool::Tape
            | Tool::Erase
            | Tool::Offset
            | Tool::FollowMe
            | Tool::Library
            | Tool::Paint => None,
        }
    }

    /// The axis the shape tool's plane normal is locked to (arrow keys), if any.
    pub fn plane_lock(&self) -> Option<usize> {
        if is_shape(self.tool) || self.tool == Tool::Panel || self.tool == Tool::Rotate {
            self.plane_lock
        } else {
            None
        }
    }

    /// Follow Me: the profile face once picked (`docs/specs/m9-followme-tool.md`); `None`
    /// before that and for other tools.
    pub fn follow_profile(&self) -> Option<FaceId> {
        if self.tool != Tool::FollowMe {
            return None;
        }
        self.follow.profile()
    }

    /// Follow Me: the edges picked as the path so far, in the order they were picked (a path
    /// face gives its outer loop's edges in loop order); empty before any and for other tools.
    pub fn follow_path(&self) -> Vec<EdgeId> {
        if self.tool != Tool::FollowMe {
            return Vec::new();
        }
        self.follow.path().to_vec()
    }

    /// Follow Me: what the status bar tells the user to do next; `None` for other tools.
    pub fn follow_hint(&self) -> Option<&'static str> {
        (self.tool == Tool::FollowMe).then(|| self.follow.hint())
    }

    /// Drop the tool in progress and the typed text, as the editing commands do.
    fn idle_edit(&mut self) {
        self.line = LineTool::new();
        self.idle_shapes();
        self.idle_rotate();
        self.idle_move();
        self.idle_scale();
        self.idle_tape();
        self.typed.clear();
        self.push = None;
        self.idle_offset();
        self.hint = None;
    }

    /// Join every undo step pushed since the undo stack held `count` steps into one step
    /// labelled `label` (no-op when at most one step was added since). Uses the new
    /// `UndoStack::merge_since`.
    pub fn merge_undo_since(&mut self, count: usize, label: &str) {
        self.undo.merge_since(count, label);
    }

    /// Start placing 3D text: the Select tool is made current and the text follows the cursor
    /// over the faces of the open body until a click places it. False, with a message and no
    /// change, when the open body can't be resolved. Behaviour: `docs/specs/m7-text-3d-ui.md`.
    pub fn begin_text(&mut self, model: &Model, options: crate::text_tool::TextOptions) -> bool {
        if self.path.body(model).is_none() {
            self.message = Some("Can't change parts here".to_string());
            return false;
        }
        self.set_tool(Tool::Select);
        self.text = Some(TextState {
            options,
            hover: None,
        });
        self.message = None;
        true
    }

    /// The options of the text waiting for its click.
    pub fn text_pending(&self) -> Option<&crate::text_tool::TextOptions> {
        self.text.as_ref().map(|state| &state.options)
    }

    /// The text's outlines as the next click would draw them (world coordinates, each loop
    /// closed); empty when no text is pending or the cursor is not over a face.
    pub fn text_preview(&self, model: &Model) -> Vec<(DVec3, DVec3)> {
        let Some(state) = self.text.as_ref() else {
            return Vec::new();
        };
        let Some((face, center)) = state.hover else {
            return Vec::new();
        };
        let Some(scale) = crate::clearance_offset::uniform_scale(&self.world()) else {
            return Vec::new();
        };
        let Some(body) = model.body(self.body(model)) else {
            return Vec::new();
        };
        let size = state.options.size_m / scale;
        let key = text_cache::PreviewKey {
            model: model.cache_key(),
            body: self.body(model),
            world: self.world(),
            text: state.options.text.clone(),
            size,
            face,
            point: center,
        };
        if let Some(segments) = self.kept_text_preview(&key) {
            return segments;
        }
        let Some(outline) = self.kept_text_outline(&state.options.text, size) else {
            return Vec::new();
        };
        let Some(frame) = crate::text_tool::text_frame(body.geometry(), face) else {
            return Vec::new();
        };
        let loops = crate::text_tool::place_loops(&outline, &frame, center);
        let mut segments = Vec::new();
        for loop_ in loops {
            if loop_.is_empty() {
                continue;
            }
            for i in 0..loop_.len() {
                let a = loop_[i];
                let b = loop_[(i + 1) % loop_.len()];
                segments.push((self.to_world(a), self.to_world(b)));
            }
        }
        self.keep_text_preview(key, segments.clone());
        segments
    }

    fn click_text(&mut self, model: &mut Model) -> bool {
        let Some(state) = self.text.as_ref() else {
            return false;
        };
        let Some((face, center)) = state.hover else {
            self.message = Some("Click a face of the part being edited".to_string());
            return false;
        };
        let Some(scale) = crate::clearance_offset::uniform_scale(&self.world()) else {
            self.message = Some("Can't place text: the part is stretched unevenly".to_string());
            return false;
        };
        let options = state.options.clone();
        let body = self.body(model);
        let Some(geometry) = model.body(body).map(|body| body.geometry()) else {
            return false;
        };
        let size = options.size_m / scale;
        let height = options.height_m / scale;
        let Some(outline) = self.kept_text_outline(&options.text, size) else {
            return false;
        };
        let Some(frame) = crate::text_tool::text_frame(geometry, face) else {
            return false;
        };
        let loops = crate::text_tool::place_loops(&outline, &frame, center);
        match text3d::text_3d(
            model,
            body,
            face,
            &loops,
            options.mode,
            height,
            &mut self.undo,
            "3D Text",
        ) {
            Ok(_) => {
                self.text = None;
                self.hint = None;
                self.message = None;
                true
            }
            Err(error) => {
                self.message = Some(crate::text_tool::refusal(&error));
                false
            }
        }
    }

    /// Drop to Bed: move the selected groups and components straight up or down, together,
    /// so the lowest point of any of them sits at world z = 0. One undo step "Drop to Bed".
    /// True when the model changed. Behaviour: `docs/specs/m7-print-setup.md`.
    pub fn drop_to_bed(&mut self, model: &mut Model) -> bool {
        let instances: Vec<Entity> = self
            .selection
            .iter()
            .copied()
            .filter(|entity| matches!(entity, Entity::Instance(_)))
            .collect();
        if instances.is_empty() {
            self.message = Some("Select groups or components to drop to the bed".to_string());
            return false;
        }
        let body = self.body(model);
        let world = self.world();
        let mut lowest = f64::INFINITY;
        for entity in &instances {
            let Entity::Instance(id) = *entity else {
                continue;
            };
            for triangle in drydock_dae::instance_triangles(model, body, id, world) {
                for point in triangle {
                    lowest = lowest.min(point.z);
                }
            }
        }
        if !lowest.is_finite() {
            self.message = Some("Can't drop that".to_string());
            return false;
        }
        if lowest.abs() < 1e-9 {
            self.message = None;
            return false;
        }
        let matrix =
            world.inverse() * DMat4::from_translation(DVec3::new(0.0, 0.0, -lowest)) * world;
        match transform::transform(
            model,
            body,
            &instances,
            matrix,
            &mut self.undo,
            "Drop to Bed",
        ) {
            Ok(()) => {
                self.message = None;
                self.prune(model);
                true
            }
            Err(_) => {
                self.message = Some("Can't drop that".to_string());
                false
            }
        }
    }

    /// Erase the selection (one undo step "Erase"). True when the model changed.
    /// Behaviour: `docs/specs/m3-app-erase.md`.
    pub fn erase_selection(&mut self, model: &mut Model) -> bool {
        if self.freeform.is_some() {
            return false;
        }
        if !self.selection.is_empty()
            && let BodyId::Definition(definition) = self.body(model)
            && model.is_parametric(definition)
        {
            let panel = matches!(model.board_params(definition), Some(PartParams::Panel(_)));
            self.freeform = Some(crate::freeform::HeldFreeform {
                question: crate::freeform::FreeformQuestion {
                    definition,
                    panel,
                    several: None,
                },
                action: crate::freeform::HeldAction::Erase,
            });
            return false;
        }
        self.end_texture_handles();
        self.paste = None;
        self.placing = None;
        self.text = None;
        self.line = LineTool::new();
        self.idle_shapes();
        self.idle_rotate();
        self.idle_move();
        self.idle_scale();
        self.idle_tape();
        self.typed.clear();
        self.push = None;
        self.idle_offset();
        self.hint = None;
        if self.selection.is_empty() {
            self.message = Some("Select something to erase".to_string());
            return false;
        }
        match erase(
            model,
            self.body(model),
            &self.selection,
            &mut self.undo,
            "Erase",
        ) {
            Ok(()) => {
                self.message = None;
                self.prune(model);
                true
            }
            Err(_) => {
                self.message = Some("Can't erase that".to_string());
                false
            }
        }
    }

    /// Erase tool: erase the entity under the cursor.
    fn click_erase(&mut self, model: &mut Model, view: &Viewport, cursor: DVec2) -> bool {
        let Some(entity) = self.pick_at(model, view, cursor) else {
            return false;
        };
        match erase(model, self.body(model), &[entity], &mut self.undo, "Erase") {
            Ok(()) => {
                self.message = None;
                self.prune(model);
                true
            }
            Err(_) => {
                self.message = Some("Can't erase that".to_string());
                false
            }
        }
    }

    /// The question waiting for an answer: a click or a delete was held because it would change
    /// the geometry of a board or panel (see `answer_freeform`). `None` otherwise.
    pub fn freeform_question(&self) -> Option<crate::freeform::FreeformQuestion> {
        self.freeform.as_ref().map(|held| held.question.clone())
    }

    /// Answer `freeform_question`. `true` turns the definition freeform
    /// (`Model::turn_freeform`, one undo step labelled `freeform::FREEFORM_LABEL`) and then
    /// does what was held, as if it had just arrived; `false` drops what was held and changes
    /// nothing. Returns whether the model changed. Nothing happens, and false comes back, when
    /// there is no question.
    pub fn answer_freeform(&mut self, model: &mut Model, make_freeform: bool) -> bool {
        let Some(held) = self.freeform.take() else {
            return false;
        };
        if !make_freeform {
            return false;
        }
        let crate::freeform::HeldFreeform { question, action } = held;
        if let crate::freeform::HeldAction::Offset {
            direction,
            clearance_m,
        } = action
        {
            let Some(body) = self.path.body(model) else {
                return false;
            };
            if self.path.transform(model).is_none() {
                return false;
            }
            let ids: Vec<InstanceId> =
                crate::clearance_offset::selected_instances(self.selection())
                    .into_iter()
                    .filter(|&id| {
                        model
                            .body(body)
                            .and_then(|body| body.instance(id))
                            .is_some()
                    })
                    .collect();
            if ids.is_empty() {
                return false;
            }
            let outcome = self.perform_offset(model, &ids, direction, clearance_m, true);
            let changed = outcome.changed > 0;
            self.offset_outcome = Some(outcome);
            return changed;
        }
        let mut log = ModelEdit::new();
        let changed = match model.turn_freeform(question.definition, &mut log) {
            Ok(changed) => changed,
            Err(_) => return false,
        };
        let mut model_changed = false;
        if changed {
            self.undo.push(crate::freeform::FREEFORM_LABEL, log);
            model_changed = true;
        }
        let replayed = match action {
            crate::freeform::HeldAction::Click {
                view,
                cursor,
                mods,
                count,
            } => self.click(model, &view, cursor, mods, count),
            crate::freeform::HeldAction::Erase => self.erase_selection(model),
            crate::freeform::HeldAction::Flip(axis) => self.flip(axis, model),
            crate::freeform::HeldAction::Offset { .. } => unreachable!(),
        };
        model_changed || replayed
    }

    /// What the confirmed Grow or Shrink by Clearance did, once, after `answer_freeform`.
    /// `None` otherwise.
    pub fn take_offset_outcome(&mut self) -> Option<crate::clearance_offset::OffsetOutcome> {
        self.offset_outcome.take()
    }

    /// The question a click at `cursor` should ask, when the open body is a parametric board
    /// or panel and there is something under the cursor.
    fn held_question(
        &self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> Option<crate::freeform::FreeformQuestion> {
        let BodyId::Definition(definition) = self.body(model) else {
            return None;
        };
        if !model.is_parametric(definition) {
            return None;
        }
        self.pick_at(model, view, cursor)?;
        let panel = matches!(model.board_params(definition), Some(PartParams::Panel(_)));
        Some(crate::freeform::FreeformQuestion {
            definition,
            panel,
            several: None,
        })
    }

    /// Replace the model's geolocation as one undo step "Set Location" (none when nothing
    /// changes). True when accepted; false with a message when refused.
    /// Behaviour: `docs/specs/m5-app-sun.md`.
    pub fn set_geolocation(&mut self, model: &mut Model, geolocation: Geolocation) -> bool {
        let mut log = ModelEdit::new();
        match model.set_geolocation(geolocation, &mut log) {
            Ok(()) => {
                self.undo.push("Set Location", log);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't use that location".to_string());
                false
            }
        }
    }

    /// Replace the model's shadow settings as one undo step "Shadow Settings" (none when
    /// nothing changes). True when accepted; false with a message when refused.
    /// Behaviour: `docs/specs/m5-app-sun.md`.
    pub fn set_shadow_settings(&mut self, model: &mut Model, settings: ShadowSettings) -> bool {
        let mut log = ModelEdit::new();
        match model.set_shadow_settings(settings, &mut log) {
            Ok(()) => {
                self.undo.push("Shadow Settings", log);
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't use those shadow settings".to_string());
                false
            }
        }
    }

    /// Replace the model's background settings as one undo step "Set Background" (none when
    /// nothing changes). True when accepted; false with a message when refused (a color
    /// outside 0..=1). Behaviour: `docs/specs/m10-background-model-info.md`.
    pub fn set_background(
        &mut self,
        model: &mut Model,
        background: drydock_kernel::background::Background,
    ) -> bool {
        let mut log = ModelEdit::new();
        match model.set_background(background, &mut log) {
            Ok(()) => {
                if !log.records.is_empty() {
                    self.undo.push("Set Background", log);
                }
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't use those colors".to_string());
                false
            }
        }
    }

    /// Replace the model's length format as one undo step "Set Units" (none when nothing
    /// changes). True when accepted; false with a message when refused.
    /// Behaviour: `docs/specs/m6-units-ui.md`.
    pub fn set_length_format(&mut self, model: &mut Model, format: LengthFormat) -> bool {
        let mut log = ModelEdit::new();
        match model.set_length_format(format, &mut log) {
            Ok(()) => {
                if !log.records.is_empty() {
                    self.undo.push("Set Units", log);
                }
                self.message = None;
                true
            }
            Err(_) => {
                self.message = Some("Can't use those units".to_string());
                false
            }
        }
    }

    fn fail(&mut self, message: &str) -> String {
        self.message = Some(message.to_string());
        message.to_string()
    }

    /// Why the last input was refused, for the status bar.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    pub(crate) fn clear_message(&mut self) {
        self.message = None;
    }

    /// The face under the cursor at `cursor`, with where the ray met it and its front normal.
    fn face_under(
        &self,
        model: &Model,
        view: &Viewport,
        cursor: DVec2,
    ) -> Option<(FaceId, DVec3, DVec3)> {
        let (origin, dir) = self.body_ray(view, cursor);
        let ctx = model.body(self.body(model))?.geometry();
        let (face, t) = self.ray_face_at(model, origin, dir)?;
        let normal = ctx.face_plane(face)?.normal;
        let start = origin + unit_or(dir, DVec3::Z) * t;
        Some((face, start, normal))
    }

    fn inference_anchor(&self) -> Option<DVec3> {
        match self.tool {
            Tool::Board => self.board.start.map(|(start, _)| start),
            Tool::Move => self.translate.from(),
            _ => self.line.anchor(),
        }
    }

    fn shape_anchor(&self) -> Option<DVec3> {
        match self.tool {
            Tool::Rectangle => self.rect.anchor(),
            Tool::Circle => self.circle.anchor(),
            Tool::Arc => self.arc.anchor(),
            Tool::Arc3 => self.arc3.anchor(),
            Tool::Panel => self.panel.start,
            _ => None,
        }
    }

    fn shape_plane(&self) -> Option<DrawPlane> {
        match self.tool {
            Tool::Rectangle => Some(self.rect.plane()),
            Tool::Circle => Some(self.circle.plane()),
            Tool::Arc => Some(self.arc.plane()),
            Tool::Arc3 => Some(self.arc3.plane()),
            Tool::Panel => Some(self.panel.plane),
            _ => None,
        }
    }

    fn shape_idle(&self) -> bool {
        self.shape_anchor().is_none()
    }

    fn set_shape_plane(&mut self, plane: DrawPlane) {
        match self.tool {
            Tool::Rectangle => self.rect.set_plane(plane),
            Tool::Circle => self.circle.set_plane(plane),
            Tool::Arc => self.arc.set_plane(plane),
            Tool::Arc3 => self.arc3.set_plane(plane),
            Tool::Panel => self.panel.plane = plane,
            _ => {}
        }
    }

    fn handle_shape(&mut self, input: Input, model: &mut Model) -> Result<(), ToolError> {
        let unit = model.length_format().input_unit();
        let body = self.body(model);
        let mut target = Target {
            model,
            body,
            undo: &mut self.undo,
            unit,
        };
        match self.tool {
            Tool::Rectangle => self.rect.handle(input, &mut target),
            Tool::Circle => self.circle.handle(input, &mut target),
            Tool::Arc => self.arc.handle(input, &mut target),
            Tool::Arc3 => self.arc3.handle(input, &mut target),
            _ => Ok(()),
        }
    }

    fn idle_shapes(&mut self) {
        let mut model = Model::new();
        let mut undo = UndoStack::new();
        let mut target = Target {
            model: &mut model,
            body: BodyId::Root,
            undo: &mut undo,
            unit: Unit::Inch,
        };
        let _ = self.rect.handle(Input::Cancel, &mut target);
        let _ = self.circle.handle(Input::Cancel, &mut target);
        let _ = self.arc.handle(Input::Cancel, &mut target);
        let _ = self.arc3.handle(Input::Cancel, &mut target);
    }

    fn collect_rotate_segments(&self, model: &Model) -> Vec<(DVec3, DVec3)> {
        self.collect_segments(model, &self.selection)
    }

    fn collect_segments(&self, model: &Model, selection: &[Entity]) -> Vec<(DVec3, DVec3)> {
        let body = self.body(model);
        let Some(ctx) = model.body(body).map(|body| body.geometry()) else {
            return Vec::new();
        };
        let mut edges = BTreeSet::new();
        let mut instances = Vec::new();
        for entity in selection {
            match *entity {
                Entity::Edge(id) => {
                    edges.insert(id);
                }
                Entity::Face(id) => {
                    let Some(face) = ctx.face(id) else {
                        continue;
                    };
                    for l in std::iter::once(&face.outer).chain(face.inner.iter()) {
                        for u in &l.uses {
                            edges.insert(u.edge);
                        }
                    }
                }
                Entity::Instance(id) => {
                    instances.extend(select::instance_segments(model, body, id));
                }
            }
        }
        let mut segments = Vec::with_capacity(edges.len() + instances.len());
        for id in edges {
            let Some(edge) = ctx.edge(id) else {
                continue;
            };
            let (Some(a), Some(b)) = (ctx.vertex(edge.ends[0]), ctx.vertex(edge.ends[1])) else {
                continue;
            };
            segments.push((a.position, b.position));
        }
        segments.extend(instances);
        segments
    }

    fn pick_shape_plane(&mut self, model: &Model, origin: DVec3, dir: DVec3) {
        let plane = self.picked_plane(model, origin, dir);
        self.set_shape_plane(plane);
    }

    fn picked_plane(&self, model: &Model, origin: DVec3, dir: DVec3) -> DrawPlane {
        let n = match self.plane_lock.and_then(|i| AXES.get(i).copied()) {
            Some(axis) => axis,
            None => {
                let Some(body) = model.body(self.body(model)) else {
                    return plane_for_normal(DVec3::Z);
                };
                let ctx = body.geometry();
                match self
                    .ray_face_at(model, origin, dir)
                    .and_then(|(face, _)| ctx.face_plane(face))
                {
                    Some(plane) => plane.normal,
                    None => DVec3::Z,
                }
            }
        };
        let n = if n.dot(dir) > 0.0 { -n } else { n };
        plane_for_normal(unit_or(n, DVec3::Z))
    }

    fn plane_input_point(
        inf: Inference,
        origin: DVec3,
        dir: DVec3,
        anchor: DVec3,
        plane: DrawPlane,
    ) -> DVec3 {
        if matches!(inf.snap, Snap::OnFace(_) | Snap::Ground | Snap::Along) {
            let n = plane.normal();
            let denom = dir.dot(n);
            if denom.abs() > 1e-9 {
                let t = (anchor - origin).dot(n) / denom;
                let hit = origin + dir * t;
                if t > 0.0 && hit.is_finite() {
                    return hit;
                }
            }
        }
        inf.point
    }

    fn shape_input_point(&self, inf: Inference, origin: DVec3, dir: DVec3) -> DVec3 {
        if !self.shape_idle()
            && let (Some(anchor), Some(plane)) = (self.shape_anchor(), self.shape_plane())
        {
            return Self::plane_input_point(inf, origin, dir, anchor, plane);
        }
        inf.point
    }

    fn infer_move_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Inference> {
        let reference = self.active_reference();
        self.infer_with_reference(
            model,
            view,
            cursor,
            self.translate.from(),
            self.lock_body(),
            reference,
        )
    }

    fn infer_shape_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Inference> {
        self.infer_with(model, view, cursor, self.shape_anchor(), None)
    }

    fn update_shift_lock(&mut self, mods: Modifiers) {
        if !mods.shift {
            self.shift_lock = None;
            self.clear_point_lock();
            return;
        }
        if self.shift_lock.is_some() || self.shift_point_lock.is_some() {
            return;
        }
        let Some(hint) = self.hint else {
            return;
        };
        if hint.snap == Snap::Along
            && hint.axis.is_none()
            && hint.relation.is_none()
            && let Some(i) = hint.from_point
            && self.point_reference.is_some()
        {
            self.shift_point_lock = Some(i);
            return;
        }
        let Some(anchor) = self.inference_anchor() else {
            return;
        };
        if hint.point.distance(anchor) <= TOL {
            return;
        }
        let lock = match hint.axis {
            Some(i) => {
                let Some(axis) = self.body_axes().get(i).copied() else {
                    return;
                };
                axis
            }
            None => {
                let direction = hint.point - anchor;
                let len = direction.length();
                if !len.is_finite() || len <= 0.0 {
                    return;
                }
                direction / len
            }
        };
        self.shift_lock = Some(lock);
    }

    fn infer_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Inference> {
        let reference = self.active_reference();
        self.infer_with_reference(
            model,
            view,
            cursor,
            self.inference_anchor(),
            self.lock_body(),
            reference,
        )
    }

    fn pick_at(&self, model: &Model, view: &Viewport, cursor: DVec2) -> Option<Entity> {
        self.pick_with(model, view, cursor)
    }

    fn prune(&mut self, model: &Model) {
        let Some(body) = model.body(self.body(model)) else {
            self.selection.clear();
            return;
        };
        let ctx = body.geometry();
        self.selection.retain(|entity| match entity {
            Entity::Edge(id) => ctx.edge(*id).is_some(),
            Entity::Face(id) => ctx.face(*id).is_some(),
            Entity::Instance(id) => body.instance(*id).is_some(),
        });
        self.selection.sort();
        self.selection.dedup();
    }
}

impl Default for Editor {
    fn default() -> Self {
        Editor::new()
    }
}
