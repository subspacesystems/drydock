# Milestones

In build order. Each milestone ends when every listed task is merged and Tyrel's validation for its features can be done in the app. Specs and failing tests for a milestone are written just before it starts, in batches; this file lists the intended tasks so the order and dependencies are visible.

| | Milestone | Section 2 features | Depends on |
| --- | --- | --- | --- |
| M0 | Viewer | Orbit, pan, zoom; DAE import (display only) | |
| M1 | Geometry kernel and native file | (foundation for every editing feature) | M0 |
| M2 | Drawing | Basic drawing tools, typed dimensions, select | M1 |
| M3 | Modify | Push/Pull, move, rotate, scale, flip, tape measure | M2 |
| M4 | Components and materials | Components, materials | M3 |
| M5 | Sun | Geolocation and shadows | M4 |
| M6 | UI | Tyrel's deferred UI items: icon toolbars, docking panels, Entity Info, Components | M5 |
| M7 | 3D printing | Solid check and repair, 3MF/STL export and import, print setup, print helpers | M6 |
| M8 | Windows | Windows build and installer | M7 |
| M9 | Medium priority | Follow Me, offset | M3 |
| M10 | Low priority | Tags, model library hook | M4 |
| M11 | Fixes and dialogs | Materials form width; dialogs and floating panels as their own OS windows, kept above the main window | M10 |
| M12 | Pop-up menus and tool cursors | Menus as real pop-up windows that can reach past the main window's edge; a drawn cursor for every tool | M11 |
| M13 | Windows auto-update | Drydock finds, verifies, downloads and installs a newer release; signed manifest, pluggable release channel | M8 |
| M14 | Cut lists, woodworking stock and the library client | Cut lists, boards and panels, woodworking stock, the library client | M13 |
| M15 | macOS build, CI and Mac conventions | macOS build and CI on GitHub runners, ⌘ shortcuts, app menu, Mac data paths | M14 |
| M16 | Linux packages (deb and rpm) | `.deb` and `.rpm` packages built in CI, installed menu entry and icons, guide under `/usr/share/doc` | M15 |
| M17 | Tech debt | dead code gone, large files split, duplicates merged, better test coverage, faster large models | M16 |
| M18 | Mac release: packaging, signing and updates | universal `Drydock.app` in a `.dmg`, signed and notarized, with in-app updates and `.drydock` files opening from Finder | M15 |
| M19 | Mac menu bar and trim profiles | native macOS menu bar; library stock with an optional `profile` cross-section, drawn by the Board tool | M14, M18 |
| M20 | Cut-list optimizer | lay the cut list parts out on lumber lengths and sheets, with kerf, edge trim and grain; diagrams and a printable file | M14, M19 |
| M21 | Signed library items | the app installs from the official library only what carries a valid signature from a key built into Drydock | M14 |
| M22 | Resize stock with the Scale tool | drag a board's end, or a panel's length or width, to set its size; the stored length and width follow | M14 |
| M23 | Snapping | wider axis-meets-edge snap, intersections, parallel and perpendicular, from a hovered point, Shift lock that combines with a second snap | M2 |
| M24 | Right-click menu, file toolbar and face tools | right-click menu in the 3D view, Flip Face, New/Open/Save/Undo/Redo toolbar | M7 |

MVP = M0 to M5 (all High features).

## M0: Viewer

A window that opens a corpus DAE file and orbits, pans and zooms it.

| Task | What | Needs |
| --- | --- | --- |
| `m0-dae-import` | COLLADA 1.4 reader to a structured model, and flattening to world-space batches | |
| `m0-camera` | Orbit/pan/zoom camera, standard views, zoom extents; property tests | |
| `m0-render` | wgpu renderer: materials, textures, transparency, lines; headless rendering on lavapipe | |
| `m0-app` | eframe window: open file (argument, dialog, drag and drop), mouse/keyboard navigation, status bar | the three above; (licenses) |
| `m0-corpus-render` | Render every corpus model from iso/top/front; compare silhouettes to the reference PNGs | `m0-render` (orchestrator writes the comparison and calibrates thresholds) |

Done when: `modeler` on the reference house model opens in under 5 s on modeler-build (release build), looks right in all standard views, and navigation is smooth on Tyrel's desktop.

## M1: Geometry kernel and native file (orchestrator-designed, kernel tasks)

- Data model: vertices, edges, faces with outer and inner loops, groups and component definitions/instances. Edges and faces are shared ("sticky") within a context; groups/components isolate.
- Invariants (property-tested): every face is planar within tolerance and bounded by closed edge loops; no two edges overlap; an edge crossing another splits both; coplanar edges that close a loop create a face; deleting the edge between two coplanar faces merges them, and deleting any other edge that bounds a face removes the face.
- Undo/redo as reversible operations on the model.
- Native file format: versioned, documented in `docs/format.md`, crash-safe save (write-then-rename).
- DAE import into the kernel: merge triangulated faces back into polygons (coplanar neighbours with shared edges), keep component hierarchy and materials.

## M2: Drawing

- Inference engine: snap to endpoints, midpoints, edge/face points, centers; axis-locked directions; visual hints.
- Tools: line (point to point), rectangle, circle, arc.
- Typed dimensions: parser for `5'4`, `5' 4"`, `100mm`, `4 1/2"`, `2.5m`, model units default; typed entry box during tools.
- Select: click, Shift+click to add, Ctrl+click to modify (exact semantics confirmed with Tyrel before M2); window (left to right, fully inside) and crossing (right to left, touching) boxes; double/triple click selects connected.

| Task | What | Needs |
| --- | --- | --- |
| `m2-units` | Typed lengths: parse and format feet/inches, fractions and metric; model units default | |
| `m2-shapes` | Rectangle, circle and arc point generation (pure geometry) | |
| `m2-select-box` | Window and crossing boxes; double click selects bounded, triple click connected | |
| `m2-select-click` | Click modifiers: click replaces, Shift adds, Ctrl toggles, Alt removes | |
| `m2-inference` | Inference: snaps to endpoints, midpoints, edges, faces and centers; axis inference and direction lock; hint data; pick under cursor (kernel, orchestrator) | |
| `m2-tool-line` | Tool plumbing (`draw_segments`, one undo step, face material copy on split) and the line tool: clicks, typed lengths, chain ends on a face | `m2-units` |
| `m2-tool-shapes` | Rectangle, circle and arc tools on `draw_segments`; typed sizes and segment counts | `m2-shapes`, `m2-tool-line` |
| `m2-app-editor` | Editor logic for the app: select tool (click, modifiers, double/triple click, boxes) and line tool driven by inference; typed lengths, Shift and arrow-key locks, undo/redo, key map | `m2-tool-line`, `m2-inference`, `m2-select-box`, `m2-select-click` |
| `m2-app-shapes` | Rectangle, circle and arc tools in the editor: draw plane from the face under the cursor, segment counts | `m2-app-editor`, `m2-tool-shapes` |
| `m2-app-ui` | Window wiring: toolbar, measurement box, inference hints and previews, selection highlight, new empty model, scene refresh after edits | `m2-app-editor`, `m2-app-shapes` |
| `m2-undo-state` | `*` follows the saved undo state (undo/redo back to saved is clean); Edit menu with Undo/Redo | `m2-app-ui` |
| `m2-pick-imported` | Select and snap on geometry imported from DAE (box and click found only new geometry on 05-house); kernel/editor fix with tests | `m2-app-ui` |
| `m2-hints` | Inference feedback in the window: axis lock color and snap name next to the cursor | `m2-app-ui` |
| `m2-arc-3pt` | Three-point arc tool in the kernel (`Arc3Tool`, `three_point_arc`): start, end, bulge point; typed chord and bulge height | `m2-tool-shapes` |
| `m2-arc-3pt-app` | Three-point arc in the editor and window: tool, key, toolbar button | `m2-arc-3pt`, `m2-app-shapes` |
| `m2-infer-cache` | Pick and snap flatten the model once per revision, not on every pointer move; `Model::revision` | `m2-pick-imported` |

## M3: Modify

| Task | What | Needs |
| --- | --- | --- |
| `m3-transform` | `transform`: apply an affine matrix to a selection (move, rotate, scale, flip), one undo step, refuses results that break invariants | |
| `m3-pushpull` | Push/Pull a face by a distance: side faces, hole punching, merge with coplanar neighbours (kernel, orchestrator) | `m3-transform` |
| `m3-pushpull-merge` | Push/Pull follow-up: new sides merge with coplanar neighbours, hole punching through a solid (new-start-face modifier and pocket-through-wall later) | `m3-pushpull` |
| `m3-move-merge` | Moved geometry heals and splits against the rest (sticky) | `m3-transform` |
| `m3-tape` | Tape measure math and guide data (`tape.rs`: measure, parallel guide, guide point, `Guides` collection) | |
| `m3-guides-model` | Guides stored in the model: undoable add/remove/clear, native file round trip | `m3-tape` |
| `m3-tool-rotate` | Rotate tool state machine (`tools/rotate.rs`): center, start arm, 15 degree snaps, typed angle (also right after) | `m3-transform` |
| `m3-tool-scale` | Scale tool state machine (`tools/scale.rs`): handles, typed factors, uniform and per-axis | `m3-transform` |
| `m3-tool-tape` | Tape tool state machine (`tools/tape.rs`): live distance, parallel guide lines, guide points, typed offset | `m3-guides-model` |
| `m3-tool-move` | Move tool state machine (`tools/translate.rs`): from point to point, inference, typed distance, copy modifier | `m3-move-merge` |
| `m3-app-pushpull` | Push/Pull tool in the editor: hover face, drag distance with snaps, typed distance (also right after), double click repeats | `m3-pushpull-merge` |
| `m3-app-move` | Move tool in the editor: selection or hovered entity, wires `tools/translate.rs` | `m3-tool-move`, `m3-app-pushpull` |
| `m3-app-rotate` | Rotate tool in the editor: protractor plane from inference, wires `tools/rotate.rs` | `m3-tool-rotate`, `m3-app-pushpull` |
| `m3-app-scale-flip` | Scale tool in the editor (wires `tools/scale.rs`) and Flip about red/green/blue | `m3-tool-scale`, `m3-app-pushpull` |
| `m3-app-tape` | Tape tool in the editor: wires `tools/tape.rs` | `m3-tool-tape`, `m3-app-pushpull` |
| `m3-ui-keys` | Keys P/M/Q/S/T for the new tools; projection toggle on Shift+P; `Action::Flip` | `m3-app-tape` |
| `m3-ui-overlay` | Pure overlay primitives for the M3 tools (face highlight, scale handles, protractor, guides) | `m3-ui-keys` |
| `m3-app-ui` | Window wiring for the M3 tools: toolbar, View/Edit menus (projection, flip), pointer events, modifiers, overlays painted; egui_kittest tests | `m3-ui-keys`, `m3-ui-overlay` |
| `m3-erase` | Erase in the kernel (`erase.rs`): selected edges, faces and instances deleted, edges that leave faces open take them along, one undo step (kernel, orchestrator) | |
| `m3-app-erase` | Del and Backspace erase the selection, Erase tool in the sidebar, Edit menu item | `m3-erase`, `m3-app-ui` |

- Push/Pull with typed distance; extrudes faces, creating side faces.
- Move (points, edges, faces, selection; with inference and typed distance; copy with modifier).
- Rotate with protractor, snapping to 15 degrees, typed angle.
- Scale with handles, typed factors, uniform and per-axis.
- Flip about red/green/blue planes of the selection.
- Tape measure with live distance; guide lines.
- Done on main from Tyrel's notes (no task rows): Help > About with version and git hash, selected faces as a tint only, Rotate protractor shown before the center click, exact Rotate angle when the cursor snaps to geometry.

## M4: Components and materials

