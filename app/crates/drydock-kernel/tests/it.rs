// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The kernel's integration tests, linked as one program (`[[test]] name = "it"`). Each test file
//! stays where it is and is listed here as `t_<file>`, so `--test it t_<file>::` runs one file.
//! A new file needs its two lines here, in name order; `test_targets.rs` fails without them.

// Several files declare the same helper module (`mod transform_common;` and the like).
#![allow(clippy::duplicate_mod)]

#[path = "background.rs"]
mod t_background;
#[path = "board.rs"]
mod t_board;
#[path = "board_ends.rs"]
mod t_board_ends;
#[path = "board_ends_props.rs"]
mod t_board_ends_props;
#[path = "board_format.rs"]
mod t_board_format;
#[path = "board_props.rs"]
mod t_board_props;
#[path = "board_real_size.rs"]
mod t_board_real_size;
#[path = "board_resize.rs"]
mod t_board_resize;
#[path = "board_resize_props.rs"]
mod t_board_resize_props;
#[path = "board_restock.rs"]
mod t_board_restock;
#[path = "board_restock_props.rs"]
mod t_board_restock_props;
#[path = "board_scale.rs"]
mod t_board_scale;
#[path = "board_scale_props.rs"]
mod t_board_scale_props;
#[path = "board_swap.rs"]
mod t_board_swap;
#[path = "click.rs"]
mod t_click;
#[path = "click_props.rs"]
mod t_click_props;
#[path = "component.rs"]
mod t_component;
#[path = "component_props.rs"]
mod t_component_props;
#[path = "copy.rs"]
mod t_copy;
#[path = "copy_local.rs"]
mod t_copy_local;
#[path = "copy_meta.rs"]
mod t_copy_meta;
#[path = "copy_props.rs"]
mod t_copy_props;
#[path = "copy_stock_board.rs"]
mod t_copy_stock_board;
#[path = "curves.rs"]
mod t_curves;
#[path = "curves_carry.rs"]
mod t_curves_carry;
#[path = "curves_carry_props.rs"]
mod t_curves_carry_props;
#[path = "curves_format.rs"]
mod t_curves_format;
#[path = "curves_props.rs"]
mod t_curves_props;
#[path = "cutlist.rs"]
mod t_cutlist;
#[path = "cutlist_props.rs"]
mod t_cutlist_props;
#[path = "cutplan.rs"]
mod t_cutplan;
#[path = "cutplan_props.rs"]
mod t_cutplan_props;
#[path = "dedup.rs"]
mod t_dedup;
#[path = "edit_path.rs"]
mod t_edit_path;
#[path = "edit_path_props.rs"]
mod t_edit_path_props;
#[path = "end_cuts.rs"]
mod t_end_cuts;
#[path = "end_cuts_format.rs"]
mod t_end_cuts_format;
#[path = "end_cuts_props.rs"]
mod t_end_cuts_props;
#[path = "erase.rs"]
mod t_erase;
#[path = "erase_props.rs"]
mod t_erase_props;
#[path = "explode.rs"]
mod t_explode;
#[path = "explode_props.rs"]
mod t_explode_props;
#[path = "face_offset.rs"]
mod t_face_offset;
#[path = "face_offset_props.rs"]
mod t_face_offset_props;
#[path = "format.rs"]
mod t_format;
#[path = "format_guides.rs"]
mod t_format_guides;
#[path = "format_props.rs"]
mod t_format_props;
#[path = "format_split.rs"]
mod t_format_split;
#[path = "geo_model.rs"]
mod t_geo_model;
#[path = "geom.rs"]
mod t_geom;
#[path = "geom_props.rs"]
mod t_geom_props;
#[path = "guides_model.rs"]
mod t_guides_model;
#[path = "import_component.rs"]
mod t_import_component;
#[path = "import_component_tolerant.rs"]
mod t_import_component_tolerant;
#[path = "import_library_item.rs"]
mod t_import_library_item;
#[path = "infer.rs"]
mod t_infer;
#[path = "infer_axis_edge.rs"]
mod t_infer_axis_edge;
#[path = "infer_cache.rs"]
mod t_infer_cache;
#[path = "infer_from_point.rs"]
mod t_infer_from_point;
#[path = "infer_intersection.rs"]
mod t_infer_intersection;
#[path = "infer_lock_meets.rs"]
mod t_infer_lock_meets;
#[path = "infer_material.rs"]
mod t_infer_material;
#[path = "infer_model.rs"]
mod t_infer_model;
#[path = "infer_parallel.rs"]
mod t_infer_parallel;
#[path = "infer_props.rs"]
mod t_infer_props;
#[path = "infer_speed.rs"]
mod t_infer_speed;
#[path = "infer_speed_props.rs"]
mod t_infer_speed_props;
#[path = "library_finish.rs"]
mod t_library_finish;
#[path = "library_material_reuse.rs"]
mod t_library_material_reuse;
#[path = "library_texture.rs"]
mod t_library_texture;
#[path = "materials_list.rs"]
mod t_materials_list;
#[path = "meta.rs"]
mod t_meta;
#[path = "meta_format.rs"]
mod t_meta_format;
#[path = "model.rs"]
mod t_model;
#[path = "model_props.rs"]
mod t_model_props;
#[path = "move_detach.rs"]
mod t_move_detach;
#[path = "move_merge.rs"]
mod t_move_merge;
#[path = "offset.rs"]
mod t_offset;
#[path = "offset_props.rs"]
mod t_offset_props;
#[path = "paint.rs"]
mod t_paint;
#[path = "part_stock_material.rs"]
mod t_part_stock_material;
#[path = "profile_board.rs"]
mod t_profile_board;
#[path = "pushpull.rs"]
mod t_pushpull;
#[path = "pushpull_meet.rs"]
mod t_pushpull_meet;
#[path = "pushpull_meet_props.rs"]
mod t_pushpull_meet_props;
#[path = "pushpull_merge.rs"]
mod t_pushpull_merge;
#[path = "pushpull_open.rs"]
mod t_pushpull_open;
#[path = "pushpull_open_props.rs"]
mod t_pushpull_open_props;
#[path = "pushpull_props.rs"]
mod t_pushpull_props;
#[path = "ray_face_in.rs"]
mod t_ray_face_in;
#[path = "select.rs"]
mod t_select;
#[path = "select_props.rs"]
mod t_select_props;
#[path = "shapes.rs"]
mod t_shapes;
#[path = "shapes_props.rs"]
mod t_shapes_props;
#[path = "solid_check.rs"]
mod t_solid_check;
#[path = "solid_check_props.rs"]
mod t_solid_check_props;
#[path = "solid_repair.rs"]
mod t_solid_repair;
#[path = "solid_repair_props.rs"]
mod t_solid_repair_props;
#[path = "sticky_edges.rs"]
mod t_sticky_edges;
#[path = "sticky_edges_props.rs"]
mod t_sticky_edges_props;
#[path = "sticky_faces.rs"]
mod t_sticky_faces;
#[path = "sticky_faces_props.rs"]
mod t_sticky_faces_props;
#[path = "sticky_speed.rs"]
mod t_sticky_speed;
#[path = "sticky_speed_props.rs"]
mod t_sticky_speed_props;
#[path = "stock.rs"]
mod t_stock;
#[path = "stock_cutlist.rs"]
mod t_stock_cutlist;
#[path = "stock_items.rs"]
mod t_stock_items;
#[path = "stock_items_format.rs"]
mod t_stock_items_format;
#[path = "stock_profile.rs"]
mod t_stock_profile;
#[path = "sun.rs"]
mod t_sun;
#[path = "sun_calendar.rs"]
mod t_sun_calendar;
#[path = "sweep_curves.rs"]
mod t_sweep_curves;
#[path = "sweep_curves_props.rs"]
mod t_sweep_curves_props;
#[path = "sweep_face.rs"]
mod t_sweep_face;
#[path = "sweep_face_mitre.rs"]
mod t_sweep_face_mitre;
#[path = "sweep_face_props.rs"]
mod t_sweep_face_props;
#[path = "sweep_path.rs"]
mod t_sweep_path;
#[path = "sweep_path_props.rs"]
mod t_sweep_path_props;
#[path = "tags.rs"]
mod t_tags;
#[path = "tags_format.rs"]
mod t_tags_format;
#[path = "tags_hidden_pick.rs"]
mod t_tags_hidden_pick;
#[path = "tags_props.rs"]
mod t_tags_props;
#[path = "tape.rs"]
mod t_tape;
#[path = "tape_props.rs"]
mod t_tape_props;
#[path = "tess.rs"]
mod t_tess;
#[path = "tess_props.rs"]
mod t_tess_props;
#[path = "test_targets.rs"]
mod t_test_targets;
#[path = "text_3d.rs"]
mod t_text_3d;
#[path = "text_3d_props.rs"]
mod t_text_3d_props;
#[path = "texture.rs"]
mod t_texture;
#[path = "texture_follow.rs"]
mod t_texture_follow;
#[path = "texture_format.rs"]
mod t_texture_format;
#[path = "tool_move.rs"]
mod t_tool_move;
#[path = "tool_resize.rs"]
mod t_tool_resize;
#[path = "tool_resize_many.rs"]
mod t_tool_resize_many;
#[path = "tool_rotate.rs"]
mod t_tool_rotate;
#[path = "tool_scale.rs"]
mod t_tool_scale;
#[path = "tool_tape.rs"]
mod t_tool_tape;
#[path = "tools_arc3.rs"]
mod t_tools_arc3;
#[path = "tools_line.rs"]
mod t_tools_line;
#[path = "tools_line_props.rs"]
mod t_tools_line_props;
#[path = "tools_shapes.rs"]
mod t_tools_shapes;
#[path = "tools_shapes_plane.rs"]
mod t_tools_shapes_plane;
#[path = "tools_shapes_props.rs"]
mod t_tools_shapes_props;
#[path = "topology.rs"]
mod t_topology;
#[path = "topology_props.rs"]
mod t_topology_props;
#[path = "transform.rs"]
mod t_transform;
#[path = "transform_props.rs"]
mod t_transform_props;
#[path = "undo_extend.rs"]
mod t_undo_extend;
#[path = "undo_state.rs"]
mod t_undo_state;
#[path = "units.rs"]
mod t_units;
#[path = "units_model.rs"]
mod t_units_model;
#[path = "units_props.rs"]
mod t_units_props;
#[path = "validate_speed.rs"]
mod t_validate_speed;