| Task | What | Needs |
| --- | --- | --- |
| `m4-paint` | Paint one side of faces and instances, sample, create/edit/purge materials with unique names (kernel, `paint.rs`) | |
| `m4-make-component` | Make component / make group: the selection moves into a new definition, one instance in its place (kernel, orchestrator) | |
| `m4-explode` | Explode an instance into its parent body: geometry sticks and merges, nested instances move up (kernel, orchestrator) | `m4-make-component` |
| `m4-edit-path` | Editing inside an instance: open path, world/local transforms, pick, infer and box select in the open body with the rest still snappable (kernel, orchestrator) | |
| `m4-texture-model` | Texture size on materials and per-face texture placement; texture coordinates of a face point; native format v3 (kernel, orchestrator) | |
| `m4-texture-follow` | Texture maps move with their faces: transform (move, rotate, scale, flip), make component and explode compose each side's map with the inverse placement | `m4-texture-model` |
| `m4-texture-scene` | Kernel scene draws textures with coordinates; DAE import keeps texture placement, so imports stay textured after edits | `m4-texture-model` |
| `m4-texture-save` | Texture files stay found after Save As to another folder (paths rewritten relative to the new file) | `m4-texture-model` |
| `m4-app-edit-context` | Editor works in the open instance: double click opens, Esc or a click outside closes, every tool uses the open body | `m4-edit-path` |
| `m4-app-components` | Editor: make component / make group / explode on the selection in the open body (undo steps, messages) | `m4-make-component`, `m4-explode`, `m4-app-edit-context` |
| `m4-app-components-ui` | Edit menu Make Component / Make Group / Explode with a name prompt | `m4-app-components` |
| `m4-app-edit-view` | App wiring: while editing inside an instance the rest is drawn faded; View option to hide it instead | `m4-edit-view-scene`, `m4-app-edit-context` |
| `m4-edit-view-scene` | Scene drawing while editing inside an instance: the rest faded or hidden; status counts skip unused definitions (`kernel_scene_editing`, `document.rs`) | `m4-edit-path` |
| `m4-app-paint` | Paint Bucket tool (B): paints the clicked side, or the selection when clicking into it; Alt samples; current material | `m4-paint` |
| `m4-app-texture-position` | Editor: move, turn, scale and reset a texture on one side of a face (`position_texture`, one undo step each) | `m4-texture-model`, `m4-texture-scene` |
| `m4-app-texture-position-ui` | Texture position UI: typed move/turn/scale values and reset for the selected face's textured side | `m4-app-texture-position` |
| `m4-app-materials` | Editor: create (becomes current), edit and purge materials, one undo step each, messages | `m4-paint`, `m4-texture-model` |
| `m4-app-materials-ui` | Materials panel: list with swatches, new and edit (name, color, opacity, texture image and size), purge unused | `m4-app-materials` |
| `m4-fix-edit-overlays` | selection, Push/Pull face and Scale box drawn in world coordinates inside an open instance (`overlay::selection`, `transformed`) | |
| `m4-fix-refresh-speed` | renderer keeps loaded textures across uploads; opening/closing an instance only redraws (`Document::show_path`) | |
| `m4-fix-materials-width` | long material names and paths don't widen the Materials column | |
| `m4-orbit-pivot` | orbit about the model point under the cursor (`Camera::orbit_about`, `FlatScene::raycast`, `ViewState::pivot`) | |
| `m4-orbit-ground` | orbit over empty space pivots on the ground (z = 0) under the cursor (`Camera::ground_pivot`); orchestrator wires the fallback after `m4-orbit-pivot` merges | |
| `m4-dae-pinch-faces` | DAE import splits merged faces whose outline touches itself into a few clean faces instead of raw triangles (kernel import, orchestrator) | |
| `m4-copy` | duplicate a selection with a transform into a body (sticky), and clipboard extract/insert (kernel, orchestrator) | |
| `m4-app-move-copy` | Move tool: Ctrl toggles copy, the originals stay | `m4-copy` |
| `m4-app-copy-paste` | Edit > Cut / Copy / Paste (Ctrl+X/C/V); the pasted copy follows the cursor until a click places it | `m4-copy` |
| `m4-app-texture-handles` | texture position with handles on the face in the viewport (move, turn and scale) instead of typed values | |
| `m4-ui-menus` | File > Exit and recent files, Tools menu (every tool, grouped, with keys), About with license and contributors | |
| `m4-ui-status` | status bar without model counts; View > Model Info window with them; the measurement box moves into the status bar | |
| `m4-ui-axes` | red/green/blue axes drawn at the origin (View > Axes toggle); inside an open instance at its origin | |
| `m4-ui-materials-layout` | Materials panel buttons and a search box at the top, the list scrolls under them; list or tiles view | |
| `m4-zoom-cursor` | wheel and Zoom-tool zoom scale about the model point under the cursor, so a step close to a surface stays small and never passes it | |
| `m4-fix-copy-speed` | Move-copy froze on a large house: `validate` without all-pairs loops; copy/explode/make component check only the bodies they change; instance copies don't explode; explode leaves faces away from the copy alone (kernel, orchestrator) | |
| `m4-fix-dae-edges` | an opened DAE draws the kernel scene, so edges show at once (not only after the first edit) | |
| `m4-fix-clipboard-keys` | Ctrl+X/C/V through egui's Cut/Copy/Paste events (no key events arrive for them) | |
| `m4-axes-depth` | axes hidden behind nearer geometry (drawn in the GPU pass with depth) | |
| `m4-material-swatch-texture` | textured materials show their image in the Materials list and tiles | |
| `m4-texture-handles-2` | texture handles: short help in the status bar, grips that look different and change the cursor, drag from any corner, snapping to geometry, turn grip off the corners | |
| `m4-zoom-through` | Ctrl+wheel steps through the surface under the cursor | `m4-zoom-cursor` |
| `m4-ui-gpu-info` | Model Info names the graphics adapter and backend in use | |
| `m4-axes-screen` | axes thin again: extra lines keep a fixed pixel width and screen-space dashes, drawn past the scene's far distance (renderer) | |
| `m4-texture-turn` | texture turns are rigid on the face (no skew after a stretch); press-drag-release on the texture grips | |
| `m4-purge-confirm` | Purge Unused lists the materials it will remove and asks first | |

- Make component from selection; edit in place (all instances update); option to hide the rest of the model while editing; groups.
- Materials: create/edit colors and image textures; paint bucket; texture positioning basics; materials survive save/load and DAE import.

## M5: Sun

| Task | What | Needs |
| --- | --- | --- |
| `m5-solar` | Solar position from place, date and time (low-precision solar theory, own code), the sun's direction in model axes with the north angle (`sun.rs`; calendar helpers already on main) | |
| `m5-geo-model` | Geolocation and shadow settings stored in the model: undoable records that don't bump the revision, model equality, native format v4 | |
| `m5-render-sun` | Renderer: lit faces shaded by the sun (light/dark, side seen by the viewer) when `Style::sun` is set | |
| `m5-render-shadows` | Renderer: shadow map from the sun; faces receive shadows, optional shadows on the ground plane; lavapipe tests | `m5-render-sun` |
| `m5-app-sun` | Editor/app: the model's settings give `Style::sun` each frame; setting geolocation or shadow settings is one undo step; redraw on change | `m5-solar`, `m5-geo-model`, `m5-render-sun` |
| `m5-app-shadows-ui` | Shadows panel widget: shadows on/off, sun shading, time and date sliders, light/dark, on ground; View > Shadows item; egui_kittest tests | `m5-app-sun` |
| `m5-app-geo-ui` | Geolocation form widget: typed latitude, longitude, north angle and UTC offset with checks; egui_kittest tests | `m5-app-sun` |
| `m5-app-sun-windows` | App wiring: Shadows window (slider drags preview, release commits one undo step) and Geolocation window opened from Model Info; real-window check on 05-house | `m5-app-shadows-ui`, `m5-app-geo-ui` |
| `m5-shadow-cascades` | Fix from feedback: shadow edges jagged up close. Cascaded shadow maps fitted to slices of the view, texel-snapped, bias per cascade texel | |
| `m5-geo-globe` | From: a globe in the Geolocation window (Natural Earth outlines, ADR-006); drag turns, click picks latitude/longitude and a guessed UTC offset | |

- Geolocation (latitude, longitude, true north angle), date and time.
- Solar position (own implementation from a public-domain algorithm description), shadow mapping in the renderer, light/dark settings.

Done when: on 05-house, setting a location, date and time shows shadows on the house and the ground that move as the time slider moves; the settings survive save and reopen; navigation stays smooth with shadows on (release build). After the first try: shadow edges stay sharp when zoomed in close, and the Geolocation window has a globe to pick the place.

## M6: UI

Tyrel's UI items deferred from M4, inserted after M5 at his request.

| Task | What | Needs |
| --- | --- | --- |
| `m6-icons` | Own vector icons for every tool and the Materials buttons (drawn in code, theme color), icon button with tooltip | |
| `m6-toolbar-layout` | Toolbar layout data: one toolbar per tool group, show/hide, dock on any edge or float, add/remove/reorder tools, new toolbars; layout file | |
| `m6-dock-layout` | Panel layout data: Entity Info, Materials, Components, Shadows open/closed, left/right column or floating, collapsed, column widths, drop rules; layout file | |
| `m6-toolbar-ui` | Toolbar strip widget (grip, icon buttons, tooltips), drop-target rule; app draws the toolbars from the layout, drag a grip to another edge or to float; layout saved | `m6-icons`, `m6-toolbar-layout` |
| `m6-toolbar-customize` | View > Toolbars (show/hide, Customize..., Reset); Customize window: add, remove, reorder tools, new toolbars | `m6-toolbar-ui` |
| `m6-materials-icons` | Materials panel: List/Tiles and New/Edit/Purge as icon buttons with tooltips | `m6-icons` |
| `m6-entity-info` | Entity Info panel widget: selection type, size/length/area, materials, definition and instance names; rename a component or group (one undo step) |  |
| `m6-components-panel` | Components panel widget: the model's definitions with drawn thumbnails, search, list/tiles; click reports which to place | |
| `m6-components-place` | Editor: place an instance of a definition (follows the cursor, click places, Esc cancels, one undo step) | `m6-components-panel` |
| `m6-components-import` | Kernel: `import_component` turns a loaded model into a new component definition (one undo step) | `m6-components-place` |
| `m6-components-import-ui` | Components panel Import button, file dialog, reads the file, then starts placing the new component | `m6-components-import`, `m6-dock-ui` |
| `m6-dock-ui` | App: host the four panels in the docking columns or floating windows; drag a title to dock or float, collapse, resize columns; View menu items; Shadows window becomes a panel; layout saved | `m6-dock-layout`, `m6-entity-info`, `m6-components-panel`, `m6-materials-icons` |
| `m6-panel-speed` | Feedback: Entity Info and Components keep their results between frames; thumbnails capped (the lock-up on a big group) | |
| `m6-menus` | Feedback: tool icons in the Tools menu, shortcuts right-aligned in every menu, a drawn submenu arrow (Roboto lacks egui's arrow glyph, shown as "?") | |
| `m6-panel-stack` | Feedback: each docked panel scrolls on its own (Components and Materials scrolled together) and can be resized; no doubled titles; View > panel opens or reveals it, only the close button hides it; drawn header buttons | `m6-panel-speed` |
| `m6-texture-panel` | Feedback: Texture Position becomes its own panel | `m6-panel-stack` |
| `m6-toolbar-drag` | Feedback: an outline shows where a dragged toolbar will land; dropping between toolbars inserts it there | |
| `m6-icons-2` | Feedback: Extrude, Rotate, Scale, Tape Measure, Eraser, Paint Bucket and Pan redrawn; arcs centred; every icon centred in its square | |
| `m6-rename-extrude` | Feedback: Push/Pull renamed Extrude in toolbar, menus, tooltips (after menus and toolbar-drag merge: shared test files) | `m6-menus`, `m6-toolbar-drag` |
| `m6-toolbar-customize-2` | Feedback: Customize window as two lists (on the toolbar / available) with icons; drag between them and to reorder | `m6-icons-2`, `m6-toolbar-drag`, `m6-rename-extrude` |
| `m6-eyedropper` | Feedback: Materials panel eyedropper; click a face and its material becomes current | `m6-panel-stack` |
| `m6-native-look` | Feedback: style pass toward a desktop look (system UI font, theme from the OS, spacing, menu highlight) | `m6-menus`, `m6-panel-stack` |
| `m6-eyedropper-2` | Round 3: sampling keeps the tool (a double-click painted), button stays pushed in and cancels, pipette icon and cursor, current tile boxed and scrolled into view | `m6-eyedropper` |
| `m6-menus-2` | Round 3: menus as wide as their content, icon column on every row, check marks for show/hide items, View regrouped, "..." on About and Model Info | `m6-menus` |
| `m6-panel-collapse` | Round 3: collapsing a docked panel keeps the other title bars in place (free space opens at the bottom of the column) | `m6-panel-stack` |
| `m6-toolbar-side-width` | Round 3: a toolbar docked left or right is as narrow as the toolbar, no resize handle | `m6-toolbar-drag` |
| `m6-toolbar-customize-3` | Round 3: Customize window drops the old per-tool buttons; rename a toolbar | `m6-menus-2` (toolbars.rs) |
| `m6-dialogs` | Round 3: dialogs after the Windows guidelines: text box labels end with ":", buttons at the bottom right on one line with a gap above, a highlighted default button that Enter presses, larger, bordered buttons | `m6-menus-2`, `m6-eyedropper-2` |
| `m6-eyedropper-deep` | Round 4: eyedropper and Alt+click sample the material drawn under the cursor, also on faces inside components (kernel `infer::material_in`) | `m6-eyedropper-2` |
| `m6-confirm` | Round 4: confirmation before deleting or resetting toolbars and resetting panels; New/Rename Toolbar ask for the name in a dialog | `m6-toolbar-customize-3`, `m6-dialogs` |
| `m6-units` | Round 4: kernel length format per model (mm, cm, m, in, decimal ft, architectural with 1/1 to 1/64 in), lengths and areas written in it, undoable setting, native file version 5 | |
| `m6-units-ui` | Round 4: Model Info "Units" section; every length and area in the app (measurement box, Entity Info, status bar, Model Info, texture and material sizes) in the model's format (write after `m6-units` merges) | `m6-units` |

- Icon toolbars by tool group (own icons), toolbars that can be shown, hidden and rearranged.
- Dockable side panels (Materials, Shadows, Entity Info, Components) instead of floating windows.
- Entity Info panel: the selection's type, tag/material, size and editable fields.
- Components pane: the model's definitions with thumbnails, place by drag or click.
- List/Tiles icons in the Materials panel.

Done when: tools are icon buttons grouped by kind along the top by default; each toolbar can be hidden, moved to another edge or floated, and customized (tools added, removed, reordered), and the arrangement survives a restart; Entity Info, Materials, Components and Shadows dock in the left or right column or float, collapse, and survive a restart; Entity Info describes the selection and renames components and groups; every length and area shows in the model's units, chosen in Model Info; Components lists the model's definitions with thumbnails, places one by click, and imports a file; the Materials panel buttons are icons. Checked in the real window before Tyrel tries it.

## M7: 3D printing

Tyrel's request: print-ready solids without plugins. Placed right after M6; order confirmed by Tyrel (2026-10-28): 3D printing, then Windows, then Follow Me/offset, then tags. Started 2026-10-29 (Tyrel lifted the limit). Mesh files live in the `modeler-mesh` crate.

| Task | What | Needs |
| --- | --- | --- |
| `m7-solid-check` | Kernel: per group or component, a solid report: open, loose and shared edges, reversed and internal faces, shells, cavities; volume when solid (kernel, orchestrator) | |
| `m7-solid-repair` | Kernel: reverse flipped faces, remove internal and stray faces, fill a hole whose border is one flat loop; one undo step; report what it couldn't fix (kernel, orchestrator) | `m7-solid-check` |
| `m7-curves` | Kernel: arcs and circles keep their center, radius and angles through edits and save (native format v6), so export can re-segment them by chord tolerance (kernel, orchestrator) | |
| `m7-curves-carry` | Kernel: curves carried into and out of groups and components (make group/component, explode, copy/paste, import) and onto push/pull's new cap, so a pulled circle is a cylinder with a curve at each end (kernel, orchestrator) | `m7-curves` |
| `m7-print-mesh` | Export mesh: each solid group or component (whole model or selection) as world-space triangles in mm, with name and material color; curves at the chosen tolerance | `m7-solid-check`, `m7-curves`, `m7-curves-carry` |
| `m7-export-stl` | Binary STL writer: one file per object, or all in one | `m7-print-mesh` |
| `m7-export-3mf` | 3MF writer: units, one object per solid, names, colors from materials | `m7-print-mesh` |
| `m7-import-stl` | STL (binary and ASCII) reader; each solid a group, triangles welded and merged into faces by the DAE import's merge (`modeler-mesh`) | |
| `m7-import-3mf` | 3MF reader: objects, units, names; same path to the kernel as STL | `m7-import-stl` |
| `m7-import-ui` | File > Open and File > Import... take STL and 3MF (import adds the groups to the open model), units choice (mm default) | `m7-import-stl`, `m7-import-3mf` |
| `m7-roundtrip` | Acceptance: closed corpus solids exported to 3MF and STL and re-imported keep volume and bounding box; deliberately broken models found by the check and fixed by repair; own mesh validator in the oracle | `m7-export-stl`, `m7-export-3mf`, `m7-import-stl`, `m7-import-3mf`, `m7-solid-repair` |
| `m7-solid-ui` | Solid status and volume in Entity Info, problem edges and faces highlighted in the viewport, Repair button | `m7-solid-repair`, `m7-clearance-ui` |
| `m7-export-ui` | File > Export 3MF... and Export STL...: selection or whole model, units (mm default), curve tolerance | `m7-export-stl`, `m7-export-3mf` |
| `m7-print-setup` | Print Setup panel: bed presets and custom size, bed outline in the viewport, fits-the-bed check, Drop to Bed, overhang angle field | `m7-print-mesh`, `m7-overhang` |
| `m7-overhang` | View > Overhangs: faces leaning past the overhang angle (45° until Print Setup offers it) tinted in the viewport; faces on the bed excluded | |
| `m7-clearance` | Fit check: pick two parts, highlight where the gap between them is under the clearance (default 0.2 mm) (Tyrel chose fit check first) | `m7-solid-check` |
| `m7-clearance-ui` | Tools > Fit Check: pick two groups or components, clearance field in mm (default 0.2), flagged faces tinted in the viewport, report in the status bar | `m7-clearance`, `m7-overhang` |
| `m7-clearance-offset` | Kernel: grow/shrink a flat-faced solid: every face moves in or out by a distance, vertices where the moved planes meet; refuses curved parts, collapses and self-overlap; one undo step for several parts (kernel, orchestrator) | `m7-clearance`, `m7-solid-repair` |
| `m7-clearance-offset-ui` | Tools > Grow by Clearance and Shrink by Clearance on the selected groups and components, using the fit check's clearance field; status bar says what changed and why a part was refused | `m7-clearance-offset`, `m7-clearance-ui` |
| `m7-text-outline` | Font outlines to flat loops (outer CCW, holes CW) at a chosen size (`modeler-dae/text.rs`, skrifa) | |
| `m7-text-3d` | Kernel: text loops on a face drawn and pushed out (emboss) or in (engrave) with push/pull, the part kept a solid; refuses text too big for the face, over its border, or deeper than the part; one undo step (kernel, orchestrator) | `m7-solid-repair` |
| `m7-text-3d-ui` | Tools > 3D Text: text, font size, height, emboss/engrave, click a face to place | `m7-text-outline`, `m7-text-3d` |
| `m7-fix-export-fit` | Sign-off fixes: Export 3MF/STL enabled when the model has a group or component; export file name from the model's name without its extension; viewport redraws after the Fit Check tint changes | |
| `m7-fix-marks` | Sign-off fix: open, loose and shared edges drawn in the problem color over the selection outline, so a selected part shows what keeps it from being a solid | |
| `m7-fix-dialogs` | Sign-off polish: Enter presses OK in the Export, Mesh units and 3D Text dialogs; Print Setup opens below the menu bar | |

Done when: Entity Info says whether a group or component is a solid, with its volume, and the viewport marks what keeps it from being one; Repair fixes reversed and internal faces and simple flat holes in one undo step; File > Export 3MF... and Export STL... write files at the right size (mm) that re-import with the same volume and bounding box; STL and 3MF files open or import as editable groups; the print bed outline and fits-the-bed check, Drop to Bed, overhang tint, fit check between two parts, grow/shrink by clearance and 3D text work. Checked in the real window before Tyrel tries it.

## M8: Windows

Moved up by Tyrel (2026-10-28) so beta testers can try the app after 3D printing.

- Windows build in CI (cross-compile or a Windows runner), release artifacts.
- A simple installer that removes older installed versions (upgrade in place) and an uninstaller. Auto-update comes later (Future).
- The product's public name is Drydock (Subspace Drydock, by Subspace Systems), Tyrel (2026-11-01); `modeler` stays the codename. The installer and packaging use the new name.

| Task | What | Needs |
| --- | --- | --- |
| `m8-rename-text` | User-visible name becomes Drydock: window title, About box (Subspace Drydock, by Subspace Systems), version line, menus, status and error messages, STL header, README; a test that no shown text says "modeler" | |
| m8-rename-crates (done directly, no task) | Every crate becomes `drydock-*` (the app crate and its program `drydock` / `drydock.exe`), crate folders, Rust paths and the developer environment variables with them (Tyrel, 2026-11-01: "Rename everything") | `m8-rename-text` |
| `m8-rename-extension` | Native files saved as `.drydock` with first line `drydock-model`; `.modeler` files and the old first line keep opening; the installer registers only `.drydock` (Tyrel, 2026-11-01) | `m8-rename-text` |
| `m8-rename-config` | Settings folder becomes `drydock` (Linux) / `Drydock` (Windows) and the override `DRYDOCK_CONFIG_DIR`; the old folder and variable are ignored, settings start fresh (Tyrel, 2026-11-01) | `m8-rename-crates` |
| `m8-guide-build` | User guide generator `drydock-guide`: Markdown in `docs/guide/` to static HTML with contents sidebar, anchors, link/image checks and an offline search index (Tyrel) | |
| `m8-guide-help` | Help > User Guide (F1) opens the bundled guide in the browser | `m8-guide-build` |
| `m8-guide-text-start` | Guide pages: welcome, window, navigation, selecting, drawing, push/pull | `m8-guide-build` |
| `m8-guide-text-more` | Remaining guide pages | `m8-guide-text-start` |
| `m8-win-exe` | The program builds for Windows (`drydock.exe`): no console window, icon and version info, Windows settings folder | `m8-rename-config` |
| `m8-installer` | NSIS installer script with in-place upgrade, `.drydock` file type and uninstaller | |
| `m8-release` | Release script `packaging/release.sh`: Windows build, installer, optional signing, SHA256SUMS, INSTALL notes (SmartScreen, Smart App Control) | `m8-installer`, `m8-win-exe` |
| m8-win-ci (done directly, no task) | Build checks compile the Windows target and the installer script (cross toolchain and NSIS in the build image) | `m8-installer-fix` |
| `m8-installer-fix` | Installer script compiles (64-bit registry view and all-users folders set at start-up, for the uninstaller too) and an upgrade removes the old version, wherever it was installed | |
| `m8-release-guide` | The release script builds the user guide into the installer when no guide folder is given | |
| `m8-version` | One version everywhere: Help > About, the .exe's file properties, the installer and Add/Remove Programs all show the release version, and About shows the commit instead of "unknown" (Tyrel, 2026-11-03) | |
| `m8-installer-notice` | When an older Drydock is installed, the installer says so and that it will replace it before going ahead (Tyrel) | `m8-version` |
| `m8-guide-search` | The guide's search box finds pages (its script ran before the box existed) | |
| `m8-guide-wording` | Guide describes Drydock as a general 3D modeler (architecture first, 3D printing one use) and calls the tool Extrude, not Push/Pull | |

## M9: Follow Me and offset

- Follow Me: extrude a face along a path of connected edges.
- Offset: offset a face's edges inward/outward by a distance, with typed value.

| Task | What | Needs |
| --- | --- | --- |
| `m9-sweep-path` | Kernel: a set of edges or a face's outer loop as one ordered sweep path (`sweep.rs`) | |
| `m9-sweep-face` | Kernel: sweep a profile face along a path (`sweepface.rs`: side faces, mitred joints, end caps, closed rings), one undo step | |
| `m9-followme-tool` | Follow Me tool: pick the profile face and the path, preview, apply | `m9-sweep-path`, `m9-sweep-face` |
| `m9-sweep-curves` | Curves carried through a sweep (profile arcs stay arcs on the swept surface edges) | `m9-sweep-face` |
| `m9-offset-face` | Kernel: offset a face's loops in its plane, mitred corners, inward split or outward ring (`faceoffset.rs`) | |
| `m9-offset-tool` | Offset tool: pick a face, drag or type the distance, preview, apply | `m9-offset-face` |
| `m9-offset-message` | Fix: Offset's refusal message stays in the status bar (the window calls the pointer move every frame, which cleared it) | `m9-offset-tool` |
| `m9-followme-undo` | Fix: Undo and Redo drop Follow Me's picks and preview, as for Offset and Extrude | `m9-followme-tool` |
| m9-guide-followme (done directly, no task) | User Guide: a Follow Me section, and the arrow keys that lock a shape's drawing plane | `m9-followme-tool` |
| `m9-followme-button` | Fix: Follow Me gets key `F`, a toolbar button after Offset, and its icon in the Tools menu | `m9-followme-tool` |
| m9-version (done directly, no task) | Fix: workspace version 0.9.0, so a plain cargo build's Help > About says 0.9.0 | |
| `m9-guide-dev` | Fix: Help > User Guide works from a plain `cargo build`/`cargo run` (the build makes the guide) | |
| `m9-linux-titlebar` | Fix: Linux window gets the GNOME-style title bar with title text (winit sctk-adwaita), app id and Drydock icon | |
| `m9-linux-desktop-entry` | Fix: Linux desktop entry and hicolor icons so the dock shows Drydock | `m9-linux-titlebar` |

Done when: Follow Me sweeps a face along an open and a closed path, and Offset insets and outsets a face by a dragged or typed distance, both one undo step each, checked in the real window.

## M10: Tags and model library hook

- Brand: the Subspace look from `design/brand/`: theme colors for light and dark, Roboto fonts, the new icon set, viewport colors, app icon and About box.
- Tags: assign entities to tags; show/hide tags.
- Library hook: import pipeline abstracted behind a "model source" interface so an online library could be added later.

| Task | What | Needs |
| --- | --- | --- |
| `m10-brand-theme` | Brand colors as egui `Visuals` for light and dark (README table), corners 4/8, flat with shadows only on menus and popups, text contrast at least 4.5:1 | |
| `m10-brand-fonts` | Roboto Regular and Medium for all UI, Roboto Mono Regular and Medium for numbers; the OS-font lookup goes | |
| `m10-brand-icons` | The 24 icons from `design/brand/icons/`, tinted by the theme at 1x and 2x; active tool in accent with the orange bar | `m10-brand-theme` |
| `m10-brand-dialog-buttons` | Primary dialog buttons in the action color (violet) with the on-action label | `m10-brand-theme` |
| `m10-brand-viewport` | Viewport background, edges, front faces, rose back faces and axis colors per theme | `m10-brand-theme` |
| `m10-brand-numbers` | Measurements box and Entity Info numbers in Roboto Mono with units; Measurements box corners 2 left, 8 right | `m10-brand-theme`, `m10-brand-fonts` |
| `m10-brand-app-icon` | App icon from the new logo: `drydock-256.png`, the Windows `.ico` and the Linux hicolor sizes (favicon for 16 and 32) | `m10-brand-icons`, `m9-linux-desktop-entry` |
| `m10-brand-about` | Help > About: the horizontal lockup in the current theme, the version, "A Subspace Systems product." | `m10-brand-icons` |
| `m10-theme-default-dark` | When the OS doesn't say light or dark, Drydock starts in Dark | `m10-brand-theme` |
| `m10-tags-kernel` | Tags in the model: a tag has a name and a visible flag; groups and component instances can carry one tag; add, rename, remove (untags), show/hide, assign, all undoable; saved in the native format (v7) | |
| `m10-tags-hidden` | Instances whose tag is hidden are left out of drawing and export (not deleted) | `m10-tags-kernel` |
| `m10-tags-hidden-pick` | Hidden instances are left out of picking, inference/snapping and box selection | `m10-tags-hidden` |
| `m10-tags-hidden-selection` | Hiding a tag drops its instances from the selection (and closes an edit path through one); Editor `set_tag_visible` as one undo step | `m10-tags-hidden` |
| `m10-tags-panel` | Tags panel: list with an eye toggle per tag, add, rename, delete | `m10-tags-kernel` |
| `m10-tags-assign` | Assign the selected groups and components to a tag from the panel and from Entity Info; show the tag there | `m10-tags-panel` |
| `m10-model-source-trait` | `ModelSource` interface (list, fetch bytes plus name) and a local-file source that picks the reader by extension | |
| `m10-model-source-wire` | The Import dialog and the component import go through a `ModelSource`, so an online library can be added as another source later | `m10-model-source-trait` |
| `m10-viewport-gamma` | Sign-off fix: the viewport image reaches egui as an sRGB texture and is drawn too dark (Dark background #010103 instead of #050A19); hand egui a non-sRGB view so the brand viewport colors show as specified | |
| `m10-tags-rename-width` | Sign-off fix: renaming a tag widens the right-hand dock for good; keep the rename box inside the panel's width | |
| `m10-open-dialog-primary` | Sign-off fix: the Open / Import file dialog's confirming button in the action color, like the other dialogs | |
| `m10-import-component-tolerant` | Sign-off fix: importing a DAE as a component is refused when the file already has intersecting edges (corpus models); refuse only problems the import itself adds, and say why | |
| `m10-tags-row-layout` | Sign-off fix: since the rename-width fix the tag name sits right-aligned next to Assign, far from its eye; name (or rename box) left next to the eye, Assign and delete at the right edge | `m10-tags-rename-width` |
| `m10-entity-info-tag-width` | Sign-off fix: a long tag name in Entity Info's Tag box widens the right-hand dock for good; keep the box inside the panel's width (name truncated), label on the left like the other rows | |
| `m10-start-state` | Feedback fix: the app opens on a new empty model, as after File > New, and Select is the starting tool (was Orbit) | |
| `m10-theme-linux-portal` | Feedback fix: on Linux, read the desktop's light/dark setting (freedesktop portal `color-scheme`) at start and follow changes while running; GNOME "Default" is Light; Dark only when the desktop has no setting | |
| `m10-tags-eye-icon` | Feedback fix: an eye and a hidden-eye icon in the brand icon set (`generate_icons.py`), drawn by the Tags panel instead of the circle | |
| `m10-background-kernel` | Feedback: the model's background settings (background color, sky on/off and color, ground on/off and color; new models: light blue sky, neutral grey ground), undoable, saved in the native format (v8) | |
| `m10-sky-ground-render` | Feedback: the renderer draws the sky above the horizon and the ground below it, or the plain background | |
| `m10-background-model-info` | Feedback: a Background section in Model Info edits those settings; the viewport takes its background, sky, ground, edge and face colors from the model, not the OS theme | `m10-background-kernel`, `m10-sky-ground-render` |
| `m10-color-picker-srgb` | Sign-off fix: the Model Info background and Materials color buttons treat the stored sRGB colors as linear, so the swatch and picker show a lighter color than the viewport draws (sky #A8C8E8 drawn, #D4E5F5 shown); edit them as sRGB | |
| `m10-ground-shadow-pass` | Feedback fix: with Shadows on Ground on, the ground is painted in the background color instead of the ground color, and when zoomed out the part nearer than the model (bottom of the viewport) drops its shadows and shows a different color; shade the model's ground color and intersect each pixel's ray from the eye, not the near plane | |
| `m10-slider-visuals` | Feedback fix: sliders show a visible rail in Light and Dark, and the handle changes on hover like buttons do | |
| `m10-button-text-center` | Feedback fix: button labels are centered vertically when the button is taller than its text (dialog buttons such as Model Info's Close sit 3 px high) | |
| `m10-ground-pass-horizon` | Sign-off fix: with Show Shadows on, the ground pass paints the sky in the ground color when the eye is at or below ground level (Front/Back/Left/Right views zoomed out, or orbiting under the ground); draw the shadowed ground only where the eye is above it and the ray points down | `m10-ground-shadow-pass` |
| `m10-menu-fit` | Feedback fix: in a short window, a long menu (Tools) moves up over the menu bar and its last items are cut off at the bottom; open every menu right below its title, never over the menu bar, and let a menu taller than the space below scroll | |

## M11: Fixes and dialogs

Tyrel agreed (2026-11-08): dialogs and tool windows become their own OS windows that belong to the main window (kept above it, opened over it, own title). Modeless ones leave the main window usable; prompts block it until answered. The windowing library gets a small local patch that tells the desktop which window a dialog belongs to (Wayland, X11, Windows). Open and Save use the system's file picker (Tyrel, 2026-11-08).

| Task | What | Needs |
| --- | --- | --- |
| `m11-materials-form-width` | Fix: opening the Materials "New Material" form widens the right dock a bit more with every click or scroll, and the Opacity number and Texture field run past its right edge; the form fits the dock's width and leaves it unchanged | |
| `m11-winit-parent` | Local patch of the windowing layer: every dialog window names the main window as its parent (Wayland, X11 transient-for and dialog type, Windows owner), so the desktop keeps it above the main window and places it over it | |
| `m11-dialog-window` | A dialog-window helper (own OS window, own title, opens centered over the main window where the platform allows, closes from its title bar; drawn inline in UI tests); Model Info and About move to it | `m11-winit-parent` |
| `m11-dialog-sun` | Shadows and Geolocation open in their own windows | `m11-dialog-window` |
| `m11-dialog-print-toolbars` | Print Setup and Customize Toolbars open in their own windows | `m11-dialog-window` |
| `m11-winit-modal` | The windowing patch also marks a dialog window as modal (Wayland dialog hint, X11 modal state, Windows disables the owner) | `m11-winit-parent` |
| `m11-modal-window` | Modal mode for the dialog-window helper: the main window ignores clicks and keys while it is open; the shared prompts and the Make Group/Component name prompt move to it | `m11-dialog-window`, `m11-winit-modal` |
| `m11-window-text-focus` | Fix: a text field that takes focus as its dialog window opens (the Make Group/Component name, the shared name prompt) gets typing, Enter and Escape in the real window on Linux (X11), and the modal-window real-window tests run in the test gate | `m11-modal-window` |
| `m11-gui-env-rename` | Fix: the real-window tests for dialog windows and the startup title read the renamed GUI-tests variable, so they run in the gate, and what they then find is fixed | `m11-title-fresh-doc` |
| `m11-modal-dialogs` | The remaining prompts (unsaved changes, 3D text, export options, mesh units, purge unused) open as modal windows | `m11-modal-window` |
| `m11-native-file-dialogs` | Open, Import, Add Models, Save, Save As and Export (file and folder) use the system's own file picker (the desktop portal on Linux, the standard dialog on Windows), owned by the main window; our own picker stays only as the fallback when no system picker is available | |
| `m11-title-fresh-doc` | Fix: the window title for a fresh, unsaved document | |
| `m11-modal-file-dialogs` | Open and Save dialogs (our fallback picker) show through the modal dialog window | `m11-modal-window` |
| `m11-floating-panels` | A floating dock panel (Materials, Entity Info and the rest) is its own window above the main window; docking it again closes that window | `m11-dialog-window` |
| `m11-dialog-fit-content` | Fix: dialog windows fit their content instead of a fixed size that cuts it off (Model Info hides Background, Geolocation... and Close; Customize Toolbars cuts its tool list; Export STL/3MF hides OK and Cancel); taller than the screen, they scroll | |
| `m11-dialog-keep-position` | Fix: a dialog window opens centred over the main window but then stays where it is; moving the main window no longer pulls it back to the centre (Tyrel, Windows; same on Linux X11) | |
| `m11-dialog-app-id` | Fix: dialog windows and floating panels carry Drydock's application id and icon, so the Linux desktop counts them as part of Drydock instead of separate unknown apps in the dock and window switcher (Tyrel, Ubuntu) | `m11-dialog-keep-position` |
| `m11-wayland-dialog-buttons` | Fix: on GNOME Wayland, where Drydock draws its own title bars, dialog windows show only a close button (no minimize or maximize), as on Windows and X11 (Tyrel) | |
| `m11-picker-after-prompt` | Fix: on Windows, cancelling the system Save picker opened from Export STL's options left the main window disabled for good (Tyrel); the system picker starts only once the prompt window that asked for it is gone, and the main window is enabled again whenever the picker returns with no prompt of ours open | |
| `m11-unsaved-save` | Fix: Save in the unsaved-changes prompt (File > New, File > Open, closing the window) only closed the prompt; it now saves (asking for a name through the file picker when the model has none) and then goes on with New, Open or closing, and does nothing more when the picker is cancelled | |

## M12: Pop-up menus and tool cursors

Menus become real pop-up windows that can reach past the main window's edge. Every tool gets its own cursor (Tyrel 2026-10-29, raised again 2026-11-09): the arrow only for Select; the drawing tools a pencil whose tip sits on the drawn point; the other tools their toolbar icon, with the hotspot on the working point (Paint Bucket: the bottom of the pouring paint); the bucket mirrored left-to-right everywhere it appears. Hotspots (Tyrel, 2026-11-09): most brand icons carry a small ring (the `rings` in `design/brand/icons/generate_icons.py`: line, rectangle, circle, arc, arc3, offset, followme, move, rotate, scale), and the ring's center is the cursor's clicking point; so the drawing tools use their own icon with the ring on the point instead of a pencil. Icons without a ring use their working point: Push/Pull and Orbit their dot, Paint Bucket the drip, Eyedropper the tip; Tape, Eraser, Pan and Zoom get a point chosen at planning. Cursors need a dark outline so the white ink shows on light backgrounds. All cursor art is our own. Hotspots chosen at planning: Tape the middle of its left end tick; Eraser the lower-left corner of the eraser body; Pan the palm center; Zoom the center of the lens.

| Task | What | Needs |
| --- | --- | --- |
| `m12-version` (done directly, no task) | Fix: a plain build's Help > About still said 0.9.0 (Tyrel); the workspace version becomes 0.11.0 now that M11 is accepted, and the version test accepts any later version so future bumps don't break it | |
| `m12-cursor-art` | Cursor images made by an extension of `design/brand/icons/generate_icons.py`: one 32x32 PNG per tool (icon redrawn with a dark outline, bucket mirrored) plus a hotspot table; a test checks every tool has an image, the hotspot is inside it and the outline pixels exist | |
| `m12-cursor-set` | The viewport shows the active tool's cursor (Select keeps the arrow) through egui-winit's custom cursor path; Orbit/Pan/Zoom while their tool or middle-drag is active; kittest + real-window check of the cursor name | `m12-cursor-art` |
| `m12-bucket-mirror` (done directly, no task) | Checked: the bucket already pours left in every copy (brand icon, cursor image; no other copies exist); a test now pins it | |
| `m12-winit-popup` | Local winit patch, X11 and Windows: a pop-up window kind (no title bar, no taskbar entry, owned by the main window, placed at a screen position, closes on focus loss or Escape) | |
| `m12-winit-popup-wayland` | Same patch on Wayland: pop-up windows as `xdg_popup` with a positioner anchored to the main window and an input grab, so they can reach past the window edge | `m12-winit-popup` |
| `m12-popup-window` | A pop-up helper in the app (own OS window at a given screen position sized to its content; inline in UI tests; falls back to an in-window area when the platform cannot) | `m12-winit-popup` |
| `m12-menu-popups` | File, Edit, View, Camera, Draw, Tools, Window and Help menus open as pop-up windows below their title, past the window edge when needed; hover-switching between titles keeps working | `m12-popup-window` |
| `m12-submenu-popups` | Submenus (View > Toolbars and the others) and context menus open as pop-up windows to the side; the M10 scroll-to-fit stays as the fallback | `m12-menu-popups` |
| `m12-menu-close-outside` | Fix (sign-off): an open pop-up menu closes on a click in the main window, on Escape there and when Drydock loses focus, even though the pop-up itself never has keyboard focus (Windows pop-ups never take it); arrow keys switch menus from either window | `m12-submenu-popups` |
| `m12-popup-wayland-on` | Fix (sign-off): turn the pop-up windows on for Wayland now that the winit patch makes them `xdg_popup`s, placed relative to the main window's content | `m12-menu-close-outside` |
| `m12-menu-focus-loss` | Fix (sign-off 2): a menu closes by itself about a quarter second after Drydock loses focus (today it waits for the next mouse or key event in Drydock, so it stays over the other app); an arrow key pressed in a focused pop-up switches menus and keeps the new one open | `m12-popup-wayland-on` |
| `m12-wayland-popup-hang` | Fix (Tyrel): on GNOME a click on any menu title freezes Drydock. The Wayland pop-up grabs with the button-release serial, GNOME refuses the grab and dismisses the pop-up before configuring it, and window creation waits for a configure forever. Grab with the press (or key) serial; stop waiting when the pop-up is dismissed | |
| `m12-popup-paint` | Fix (Tyrel, Windows): menus visibly draw themselves (a black rectangle grows, then the menu fills in), their rounded corners are black and a black line sometimes crosses the top. A pop-up opens at its final size and is shown only after its first frame is painted; its frame is square and fills the whole window (Windows 11 rounds and shadows it natively) | |
| `m12-wayland-startup-hang` | Fix (sign-off 4): on Wayland Drydock deadlocks before its window appears. `m12-wayland-popup-hang` made the Wayland `request_redraw` lock the window state, and `request_inner_size` (called while creating every window) already holds that lock | |
| `m12-wayland-popup-stack` | Fix (sign-off 4, winit side): a pop-up can have a pop-up as its parent (positioned in the parent's coordinates), a grab is only taken when the parent is the topmost pop-up, and a pop-up whose size changes is repositioned so the compositor keeps it on screen | `m12-wayland-startup-hang` |
| `m12-wayland-popup-switch` | Fix (sign-off 4, app side): a submenu names its menu as the parent pop-up, and switching menus (hover, Left/Right) destroys the old pop-up the frame before the new one is created | `m12-wayland-popup-stack` |
| `m12-wayland-popup-order` | Fix (sign-off 5): on Wayland a pop-up never outlives its order. Closing a menu with its submenu open (an item in the submenu, Escape, a click outside, focus loss, switching menus) destroys the submenu's pop-up first, and the menu's only on a later frame (GNOME kills Drydock with "destroyed popup not top most popup" today). Switching menus destroys the old pop-up before creating the new one, so the new one takes a grab and its submenu's grab is legal | `m12-wayland-popup-switch` |
| `m12-wayland-submenu-place` | Fix (sign-off 6): on Wayland View > Toolbars opens overlapping its menu, shifted up and left by the menu's own position (GNOME put it at (189, 579) inside View instead of about (266, 605)), so a click where the submenu should be lands in the main window. Wayland reports no window positions, so the app can only give the submenu's place relative to its menu; the winit patch must take a pop-up-parented position in the parent pop-up's coordinates instead of subtracting the parent's origin again | `m12-wayland-popup-order` |

## M13: Windows auto-update

Tyrel picked Windows auto-update (2026-11-13); the requirements are. Windows only: on Linux the menu item and the setting are hidden. No accounts, licensing or payments.

- **Offline first:** the check runs in the background and never blocks startup or any feature; no network means no update and no error dialog.
- **User control:** a setting with three choices (check automatically, the default; notify only; off) and Help > Check for Updates.
- **No telemetry:** the check is a plain GET of the manifest: no IDs, no usage data.
- **Signed manifest:** version, release notes URL, installer URL, size and SHA-256, signed with Ed25519. Drydock carries the public key, rejects unsigned or badly signed manifests and checks the installer's hash before running it.
- **Pluggable channel:** the manifest URL comes from a channel definition (name, URL, public key, optional extra request headers), never a hard-coded host, so a later channel can add an auth header through configuration alone.
- **Install flow:** download in the background, then ask ("Restart and update" / "Later"); unsaved changes are saved (or discarded on purpose) first; the existing installer does the install.
- **Rollback safety:** a failed or cancelled download or install leaves the running version as it was.
- **Release side:** a tool builds the installer, writes the manifest and signs it. Tyrel generates and holds the real private key; it is never in a repo and no agent reads it. Tests use a throwaway test key. Releases go to GitHub Releases once the repository has moved to GitHub (Tyrel, 2026-11-15); nothing is published anywhere until Tyrel gives the go-ahead.
- **Out of scope:** Authenticode signing (the guide says SmartScreen warns until then), delta updates, several channels in the UI, macOS and Linux updating.

| Task | What | Needs |
| --- | --- | --- |
| `m13-update-verify` | New crate `drydock-update`: manifest format and parser, Ed25519 check of the signature over the manifest's exact bytes, SHA-256 check of a downloaded file, version comparison, channel definition (name, URL, public key, extra headers) | |
| `m13-release-manifest` | Release tool: generate a key pair, and write and sign the manifest for a built installer (key read from an environment variable); `release.sh` writes the manifest and signature next to the installer; a throwaway test key for tests | `m13-update-verify` |
| `m13-update-check` | Background updater: fetch the manifest through a transport trait, verify it, compare versions, download the installer to a temporary file and verify its hash; any failure goes quietly back to idle; modes auto / notify only / off; cancelling leaves nothing behind | `m13-update-verify` |
| `m13-update-winhttp` | Windows transport over WinHTTP (system proxy and certificate store, channel headers, timeouts, size limit from the manifest); built only on Windows | `m13-update-check` |
| `m13-installer-update` | Installer: a silent update mode that starts Drydock again (not elevated) when done; the old version is removed only once the new files are in place, so a failed install leaves it working; settings untouched | |
| `m13-update-ui` | The setting and Help > Check for Updates (Windows only), the "Restart and update" / "Later" prompt, save-first guard, starting the installer and quitting; guide page (offline, no telemetry, SmartScreen warning) | `m13-update-check`, `m13-installer-update` |
| `m13-release-publish` | `publish.sh` next to `release.sh`: publishes to this repository's Gitea releases (Tyrel): the installer, INSTALL.txt and SHA256SUMS go to a per-version release, and the manifest and signature replace the ones on the channel's fixed release. Running it for real waits for Tyrel's go-ahead | `m13-release-manifest` |
| `m13-update-launch-fix` | Fixes from Tyrel's N to N+1 test: links open in the browser (Release notes, About's sponsor link), and the installer is started through the Windows shell with an elevation prompt instead of failing with error 740; a declined prompt leaves the running version alone | |

Done when: tests cover manifest parsing, signature and hash checks (good, bad and missing signatures), offline behavior and the unsaved-changes guard; and on Tyrel's Windows desktop, version N finds N+1 published on GitHub Releases, verifies it, updates and restarts into N+1 with his settings intact.

## M14: Cut lists, woodworking stock and the library client

Tyrel picked cut lists and materials lists for woodworking (2026-12-06), then all of the library client and woodworking stock (2026-12-06).

- **Parts:** every component or group instance whose definition has faces of its own, nested ones included; a definition that only holds other instances is an assembly, not a part.
- **Sizes:** the bounding box of the part's own faces in the definition's axes, scaled by the instance's (accumulated) transform, reported as length ≥ width ≥ thickness.
- **Grouping:** parts with the same name, material and size (within the model's tolerance) share one row with a quantity.
- **Stock type per material:** dropped after Tyrel's try (#59, 2026-12-15): a material is only a look and comes in any shape; whether a part is board or sheet comes from the stock item it is made from. Older files' material stock types are read and ignored.
- **Materials list:** parts made from a sheet stock item are counted per stock item (its thickness and sheet size) as total part area over sheet area, rounded up (a minimum: laying parts out on sheets is a later optimizer); every other part counts in board feet of its modeled (actual) size, by material.
- **Part look:** a part made from a stock item shows the stock item's material when it has none of its own, the same rule as the cut list.
- **Library textures:** a library material's texture is saved as a reference to the library blob (its sha256), never as a path into this computer's cache; opening the model finds it in the cache or downloads it from that library, so the file works on another computer.
- **Stock items:** a model holds stock items (a board's cross-section, or a sheet's thickness and size, with grain and a default material), added by hand or from the library. Any solid group or component can be "made from" one; the cut list names the stock and warns when a part is bigger than it.
- **Boards and panels:** the Board tool makes a board of a stock item between two points or at a typed length; the Panel tool turns a rectangle into a panel at a sheet's thickness, no bigger than the sheet. A board's fixed parameters (stock, length, rip width, planed thickness, a miter and a bevel angle per end) are edited in Entity Info and regenerate it; identical boards share a definition. No user formulas or attribute sheets. Push/Pull and similar tools turn a board freeform after a confirmation: it keeps its stock and drops its parameters.
- **Native format v10:** where an inserted definition or material came from (library id, item id, version), typed attributes on definitions, stock items, "made from" and board parameters. Models stay self-contained and open without the network.
- **Library client:** the protocol is documented in `docs/library-protocol.md`; a `drydock-library` crate (protocol types, limits, sha256 checks, an on-disk cache) tested against a fake server; an HTTP transport shared with the updater, with a Linux implementation; a library source for components on the model-source hook, plus calls for materials and stock; a list of libraries with only the official one built in; a library panel (search, categories, thumbnails, insert or apply) that works offline from the cache.
- **Updater changes (#54, Tyrel 2026-12-07):** Drydock asks before downloading an update, and runs a downloaded installer only if its code signature is valid and names Subspace Systems LLC.
- **Out of scope:** the cut-list optimizer, solid tools and joinery, adding other library servers in the UI, accounts, pricing.

| Task | What | Needs |
| --- | --- | --- |
| `m14-cutlist` | Kernel: collect parts from the model (or a selection), their sizes, names and materials, grouped into rows with quantities | |
| `m14-material-stock` | Kernel and native format: a material's stock type (board, or sheet with its size), read and written; older files load as boards | |
| `m14-materials-list` | Kernel: board feet per material and sheet counts per material and thickness, from the cut list rows and the materials' stock types | `m14-cutlist`, `m14-material-stock` |
| `m14-cutlist-ui` | Tools > Cut List: the parts table and the materials list in model units, whole model or selection only, Save as CSV; guide page | `m14-materials-list` |
| `m14-stock-field-ui` | The Stock field (board or sheet and its size) in the material editor | `m14-material-stock` |
| `m14-format-source-attr` | Kernel and native format v10: `source` records for definitions and materials, typed `attr` records on definitions | |
| `m14-copy-source-attr` | Kernel: copies of a definition or material (clipboard, paste, component import) keep its source and attributes | `m14-format-source-attr` |
| `m14-copy-stock-board` | Kernel: copies (clipboard, paste into another model, component import) keep "made from" (bringing or matching the stock item) and board parameters with their end cuts | `m14-copy-source-attr`, `m14-end-cuts` |
| `m14-stock-items` | Kernel and format: stock items in the model, "made from" on definitions; the cut list names the stock and flags oversize parts | `m14-format-source-attr` |
| `m14-board-kernel` | Kernel: board and panel parameters, geometry from them, shared definitions, regenerate on edit, turning freeform | `m14-stock-items` |
| `m14-end-cuts` | Kernel: a miter and a bevel angle per board end, in the geometry and the cut list | `m14-board-kernel` |
| `m14-board-restock` | Kernel: changing a stock item's thickness, width or sheet size updates the boards and panels made from it (`m14-board-kernel` refuses it with `StockInUse` while any exist) | `m14-board-kernel` |
| `m14-stock-ui` | Stock window (stock items in the model, added and edited by hand) and the "Made from" field in Entity Info | `m14-stock-items` |
| `m14-board-tool` | Board tool: pick a stock item, two points or a typed length | `m14-board-kernel`, `m14-stock-ui` |
| `m14-panel-tool` | Panel tool: a rectangle on a plane becomes a panel of a sheet stock item | `m14-board-kernel`, `m14-stock-ui` |
| `m14-board-entity-info` | Entity Info for boards and panels (stock, length, rip, planed thickness, end cuts); freeform confirmation | `m14-end-cuts`, `m14-board-tool` |
| `m14-net-transport` | Shared HTTP transport crate for the updater and the library, with a Linux implementation | |
| `m14-library-protocol` | `drydock-library`: protocol types, limits, client calls and sha256 checks against a fake server | `m14-net-transport` |
| `m14-library-cache` | On-disk cache for the library: blobs by hash, short-lived catalog pages, offline use | `m14-library-protocol` |
| `m14-library-source` | Library source for components, material and stock calls into the model with `source` records, the library list | `m14-library-cache`, `m14-stock-items` |
| `m14-library-panel` | Library panel: search, categories, thumbnails, insert or apply, offline from the cache | `m14-library-source` |
| `m14-library-thumbnails` | Library panel: thumbnails on the result rows, blobs from the cache decoded off the UI thread | `m14-library-panel` |
| `m14-update-publisher-check` | Updater (#54): before an installer counts as ready, Windows must find a valid Authenticode signature whose signer is Subspace Systems LLC (the expected signer comes from the channel definition); otherwise the file is deleted and the update fails with a clear message | |
| `m14-update-ask-first` | Updater (#54): never download without asking. Checks only notify ("Drydock X.Y.Z is available", Release notes, Download and update, Later); Download and update downloads with progress and Cancel, verifies, asks about unsaved changes, then runs the installer; the setting becomes Check automatically / Off (old "notify" settings load as Check automatically); guide page | `m14-update-publisher-check` |
| `m14-dialog-fit-scroll` | Sign-off fix: a dialog whose content has its own scroll area (Cut List) no longer shrinks to its headers; it fits its content up to the screen | |
| `m14-cutlist-stock-columns` | Sign-off fix: Cut List table and CSV show each row's stock item, its end cuts, and a warning on parts bigger than their stock | `m14-dialog-fit-scroll` |
| `m14-library-test-server` | Sign-off fix: a local test library (example server with sample components, materials and stock) and a setting that points Drydock at it, so the library panel can be tried without the official server | |
| `m14-stock-form-units` | Sign-off fix: new stock items start at round sizes in the model's units (3/4 x 3-1/2 in for inch models) instead of metric sizes shown rounded | |
| `m14-status-bar-overlap` | Sign-off fix: the tool hint on the right of the status bar no longer draws over long messages on the left | |
| `m14-library-insert-unwrap` | Sign-off fix: inserting a library component places the item's own definition (not a new component wrapped around it), and inserting the same item again reuses that definition, so the cut list counts it in one row | |
| `m14-library-thumb-repaint` | Sign-off fix: library thumbnails appear as soon as they are decoded, without the mouse moving over the window | |
| `m14-cutlist-width` | Sign-off fix: the Cut List window shows every column (the Ends text was cut off at its right edge) | |
| `m14-library-thumb-request` | Sign-off fix: the Library window asks for its thumbnails on the first frame that shows the rows, so they load without any input (they only started after the window had drawn 8 frames) | |
| `m14-cursor-unstick` | Try-it fix (#59): over the panels and dialogs the pointer goes back to the arrow; the cursor-set code no longer carries one frame's cursor into the next (a text or resize cursor stayed after leaving its widget) | |
| `m14-library-http-test` | Try-it fix (#59): a test library named by `DRYDOCK_LIBRARY_URL` may be plain `http://` on Windows too (it said "invalid https URL"), for any host; the official library stays https only | |
| `m14-board-axis-inference` | Try-it fix (#59): the Board tool infers from its own start point like the Line tool (on-axis snapping, arrow-key axis locks, Shift lock), and the options offer Flat or On edge | |
| `m14-part-stock-material` | Try-it fix (#59): a part made from a stock item shows that item's material in the viewport when it has none of its own (boards of Oak 1x4 drew in the default material) | |
| `m14-material-no-stock-type` | Try-it fix (#59): materials lose their Board/Sheet type; the materials list counts sheets per sheet stock item and everything else in board feet by material; the material editor's Stock field goes; older files' types are read and ignored | |
| `m14-library-texture-ref` | Try-it fix (#59), kernel and native format v11: a material's texture can be a library blob reference (sha256, with the material's source) instead of a file path; library materials are saved that way | `m14-material-no-stock-type` |
| `m14-library-texture-fetch` | Try-it fix (#59): opening or pasting a model with library texture references takes each texture from the cache or downloads it from its library (hash checked, off the UI thread), showing the color until it arrives and a note when the library can't be reached | `m14-library-texture-ref` |
| `m14-library-protocol-doc` | Doc (#61): `docs/library-protocol.md` says stock attributes (width only for lumber, grain required, `region` attribute an error), blob 404 may come from the redirect target, and the informative server behavior (error body, 400 cases, page size, empty categories, empty equals absent) | |
| `m14-ci-deny-install` | CI fix (run 49801662276): the `advisories` job's cargo-deny step no longer fails when the cached binary is already in `~/.cargo/bin` (probe the binary itself, install the toolchain first, reinstall with `--force`) | |
| `m14-texture-untinted` | Sign-off fix: a face whose material's texture has loaded shows the texture's own colors (the library Walnut drew nearly black: color times texture); the color shows only while there is no texture | |
| `m14-library-stock-material` | Try-it fix (#59): adding a library stock item also brings its `default_material` (fetched from the same library, with its source) into the model and makes it the stock item's material, so boards and panels drawn from it show it | |
| `m14-library-component-textures` | Try-it fix (#59): textures inside a library component's model are saved as library blob references (hash, no cache path), like library materials' textures, so an inserted component's look survives sending the file to another computer | |
| `m14-library-sample-assets` | Try-it fix (#59): the test library's sample items get real looks: seamless, high-resolution wood textures of our own (walnut, pine, birch ply) at true scale, materials painted on the legs and hinge, and a default material on each stock item | `m14-library-stock-material`, `m14-library-component-textures` |
| `m14-library-sample-thumbnails` | Try-it fix (#59): the test library's thumbnails are pictures of the item (a shaded view of each component in its materials, a swatch of each material, the board or sheet for stock) instead of checkered color squares | `m14-library-sample-assets` |
| `m14-library-panel-layout` | Try-it fix (#59): the Library window is laid out so it reads at a glance: titled Categories and results panes, a results header (category and count), larger thumbnails, a details pane for the selected item with its actions | |
| `m14-library-multi-add` | Try-it fix (#59): select several library items (Ctrl/Shift-click, Select all) or a whole category and add them to the model in one step: components into the model's components without placing, materials, stock items | `m14-library-panel-layout` |
| `m14-sweep-mitre-volume` | CI fix (run 50082705863), kernel: a centred profile swept along a bent open path (sharp turns up to 120°) makes a closed solid of area times path length; a rare case left open edges or the wrong volume (`sweep_face_props::a_centred_profile_sweeps_area_times_length`) | |
| `m14-library-panel-component-textures` | Sign-off fix: the Library window's Insert and "Add N to Model" mark a component's textures as library blob references (only `import_library_component` did, and the window never calls it), so inserted legs keep their Walnut on another computer | |
| `m14-library-material-reuse` | Sign-off fix, kernel: library materials that are the same look (same library texture blob, color, size, name) become one model material, so two Walnut legs and library Walnut are one "Walnut" in the materials list, not "Walnut" and "Walnut 2" | |
| `m14-library-url` | Official library URL is `https://drydock-library.subspacesystems.com` (#62); a test pins the constant | |

Done when: tests cover nested and scaled instances, assemblies, grouping, board feet and sheet counts; and in the real window a small cabinet of boards and plywood panels shows the right parts, quantities, board feet and sheet count, and saves a CSV that opens in a spreadsheet. Then, in the real window: boards drawn with the Board tool (one with a mitered end) and a panel drawn with the Panel tool show in the cut list under their stock, editing a board's length in Entity Info regenerates it, a freeform board keeps its stock, a "made from" part bigger than its stock is flagged, the file round-trips, and the library panel searches, browses and inserts a component, a material and a stock item from a local test server, and still lists cached items offline. Checking against the official server waits until it is deployed. For #54: tests cover that no check downloads anything without the user's click and that an unsigned or wrongly signed installer is refused and deleted; and on Tyrel's Windows desktop, version N says N+1 is available without downloading it, and Download and update installs it.

After Tyrel's first try (#59), also in the real window: the pointer is the arrow over the side panels after leaving a text field or a panel edge; a board drawn from a start point snaps to the red, green and blue axes and an arrow key locks one; boards and panels of an Oak or Birch ply stock item show that material; the material editor has no Board/Sheet choice and the cabinet's materials list still reads Oak 1.71 board feet and Birch ply 1 sheet; the test library works over `http://`; and a model with a library material, saved, opened from another folder with an empty library cache, shows the texture once the library answers. Tyrel checks the Windows `http://` library on his desktop.

After Tyrel's second try (#59), also in the real window, against the test library: thumbnails are pictures of the items (no checker pattern); Library window shows labeled Categories and results panes and a details pane; several items and a whole category add in one step; library stock brings its material and boards drawn from it show it; inserted legs and hinge show their materials, and still do after saving and opening from another folder with an empty cache; library Walnut on a panel looks like wood at a believable scale (no visible pixels at normal viewing distance).

## M15: macOS build, CI and Mac conventions

From #55 (Tyrel, 2026-12-07): phases 1 and 2. Nobody on the project has a Mac, so everything is built and tested on GitHub's macOS runners; Apple's SDK is never used on Linux (its license allows it only on Apple hardware).

- **Builds:** `aarch64-apple-darwin` and `x86_64-apple-darwin`, both on a GitHub Apple-silicon runner. Tests run natively on arm64.
- **Platform code:** every `cfg` block for Linux and Windows gets a macOS branch (the per-OS `winit` dependency, picker, portal, desktop entry, updater, update UI, the vendored winit's transient parent). The X11 real-window tests skip on macOS; the `egui_kittest` tests run.
- **Rendering:** the job finds out whether the runner gives wgpu a Metal adapter. Tests that need one skip on macOS only when there is none, each saying why.
- **Updates:** no Mac installer yet, so the Mac build behaves like the Linux one for updates until M18.
- **Screenshots:** the job uploads PNGs of the main window and the main dialogs as an artifact.
- **Mac conventions:** shortcuts use ⌘ through egui's `command` modifier and menus show ⌘; an app menu with About Drydock, Settings and Quit (⌘Q); settings and recent files under `~/Library/Application Support/Drydock`; the guide opens in the default browser.
- **Minutes:** the macOS job runs on pushes to main and by hand, not on every pull request (macOS minutes cost 10× on a private repo).
- **Later (M18):** the `.app` bundle with `Info.plist` and `.icns`, universal binary, `.dmg`, Developer ID signing, notarization and stapling, and Mac updates. Planned once Tyrel has the Apple Developer ID; nothing before that.

| Task | What | Needs |
| --- | --- | --- |
| `m15-mac-compile` | macOS branches for every platform `cfg` block and the per-OS `winit` dependency, so `drydock` compiles and its tests pass on macOS; X11-only tests skip there | |
| `m15-mac-ci` | GitHub Actions macOS job: build both targets, run the workspace tests on arm64, report the wgpu adapter, skip GPU-only tests (with reasons) when there is no Metal adapter | `m15-mac-compile` |
| `m15-mac-screenshots` | The macOS job saves PNGs of the main window and the main dialogs and uploads them as an artifact | `m15-mac-ci` |
| `m15-mac-paths` | Config, recent files and caches under `~/Library/Application Support/Drydock` (and `~/Library/Caches/Drydock`) on macOS, through the existing paths helper | `m15-mac-compile` |
| `m15-winpaths-tidy` | Fold `winpaths_impl.rs` back into `winpaths.rs` and drop the `#[path]` attribute; no behaviour change | `m15-mac-paths` |
| `m15-mac-shortcuts` | ⌘ instead of Ctrl on macOS through egui's `command` modifier wherever Ctrl is hard-coded; menus and tooltips show ⌘ | `m15-mac-compile` |
| `m15-mac-app-menu` | The macOS app menu: About Drydock, Settings, Hide, Quit (⌘Q), each doing the same as the in-window menu item | `m15-mac-shortcuts` |
| `m15-mac-ci-test-fix` | Make the macOS job's failing test targets pass: menu harnesses pinned to Linux, Linux-only XDG tests gated, BSD/bash 3.2-safe packaging and ci-test scripts | `m15-mac-app-menu` |
| `m15-shortcut-glyphs` | ⌘ ⇧ ⌥ come with `look::font_definitions()` so screenshots and every font path render them, not `?`; a test draws each symbol | `m15-mac-shortcuts` |
| `m15-symbol-font` | Rebuild `ShortcutSymbols.ttf` from a committed generator so ⌘ ⇧ ⌥ draw as real symbols inside the text line (the glyph outlines were encoded wrongly and scattered dots up and away); outline and raster tests; the screenshot harness writes Mac shortcuts on every OS | `m15-shortcut-glyphs` |
| `m15-library-open-api` | #65: one action that opens the Library window on a given section (components, materials, stock); the Window menu item uses it | |
| `m15-library-toolbar` | #65: a Library button on the default toolbar | `m15-library-open-api` |
| `m15-library-panel-buttons` | #65: a prominent "Browse the Library" button in the Materials and Components windows that opens the Library on the matching section | `m15-library-open-api` |
| `m15-library-empty-states` | #65: an empty Components or Materials list points to the Library, with a button that opens it on the matching section | `m15-library-panel-buttons` |
| `m15-library-menu` | #65: File > Library... and a shortcut (Ctrl+Shift+L, ⌘⇧L on macOS) shown on both Library menu items | `m15-library-open-api` |
| `m15-library-hint` | #65: a one-time, dismissible hint that the Library exists, with a button that opens it; remembered in the config folder | `m15-library-toolbar` |

Done when: the macOS job is green on main for both targets, with any GPU-only skips listed and explained; the screenshots artifact shows the main window and the main dialogs with ⌘ shortcuts, and Tyrel says they look right; tests cover the macOS paths and the ⌘ mapping; and in the real window on Linux, Ctrl shortcuts and the menus still work as before.

## M16: Linux packages (deb and rpm)

From #64 (Tyrel, 2026-12-20): installable `.deb` (Ubuntu 24.04 LTS and newer, current Debian) and `.rpm` (Fedora current and previous, openSUSE equivalent). Updates come from the package manager; the in-app updater stays Windows-only. Flatpak, Snap, AppImage and a hosted apt/dnf repository are not included.

- **Contents:** `/usr/bin/drydock`, `drydock.desktop` and hicolor icons (48, 128, 256) under `/usr/share`, the user guide and licence files under `/usr/share/doc/drydock`, dependencies derived from the binary.
- **Build:** our own packaging scripts under `app/packaging/linux/` (no new Rust crates), run from one release job on a clean 24.04 runner; install tests in distro containers.
- **App behaviour:** a packaged install does not write a per-user desktop entry; Help > User Guide finds the guide under `/usr/share/doc/drydock/guide`.

| Task | What | Needs |
| --- | --- | --- |
| `m16-linux-layout` | `app/packaging/linux/stage.sh`: lays the file tree (binary, desktop entry, icons, guide, licences) into a given root; test checks the tree and that the desktop file matches `desktop_entry` | |
| `m16-packaged-guide` | Help > User Guide also looks under `../share/doc/drydock/guide` relative to the binary (so `/usr/bin` finds `/usr/share/doc`); test | |
| `m16-skip-user-entry` | The per-user desktop-entry install is skipped when the program runs from a system prefix (`/usr`, `/opt`) where a package owns the entry; test | |
| `m16-deb` | `build-deb.sh`: control file, `dpkg-shlibdeps`-derived Depends, `dpkg-deb --root-owner-group`; lintian-clean-ish; test builds and inspects it | `m16-linux-layout` |
| `m16-rpm` | `drydock.spec` and `build-rpm.sh` (rpmbuild from the staged tree, auto-dependencies); test builds and inspects it | `m16-linux-layout` |
| `m16-rpm-ci-fix` | Fix `cargo test -p drydock --test linux_rpm` failing in GitHub CI on main (run 50970385515, brought in by merge of `m16-rpm`); test runs where `rpm`/`rpmbuild` exist | `m16-rpm` |
| `m16-rpm-home-clean` | `build-rpm.sh` runs rpmbuild with a private HOME and XDG dirs so the caller's `$HOME` stays empty (CI failure in `linux_rpm`) | `m16-rpm` |
| `m16-rpm-ci-fix2` | Regression test that rpmbuild never sees the caller's HOME (stand-in rpmbuild); fix itself came with `m16-rpm-home-clean` | `m16-rpm-home-clean` |
| `m16-pkg-ci` | Release workflow job builds both packages on a clean 24.04 runner, uploads them with SHA256SUMS; a CI job installs, runs `drydock --version` and removes each in ubuntu:24.04, debian, fedora containers | `m16-deb`, `m16-rpm` |
| `m16-pkg-docs` | `docs/releasing.md`, `app/packaging/INSTALL.md` and the guide's install page cover the packages and Linux updates | `m16-pkg-ci` |

Done when: both packages build in CI, install and uninstall cleanly in Ubuntu 24.04, Debian, and Fedora containers, and the program starts from the installed path; the installed menu entry, icon and Help > User Guide work in the real window on Linux; docs describe install and updates.

## M17: Tech debt

No new features: behaviour, file format and UI stay as they are. A refactor task adds tests for the behaviour it moves before moving it, and every existing test stays green. A speed task records timings before and after.

| Task | What | Needs |
| --- | --- | --- |
| `m17-dead-code` | Remove stale `#[allow(dead_code)]` attributes, the code they hid if unused, and public wrappers with no caller | |
| `m17-dedup-app` | One copy each of the helpers repeated in the app crate (D-Bus call output, info-window name fields) | |
| `m17-dedup-kernel` | One copy each of the helpers repeated in the kernel (loop reversal, matrix and entity checks, face copy) | |
| `m17-coverage-report` | A script and CI job that report line coverage per file (`cargo llvm-cov`), so tests go where coverage is lowest | |
| `m17-coverage-fix` | The coverage job writes its report even when a window test's program was killed while saving its profile (its first run ended with no report) | `m17-coverage-report` |
| `m17-coverage-disk` | The coverage job fits on a GitHub runner: less build output, more free space (its second run filled the disk) | `m17-coverage-fix` |
| `m17-bench` | Repeatable timings on large generated models: inference, drawing into dense geometry, scene re-upload | |
| `m17-split-editor-transform` | Move the move, rotate, scale, tape, push and offset code out of `editor.rs` into modules | `m17-dead-code` |
| `m17-split-editor-content` | Move components, materials, texture and tag code out of `editor.rs` | `m17-split-editor-transform` |
| `m17-split-editor-import` | Move stock, library, clipboard and import code out of `editor.rs` | `m17-split-editor-content` |
| `m17-split-app-files` | Move loading, saving and file handling out of `app.rs` into the library crate, with tests | `m17-dead-code`, `m17-dedup-app` |
| `m17-split-app-windows` | Move the library, print setup and cut list window code out of `app.rs` | `m17-split-app-files` |
| `m17-split-app-panels` | Move the toolbar, panel and status bar code out of `app.rs` | `m17-split-app-windows` |
| `m17-split-app-overlays` | Move the viewport and overlay painting out of `app.rs` | `m17-split-app-panels` |
| `m17-split-format` | Break the native-file reader's line handling into one function per record type | |
| `m17-split-render` | Split the renderer into modules (setup, upload, drawing, shadows, headless) | |
| `m17-split-menubar` | Move the menu bar and pop-up state out of `chrome.rs` | `m17-dead-code` |
| `m17-infer-speed` | Faster inference on large models | `m17-bench` |
| `m17-hover-camera` | Hover without repeated work: the camera matrices worked out once per pointer move, not once per point | `m17-infer-speed`, `m17-split-editor-import` |
| `m17-hover-face` | Face hover (push/pull, offset, shapes, rotate, 3D text) from inference's cached copy | `m17-hover-camera` |
| `m17-sticky-speed` | Faster drawing into dense geometry | `m17-bench` |
| `m17-cutlist-cache` | The cut list is recomputed only when its inputs change | |
| `m17-textpreview-cache` | The 3D text preview is recomputed only when its inputs change | |
| `m17-readme` | Bring the README up to date (#69): install per package, the library, cut lists and stock; a test that fails when it falls behind the guide's pages or the release's files | |
| `m17-test-packaging` | Faster package tests (#72): the deb and rpm tests package a small stand-in program without compression instead of the full debug build | |
| `m17-test-nextest` | The tests also pass under cargo-nextest (#72): each test in its own process, window tests one at a time | `m17-test-packaging` |
| `m17-test-corpus-split` | The slowest test (#72), the corpus silhouette comparison, split into one test per model so they run side by side; nextest lists the slow tests at the end of a run | `m17-test-nextest` |
| `m17-test-merge-kernel` | The kernel's 129 test programs become one (#72), so they link once; a test fails when a test file is left out | `m17-test-nextest` |
| `m17-test-merge-app` | The app's test programs become one (#72), except window tests and tests that need their own process; the macOS test script follows | `m17-test-merge-kernel` |

Done when: every row has merged; no source file in our own crates (vendored code aside) is over 2,500 lines, except where a later planning round records why; coverage is reported before and after and is higher after; the timings show what got faster; and in the real window, drawing, push/pull, move, open, save and the menus work as before.

## M18: Mac release (packaging, signing and updates)

Phase 3 of #55, resumed 2026-12-27: the Apple enrollment and the six `release` environment secrets (`MACOS_CERT_P12`, `MACOS_CERT_PASSWORD`, `APPLE_API_KEY_P8`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER_ID`, `APPLE_TEAM_ID`) are in place. Phases 1 and 2 (build, CI, screenshots, ⌘ shortcuts, app menu, Mac data paths) shipped in M15 and are only rechecked here.

- **Signing:** only the Release workflow can use the secrets (tags `v*`, after a maintainer's approval), so signing and notarization are first proved on a tagged draft release. A Mac failure must not hold back the Windows and Linux files.
- **File association:** macOS reads the file type from the bundle and sends the program an open event instead of a command-line argument. winit 0.30 does not pass that event on, so our vendored copy gets a small patch. As on Windows, only `.drydock` is registered.
- **Updates:** the Mac gets its own signed manifest, so installed Windows copies are unaffected. Before replacing the bundle, the updater checks the Ed25519 signature and that the new app is signed by the same Apple team.

| Task | What | Needs |
| --- | --- | --- |
| `m18-mac-bundle` | `app/packaging/macos/bundle.sh`: lays out `Drydock.app` (`Info.plist`, binary, user guide and licence files under `Contents/Resources`); test checks the tree and the plist | |
| `m18-mac-icns` | `.icns` made from the existing icon artwork and placed in the bundle; test | `m18-mac-bundle` |
| `m18-mac-guide` | Help > User Guide finds the guide under `Contents/Resources` when run from the bundle; test | `m18-mac-bundle` |
| `m18-mac-dmg` | Script that joins the arm64 and x86_64 binaries with `lipo` and puts the bundle and an Applications link in a `.dmg`; test | `m18-mac-bundle` |
| `m18-mac-open-files` | Files macOS asks the running program to open (double-click, Open With, dropped on the Dock icon) open like File > Open, at start and while running, with the unsaved-changes question; test | |
| `m18-mac-file-type` | `Info.plist` declares the Drydock model type (`.drydock`), with the program as its default app and a document icon; test | `m18-mac-icns` |
| `m18-mac-ci-dmg` | The macOS job builds the universal `.dmg`, mounts it, runs `drydock --version` from it and uploads it as an artifact | `m18-mac-icns`, `m18-mac-guide`, `m18-mac-dmg` |
| `m18-mac-ci-open` | The macOS job opens a `.drydock` file through the system with the built app, once with it closed and once with it running, and checks that each file was opened | `m18-mac-open-files`, `m18-mac-file-type`, `m18-mac-ci-dmg` |
| `m18-mac-sign` | Release workflow Mac job signs the bundle and `.dmg` with the Developer ID certificate (hardened runtime, timestamp) and verifies the signature | `m18-mac-ci-dmg` |
| `m18-mac-notarize` | The same job notarizes and staples, checks with Gatekeeper's assessment, and adds the `.dmg` to the draft release and `SHA256SUMS` | `m18-mac-sign` |
| `m18-mac-update-manifest` | The release tool and `sign-github-release.sh` sign and publish a Mac update manifest for the `.dmg` | `m18-mac-notarize` |
| `m18-mac-update-install` | The update crate checks a downloaded `.dmg` (hash, signature, same Apple team) and replaces `Drydock.app`, leaving the old one in place on any failure | |
| `m18-mac-update` | The updater downloads the new `.dmg` and installs it; the window says what to do when it cannot (run from the `.dmg`, no write access) and restarts; the Release workflow's Mac build gets its update settings | `m18-mac-update-manifest`, `m18-mac-update-install` |
| `m18-mac-ci-open-fix` | The macOS job's open step passes on a real runner: macOS finds the built app for a `.drydock` file, and a failure says what the system knows about the app and the type | `m18-mac-ci-open` |
| `m18-mac-ci-one-job` | One Mac job for the tests, the `.dmg` and the screenshots; a failure in one part does not hide the others (#81) | `m18-mac-ci-open-fix` |
| `m18-mac-ci-schedule` | The macOS workflow runs on pushes that change the Mac packaging; a Linux workflow starts it about every 6 hours and re-runs a run that got no runner (#81) | `m18-mac-ci-one-job` |
| `m18-mac-docs` | `docs/releasing.md`, `app/packaging/INSTALL.md`, the guide's install page and the README cover the Mac installer, opening files from Finder and updates | `m18-mac-update`, `m18-mac-ci-open` |
| `m18-mac-release-rerun` | Release workflow: a separate Linux job adds the `.dmg`, its `SHA256SUMS` line and the macOS release note to the draft, so re-running a failed `mac` job finishes the release; drafts only, safe to repeat; `docs/releasing.md` says what to do when `mac` got no runner | `m18-mac-docs` |
| `m18-mac-release-nodmg` | `sign-github-release.sh` stops with a clear message when the draft has no `.dmg`, unless told to publish without the Mac | `m18-mac-release-rerun` |

Done when: the release workflow publishes a signed, notarized, stapled, universal `.dmg`; on a Mac it opens without a Gatekeeper warning, the program starts from Applications with its icon, double-clicking a `.drydock` file opens it (with Drydock closed or already running), ⌘ shortcuts, the app menu and Help > User Guide work, settings are under `~/Library`, and an installed version updates to the next; the macOS job and screenshots are green on main; docs describe install, updates and releasing. On a tagged draft made without the `.dmg` (cancel `mac` by hand if it gets a runner), "Re-run failed jobs" adds it.

## M19: Mac menu bar and trim profiles

A small milestone. On macOS the menus move to the menu bar at the top of the screen; Linux and Windows stay as they are. Library stock may carry an optional `profile` cross-section (trim mouldings), which the Board tool extrudes in place of a box.

| Task | What | Needs |
| --- | --- | --- |
| `m19-menu-model` | The menus described as data (items, shortcuts, enabled and checked state) that the in-window menu bar is drawn from; nothing changes for the user; tests | |
| `m19-mac-menu-bar` | On macOS all the menus are native, built from that data, and the in-window menu bar is hidden; guide and README | `m19-menu-model` |
| `m19-mac-menu-ampersand` | `&` in recent file names and other menu text shows in the Mac menu bar | `m19-mac-menu-bar` |
| `m19-profile-stock` | Stock items keep an optional profile: checks, native file, form editing; `docs/format.md` | |
| `m19-profile-board` | Boards of profiled stock extrude the outline, including end cuts | `m19-profile-stock` |
| `m19-profile-library` | The library client reads `profile`; protocol doc, guide and README | `m19-profile-board` |

Done when: every row has merged; on a Mac every menu and submenu is in the screen's menu bar, works, and shows its shortcuts and ticks, with none left in the window; Linux and Windows menus are unchanged; a profiled trim item from a library draws boards with that cross-section, mitred ends included, which survive save and reopen.

## M20: Cut-list optimizer

Lay the Cut List's parts out on the lumber lengths and sheets of their stock items, to show what to buy and how to cut it.

- **Boards:** parts are crosscut from the stock item's lengths, keeping the total length bought small. No ripping of several parts from one board's width.
- **Sheets:** parts are placed with straight edge-to-edge (guillotine) cuts, and turned only when the grain allows it.
- **Allowances:** saw kerf between parts and an optional trim off each edge, kept in the app's settings.
- **Not placed:** parts with no stock item, or too big for it, are listed with the reason.
- **Out of scope:** offcuts already on hand, prices, unfolding or nesting of irregular outlines (see ADR-005).

| Task | What | Needs |
| --- | --- | --- |
| `m20-cutplan-kernel` | Kernel: the layout of cut list rows on board lengths and sheets; property tests | |
| `m20-cutplan-ui` | Cut layout window: kerf and trim, a diagram of each board and sheet, totals, waste and unplaced parts; guide and README | `m20-cutplan-kernel` |
| `m20-cutplan-export` | Save the layout as a printable file; guide and README | `m20-cutplan-ui` |
| `m20-dialog-fit-tall` | A dialog with more content than the screen is tall (a long Cut List, a big Cut layout) opens at full height, scrolls, and stays on the screen | |
| `m20-cutplan-print-fit` | The saved cut layout's diagrams fit the printable width of a US Letter page | `m20-cutplan-export` |
| `m20-cutplan-lengths` | Kernel: the cut layout prefers boards of 12 ft or less, then 14 and 16 ft, and buys longer ones only for parts that need them | `m20-cutplan-kernel` |
| `m20-cutplan-labels` | Narrow boards are drawn tall enough to show their part names, on screen and in the saved page; window titles use title capitalization (Cut Layout) | `m20-cutplan-export` |
| `m20-cutlayout-on-top` | The Cut Layout window opens above the Cut List, and `Cut layout...` raises it when already open | `m20-cutplan-ui` |

Done when: every row has merged; in the real window a model with boards and plywood panels gives a layout whose parts all appear once, respect kerf and grain and need no more stock than a hand layout of the same example, and the saved file prints the same diagrams.

## M21: Signed library items

The official library signs each version's manifest with Ed25519. Drydock checks that signature before it installs anything, so a component, material or stock item can't be changed on the server or on the way. The manifest holds the hash of every file, so a good signature covers the files too.

- **Official library:** a version with a missing or wrong signature is refused, with the reason shown. Searching, thumbnails and descriptions work without signatures.
- **Keys:** the public keys are built into the app and found by key id, so a new key can ship before the library switches to it.
- **What is checked:** the exact bytes of `GET /v1/items/{id}/versions/{n}`, before they are parsed; never the copy inside `GET /v1/items/{id}`.
- **Cache:** the exact bytes and their signature are stored together and checked again on every read. Manifests cached by older versions of Drydock are not trusted; they are fetched again.
- **Other libraries:** may be unsigned, the `DRYDOCK_LIBRARY_URL` test library included.

| Task | What | Needs |
| --- | --- | --- |
| `m21-library-signature` | Library crate: key ids, the signature answer and its check, a client call that returns only a verified version, a fake server that signs; `docs/library-protocol.md` | |
| `m21-library-signed-cache` | The cached client takes a list of trusted keys; with keys it stores and re-checks signed bytes and ignores unsigned cached manifests; without keys nothing changes | `m21-library-signature` |
| `m21-library-official-key` | The official public key is built in and used for the official library; clear messages in the Library window; guide and README. Only once the official library has signed its published versions | `m21-library-signed-cache` |
| `m21-stock-batch-material` | Fix (#95): stock added several at once from the Library gets its default material, as one added alone does; adding again gives a material to an item that has none | |

Done when: every row has merged; every published version in the official library has a signature that checks out against the built-in key; in the real window a component, a material and a stock item install from the official library, also offline once fetched; an unsigned or altered version is refused with a clear message; the test library still works unsigned.

## M22: Resize stock with the Scale tool

Planned as M21 at first, so its task names keep the `m21-` prefix.

On a board the Scale tool offers only its length, on a panel its length and width. Dragging sets the stored size (so Entity Info and the cut list agree), snaps to model geometry, and a typed value adds to or takes from the size in the direction of the drag (1.5 with a longer drag adds 1.5" in inches). Several boards or panels whose ends line up are resized together from those ends, each by the same distance. In any other selection Scale stretches the box as before, and the stored lengths of the boards in it follow.

| Task | What | After |
|---|---|---|
| `m21-stock-resize-kernel` | Kernel: resize a board's length or a panel's length or width from either end, the other end staying put, end cuts kept, stored size updated; property tests | |
| `m21-stock-ends-kernel` | Kernel: which ends of several boards and panels line up (parallel, in one plane across the length, long points for cut ends), and moving those ends together by one distance in one undo step; property tests | `m21-stock-resize-kernel` |
| `m21-stock-scale-tool` | Scale tool on one stock part: length (and width) grips only, snapping, typed amounts; guide and README | `m21-stock-ends-kernel` |
| `m21-stock-scale-many` | Scale tool on several stock parts: a grip on each side where all their ends line up, snapping and typed amounts as for one part; guide | `m21-stock-ends-kernel`, `m21-stock-scale-tool` |
| `m21-stock-scale-box` | Box scaling (ends that don't line up, or other things selected too) puts the change along a board's length, or a panel's length and width, into the stored size; property tests; guide | `m21-stock-scale-many` |
| `m21-stock-scale-stale` | Parts already scaled by hand show their real size in Entity Info, and editing it gives that size; scaling inside a board and Flip inside it ask before making it freeform | `m21-stock-scale-box`, `m21-stock-scale-many` |
| `m21-stock-scale-swap` | Boards or panels that swap sizes in one box scale (two typed factors) each keep their own definition, name and paint | `m21-stock-scale-box` |
| `m22-stock-library-button` | The Stock window has a "Browse the Library..." button, like Materials and Components, that opens the Library on its Stock tab (#97); guide | |
| `m22-menu-split` | A new Make menu (before Help) takes Stock, Cut List, Print Setup, Fit Check and Grow/Shrink by Clearance from Tools; Tools drops its Library entry (File keeps it) and lists only what is used in the 3D view (#98); the macOS menu bar, guide and README follow | |
| `m22-new-defaults` | A first start shows Entity Info (collapsed), Materials, Components and Tags; new models have shadows on; saved panel layouts and existing files keep their own settings (#99); guide and README | |
| `m22-tag-icons` | Tags panel: icon buttons for Add (the Materials "new" icon), No tag, and each tag's Assign and Delete (#100); tooltips say what each does; guide | |
| `m22-readme-model` | A richer example model for the README screenshots, showing off stock boards and the cut list, components, materials, tags, 3D text and shadows (#102) | |
| `m22-library-instance-material` | A library component whose file paints its one root instance arrives with that material on every inserted instance, reinserts included (#101); protocol doc, guide | |

**Done when:** all rows are merged, and in the real window a board, a panel and several boards with aligned ends are resized by dragging to a line and by typing, and boards with unaligned ends are box-scaled, with Entity Info and the cut list showing the new sizes each time; the Stock window's "Browse the Library..." button opens the Library on Stock; every item moved to the Make menu works from there; a first start shows the four panels, Entity Info collapsed, and a new model has shadows on; the Tags panel's four buttons are icons with tooltips and each works; a library component with a default finish arrives with it, also on a second insert, and one click of the paint bucket changes it; the README screenshots are retaken in light mode from the new example model, on the build with all rows merged (#102).

## M23: Snapping

Planned as M22 at first, so its task names keep the `m22-` prefix.

Inference while drawing and moving. An axis or locked direction meets edges and faces within the normal snap radius; crossing edges snap, also into components; hovering an edge offers parallel and perpendicular to it; hovering a point offers the axes from it; Shift holds the current direction while a second snap sets the length.

| Task | What | After |
|---|---|---|
| `m22-snap-axis-edge` | Kernel: where an inference axis from the anchor crosses an edge (loose or in a component) is a snap with the normal radius, ahead of plain on-edge; property tests | |
| `m22-snap-intersection` | Kernel: intersection snap where two edges cross, including a loose edge and one inside a component; label; property tests | `m22-snap-axis-edge` |
| `m22-snap-lock-meets` | Kernel: a locked direction meets edges and faces as well as points; property tests | `m22-snap-axis-edge` |
| `m22-snap-move-lock` | Move: Shift and the arrow keys lock a direction as they do in Line | `m22-snap-lock-meets` |
| `m22-snap-parallel-kernel` | Kernel: parallel and perpendicular to a given reference edge, lockable and combined with other snaps; property tests | `m22-snap-lock-meets` |
| `m22-snap-from-point-kernel` | Kernel: the axes through a given reference point, lockable and combined with other snaps; property tests | `m22-snap-lock-meets` |
| `m22-snap-hover-tools` | Line and Move: hovering an edge makes it the reference for parallel and perpendicular; hint, guide line, Shift lock | `m22-snap-parallel-kernel`, `m22-snap-move-lock` |
| `m22-snap-hover-point` | Line and Move: hovering a point offers the axes from it; hint, guide line, Shift lock; guide and README for all of M23 | `m22-snap-from-point-kernel`, `m22-snap-hover-tools` |
| `m23-snap-from-point-tie` | CI fix (run 53264450732), kernel: where two axes through the reference point look the same on screen, the first one is the answer; the property test `the_axes_are_found` allows for it and a fixed case covers it | |
| `m23-clearance-freeform` | Grow/Shrink by Clearance on a board or panel asks to make it freeform, as the other shape tools do, so its stored size never disagrees with its shape | |
| `m23-volume-stretch` | Entity Info's Volume includes an instance's stretch | |
| `m23-open-component-axes` | Inside an open component, the axis hints, the arrow and Shift locks and From Point follow the axes drawn there, which turn with the component | |
| `m23-extrude-snap` | Extrude stops level with the edge, point or face the hint names, measured along the push; nothing is named that isn't used (#104) | |
| `m23-extrude-meet-face` | Kernel: an extrude that ends exactly on a facing surface joins it when they share edges or corners too (a door header pulled from one jamb to the other, a whole jamb pulled across); property tests (#104) | |
| `m23-extrude-open-side` | Kernel: an extrude pushed in beside a face's edge opens that side (a notch at the top of a wall, a full-height doorway cut through it); property tests (#104) | `m23-extrude-meet-face` |
| `m23-erase-joins-faces` | Kernel: erasing an edge between two coplanar faces joins them, also with another face on that edge or with one of them facing backwards (#104) | `m23-extrude-meet-face` |
| `m23-extrude-paint` | Kernel: the new faces of an extrude get the pushed face's materials and texture placement, front and back (#104) | `m23-extrude-open-side` |
| `m23-inside-corner-edges` | Edges at inside corners are drawn as clearly as those at outside corners (#104) | |
| `m23-selection-fill` | The selection's fill stays on the selected faces when they are seen edge-on or reach behind the camera (#104) | |
| `m23-pan-depth` | Pan follows the surface under the cursor, so it never stops working after zooming in over empty space (#104) | |
| `m23-from-point-dashed` | The From Point guide line is dashed (#104) | `m23-selection-fill` |
| `m23-axes-remembered` | View > Axes is remembered between runs (#104) | |

**Done when:** all rows are merged, and in the real window each of the five behaviours is used to place a line or move an object, including a line parallel to another that ends on a third. The fixes from #104 are also checked there, in a model of a room with a window and a doorway: the window is pushed to exactly the wall's thickness by snapping, the header is pulled from jamb to jamb, its seams are erased and the faces join, a painted door slab is extruded with its texture, and inside corners, selection, pan and the Axes setting behave.

## M24: Right-click menu, file toolbar and face tools

From #104. Starts when Tyrel lifts the limit to M24; the patent check comes first.

- **Right-click menu:** in the 3D view, acts on what is under the cursor or on the selection. Edit commands (Cut, Copy, Paste, Erase, Make Component, Make Group, Explode), Flip Face, and the texture position handles straight in the view.
- **Flip Face:** turns the selected faces over, so a face drawn backwards shows its front.
- **File toolbar:** New, Open, Save, Undo and Redo as buttons, shown by default, and available when customizing toolbars.
- **Extrude as a new part:** tapping Ctrl (Option on a Mac) while extruding keeps the edges between the original and what is extruded, instead of stretching the sides. It works like the copy switch in Move.

| Task | What | After |
|---|---|---|
| `m24-context-menu` | Right-click menu in the 3D view with the Edit commands that fit what is clicked; guide and README | |
| `m24-flip-face-kernel` | Kernel: turn faces over, each side keeping its paint and texture placement on the side it is seen from; property tests | |
| `m24-flip-face` | Flip Face in the Edit and right-click menus; guide | `m24-flip-face-kernel`, `m24-context-menu` |
| `m24-context-texture` | Texture position from the right-click menu, straight to the handles in the view; guide | `m24-context-menu` |
| `m24-toolbar-commands` | Toolbars can hold commands as well as tools; a File toolbar (New, Open, Save, Undo, Redo) shown by default, also for saved layouts; icons; guide and README | |
| `m24-extrude-keep-kernel` | Kernel: extrude that always makes new sides and keeps the starting edges; property tests | |
| `m24-extrude-keep` | Extrude: a tap of Ctrl (Option on a Mac) switches it on and off, shown in the status bar; guide and README | `m24-extrude-keep-kernel` |

**Done when:** all rows are merged, and in the real window each menu entry does its job on an edge, a face and a component; a backwards face is flipped; a model is opened and saved from the toolbar on a first start and with an older saved layout; and a box is extruded with and without the Ctrl tap.

## Future (unscheduled)

Ideas parked (woodworking, drawings, CNC export, plugin API, design library and more). Nothing there is planned until Tyrel opens its own issue or asks for it to be scheduled.

