// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The app's integration tests, linked as one program (`[[test]] name = "it"`). Each test file
//! stays where it is and is listed here as `t_<file>`, so `--test it t_<file>::` runs one file.
//! A new file needs its two lines here, in name order; the kernel's `test_targets.rs` fails
//! without them. Real-window tests and tests that need their own process are not listed: they
//! are `[[test]]` programs of their own (`test_programs.rs`).

// Several files declare the same helper module (`mod library_common;` and the like).
#![allow(clippy::duplicate_mod)]

#[path = "about_lockup.rs"]
mod t_about_lockup;
#[path = "app_icon.rs"]
mod t_app_icon;
#[path = "app_overlays_layout.rs"]
mod t_app_overlays_layout;
#[path = "app_panels_layout.rs"]
mod t_app_panels_layout;
#[path = "app_sun.rs"]
mod t_app_sun;
#[path = "app_windows_layout.rs"]
mod t_app_windows_layout;
#[path = "axes.rs"]
mod t_axes;
#[path = "axes_gpu.rs"]
mod t_axes_gpu;
#[path = "background_model_info.rs"]
mod t_background_model_info;
#[path = "board_axis.rs"]
mod t_board_axis;
#[path = "board_entity_info.rs"]
mod t_board_entity_info;
#[path = "board_tool.rs"]
mod t_board_tool;
#[path = "bucket_mirror.rs"]
mod t_bucket_mirror;
#[path = "button_text_center.rs"]
mod t_button_text_center;
#[path = "chrome.rs"]
mod t_chrome;
#[path = "chrome_components.rs"]
mod t_chrome_components;
#[path = "chrome_edit_view.rs"]
mod t_chrome_edit_view;
#[path = "clearance_freeform.rs"]
mod t_clearance_freeform;
#[path = "clearance_offset.rs"]
mod t_clearance_offset;
#[path = "clearance_offset_ui.rs"]
mod t_clearance_offset_ui;
#[path = "cli.rs"]
mod t_cli;
#[path = "clipboard_keys.rs"]
mod t_clipboard_keys;
#[path = "color_picker_srgb.rs"]
mod t_color_picker_srgb;
#[path = "components_import_ui.rs"]
mod t_components_import_ui;
#[path = "components_panel.rs"]
mod t_components_panel;
#[path = "confirm.rs"]
mod t_confirm;
#[path = "coverage_script.rs"]
mod t_coverage_script;
#[path = "cursor_art.rs"]
mod t_cursor_art;
#[path = "cursor_set.rs"]
mod t_cursor_set;
#[path = "cutlist_cache.rs"]
mod t_cutlist_cache;
#[path = "cutlist_table.rs"]
mod t_cutlist_table;
#[path = "cutlist_ui.rs"]
mod t_cutlist_ui;
#[path = "cutplan_html.rs"]
mod t_cutplan_html;
#[path = "cutplan_ui.rs"]
mod t_cutplan_ui;
#[path = "dead_code.rs"]
mod t_dead_code;
#[path = "desktop_entry.rs"]
mod t_desktop_entry;
#[path = "desktop_entry_owned.rs"]
mod t_desktop_entry_owned;
#[path = "dialog_app_id.rs"]
mod t_dialog_app_id;
#[path = "dialog_fit_width.rs"]
mod t_dialog_fit_width;
#[path = "dialog_keep_position.rs"]
mod t_dialog_keep_position;
#[path = "dialog_print_toolbars.rs"]
mod t_dialog_print_toolbars;
#[path = "dialog_refit.rs"]
mod t_dialog_refit;
#[path = "dialogs.rs"]
mod t_dialogs;
#[path = "dialogs_enter.rs"]
mod t_dialogs_enter;
#[path = "dock_collapse.rs"]
mod t_dock_collapse;
#[path = "dock_layout.rs"]
mod t_dock_layout;
#[path = "dock_stack.rs"]
mod t_dock_stack;
#[path = "dock_titles.rs"]
mod t_dock_titles;
#[path = "dock_ui.rs"]
mod t_dock_ui;
#[path = "document.rs"]
mod t_document;
#[path = "document_dae_edges.rs"]
mod t_document_dae_edges;
#[path = "document_edit.rs"]
mod t_document_edit;
#[path = "document_edit_view.rs"]
mod t_document_edit_view;
#[path = "document_show_path.rs"]
mod t_document_show_path;
#[path = "document_stats.rs"]
mod t_document_stats;
#[path = "document_textures.rs"]
mod t_document_textures;
#[path = "drydock_text.rs"]
mod t_drydock_text;
#[path = "edit_overlays.rs"]
mod t_edit_overlays;
#[path = "editor.rs"]
mod t_editor;
#[path = "editor_arc3.rs"]
mod t_editor_arc3;
#[path = "editor_component_axes.rs"]
mod t_editor_component_axes;
#[path = "editor_components.rs"]
mod t_editor_components;
#[path = "editor_components_place.rs"]
mod t_editor_components_place;
#[path = "editor_content_behaviour.rs"]
mod t_editor_content_behaviour;
#[path = "editor_content_layout.rs"]
mod t_editor_content_layout;
#[path = "editor_copy_paste.rs"]
mod t_editor_copy_paste;
#[path = "editor_edge_reference.rs"]
mod t_editor_edge_reference;
#[path = "editor_edit_context.rs"]
mod t_editor_edit_context;
#[path = "editor_erase.rs"]
mod t_editor_erase;
#[path = "editor_face_hover.rs"]
mod t_editor_face_hover;
#[path = "editor_import_behaviour.rs"]
mod t_editor_import_behaviour;
#[path = "editor_import_layout.rs"]
mod t_editor_import_layout;
#[path = "editor_instances.rs"]
mod t_editor_instances;
#[path = "editor_materials.rs"]
mod t_editor_materials;
#[path = "editor_move.rs"]
mod t_editor_move;
#[path = "editor_move_copy.rs"]
mod t_editor_move_copy;
#[path = "editor_move_lock.rs"]
mod t_editor_move_lock;
#[path = "editor_offset.rs"]
mod t_editor_offset;
#[path = "editor_offset_message.rs"]
mod t_editor_offset_message;
#[path = "editor_paint.rs"]
mod t_editor_paint;
#[path = "editor_point_reference.rs"]
mod t_editor_point_reference;
#[path = "editor_props.rs"]
mod t_editor_props;
#[path = "editor_push_snap.rs"]
mod t_editor_push_snap;
#[path = "editor_pushpull.rs"]
mod t_editor_pushpull;
#[path = "editor_resize.rs"]
mod t_editor_resize;
#[path = "editor_resize_many.rs"]
mod t_editor_resize_many;
#[path = "editor_rotate.rs"]
mod t_editor_rotate;
#[path = "editor_scale.rs"]
mod t_editor_scale;
#[path = "editor_scale_stock.rs"]
mod t_editor_scale_stock;
#[path = "editor_shapes.rs"]
mod t_editor_shapes;
#[path = "editor_shapes_props.rs"]
mod t_editor_shapes_props;
#[path = "editor_split_behaviour.rs"]
mod t_editor_split_behaviour;
#[path = "editor_split_layout.rs"]
mod t_editor_split_layout;
#[path = "editor_tag_selection.rs"]
mod t_editor_tag_selection;
#[path = "editor_tags.rs"]
mod t_editor_tags;
#[path = "editor_tape.rs"]
mod t_editor_tape;
#[path = "editor_texture_handles.rs"]
mod t_editor_texture_handles;
#[path = "editor_texture_position.rs"]
mod t_editor_texture_position;
#[path = "editor_texture_turn.rs"]
mod t_editor_texture_turn;
#[path = "entity_info.rs"]
mod t_entity_info;
#[path = "entity_info_tag_width.rs"]
mod t_entity_info_tag_width;
#[path = "example_model.rs"]
mod t_example_model;
#[path = "eyedropper.rs"]
mod t_eyedropper;
#[path = "eyedropper_2.rs"]
mod t_eyedropper_2;
#[path = "eyedropper_deep.rs"]
mod t_eyedropper_deep;
#[path = "eyedropper_tool.rs"]
mod t_eyedropper_tool;
#[path = "file_dialogs_ui.rs"]
mod t_file_dialogs_ui;
#[path = "files.rs"]
mod t_files;
#[path = "files_split_layout.rs"]
mod t_files_split_layout;
#[path = "fit_check.rs"]
mod t_fit_check;
#[path = "fit_check_ui.rs"]
mod t_fit_check_ui;
#[path = "fix_marks.rs"]
mod t_fix_marks;
#[path = "followme_tool.rs"]
mod t_followme_tool;
#[path = "followme_ui.rs"]
mod t_followme_ui;
#[path = "followme_undo.rs"]
mod t_followme_undo;
#[path = "fonts.rs"]
mod t_fonts;
#[path = "geo_globe.rs"]
mod t_geo_globe;
#[path = "geo_panel.rs"]
mod t_geo_panel;
#[path = "globe.rs"]
mod t_globe;
#[path = "gpu_info.rs"]
mod t_gpu_info;
#[path = "gpu_setup.rs"]
mod t_gpu_setup;
#[path = "guide_coverage.rs"]
mod t_guide_coverage;
#[path = "guide_dev.rs"]
mod t_guide_dev;
#[path = "guide_help.rs"]
mod t_guide_help;
#[path = "guide_help_ui.rs"]
mod t_guide_help_ui;
#[path = "helpers.rs"]
mod t_helpers;
#[path = "hints.rs"]
mod t_hints;
#[path = "icons.rs"]
mod t_icons;
#[path = "icons_svg.rs"]
mod t_icons_svg;
#[path = "import_component_tolerant_ui.rs"]
mod t_import_component_tolerant_ui;
#[path = "input.rs"]
mod t_input;
#[path = "input_shapes.rs"]
mod t_input_shapes;
#[path = "installer_notice.rs"]
mod t_installer_notice;
#[path = "installer_script.rs"]
mod t_installer_script;
#[path = "library_choice.rs"]
mod t_library_choice;
#[path = "library_component_textures.rs"]
mod t_library_component_textures;
#[path = "library_empty_states.rs"]
mod t_library_empty_states;
#[path = "library_hint.rs"]
mod t_library_hint;
#[path = "library_insert_finish.rs"]
mod t_library_insert_finish;
#[path = "library_insert_unwrap.rs"]
mod t_library_insert_unwrap;
#[path = "library_items.rs"]
mod t_library_items;
#[path = "library_layout.rs"]
mod t_library_layout;
#[path = "library_material_reuse.rs"]
mod t_library_material_reuse;
#[path = "library_menu.rs"]
mod t_library_menu;
#[path = "library_multi_add.rs"]
mod t_library_multi_add;
#[path = "library_multi_add_material.rs"]
mod t_library_multi_add_material;
#[path = "library_official_key.rs"]
mod t_library_official_key;
#[path = "library_open.rs"]
mod t_library_open;
#[path = "library_panel.rs"]
mod t_library_panel;
#[path = "library_panel_buttons.rs"]
mod t_library_panel_buttons;
#[path = "library_panel_component_textures.rs"]
mod t_library_panel_component_textures;
#[path = "library_profile.rs"]
mod t_library_profile;
#[path = "library_repaint.rs"]
mod t_library_repaint;
#[path = "library_source.rs"]
mod t_library_source;
#[path = "library_stock_material.rs"]
mod t_library_stock_material;
#[path = "library_texture_fetch.rs"]
mod t_library_texture_fetch;
#[path = "library_texture_ref.rs"]
mod t_library_texture_ref;
#[path = "library_thumb_request.rs"]
mod t_library_thumb_request;
#[path = "library_thumbs.rs"]
mod t_library_thumbs;
#[path = "library_toolbar.rs"]
mod t_library_toolbar;
#[path = "links_feature.rs"]
mod t_links_feature;
#[path = "linux_deb.rs"]
mod t_linux_deb;
#[path = "linux_pkg_ci.rs"]
mod t_linux_pkg_ci;
#[path = "linux_pkg_compress.rs"]
mod t_linux_pkg_compress;
#[path = "linux_rpm.rs"]
mod t_linux_rpm;
#[path = "linux_rpm_home.rs"]
mod t_linux_rpm_home;
#[path = "linux_stage.rs"]
mod t_linux_stage;
#[path = "linux_titlebar.rs"]
mod t_linux_titlebar;
#[path = "look.rs"]
mod t_look;
#[path = "look_default_dark.rs"]
mod t_look_default_dark;
#[path = "mac_app_menu.rs"]
mod t_mac_app_menu;
#[path = "mac_bundle.rs"]
mod t_mac_bundle;
#[path = "mac_ci_retry.rs"]
mod t_mac_ci_retry;
#[path = "mac_docs.rs"]
mod t_mac_docs;
#[path = "mac_file_type.rs"]
mod t_mac_file_type;
#[path = "mac_open_files.rs"]
mod t_mac_open_files;
#[path = "mac_paths.rs"]
mod t_mac_paths;
#[path = "mac_platform.rs"]
mod t_mac_platform;
#[path = "mac_scripts.rs"]
mod t_mac_scripts;
#[path = "mac_shortcuts.rs"]
mod t_mac_shortcuts;
#[path = "mac_universal_dmg.rs"]
mod t_mac_universal_dmg;
#[path = "mac_update.rs"]
mod t_mac_update;
#[path = "macos_dmg_check.rs"]
mod t_macos_dmg_check;
#[path = "macos_workflow.rs"]
mod t_macos_workflow;
#[path = "materials_form_width.rs"]
mod t_materials_form_width;
#[path = "materials_icons.rs"]
mod t_materials_icons;
#[path = "materials_layout.rs"]
mod t_materials_layout;
#[path = "materials_panel.rs"]
mod t_materials_panel;
#[path = "materials_panel_width.rs"]
mod t_materials_panel_width;
#[path = "materials_purge_confirm.rs"]
mod t_materials_purge_confirm;
#[path = "materials_swatch.rs"]
mod t_materials_swatch;
#[path = "menu_model.rs"]
mod t_menu_model;
#[path = "menubar_moved_behaviour.rs"]
mod t_menubar_moved_behaviour;
#[path = "menubar_split_layout.rs"]
mod t_menubar_split_layout;
#[path = "menus.rs"]
mod t_menus;
#[path = "menus_fit.rs"]
mod t_menus_fit;
#[path = "menus_items.rs"]
mod t_menus_items;
#[path = "menus_scroll.rs"]
mod t_menus_scroll;
#[path = "mesh_export.rs"]
mod t_mesh_export;
#[path = "mesh_export_fix.rs"]
mod t_mesh_export_fix;
#[path = "mesh_import.rs"]
mod t_mesh_import;
#[path = "modal_file_dialogs.rs"]
mod t_modal_file_dialogs;
#[path = "modal_prompts.rs"]
mod t_modal_prompts;
#[path = "modal_window.rs"]
mod t_modal_window;
#[path = "model_source.rs"]
mod t_model_source;
#[path = "model_source_wire.rs"]
mod t_model_source_wire;
#[path = "native.rs"]
mod t_native;
#[path = "native_ext.rs"]
mod t_native_ext;
#[path = "native_menu.rs"]
mod t_native_menu;
#[path = "native_menu_ampersand.rs"]
mod t_native_menu_ampersand;
#[path = "new_defaults.rs"]
mod t_new_defaults;
#[path = "nextest_config.rs"]
mod t_nextest_config;
#[path = "numbers.rs"]
mod t_numbers;
#[path = "offset_ui.rs"]
mod t_offset_ui;
#[path = "open_dialog_primary.rs"]
mod t_open_dialog_primary;
#[path = "overhang_ui.rs"]
mod t_overhang_ui;
#[path = "overlay.rs"]
mod t_overlay;
#[path = "panel_glue.rs"]
mod t_panel_glue;
#[path = "panel_scroll.rs"]
mod t_panel_scroll;
#[path = "panel_speed.rs"]
mod t_panel_speed;
#[path = "panel_tool.rs"]
mod t_panel_tool;
#[path = "picker_after_prompt.rs"]
mod t_picker_after_prompt;
#[path = "picker_flow.rs"]
mod t_picker_flow;
#[path = "picker_requests.rs"]
mod t_picker_requests;
#[path = "pkg_docs.rs"]
mod t_pkg_docs;
#[path = "point_reference_guide.rs"]
mod t_point_reference_guide;
#[path = "popup_dismissed_flag.rs"]
mod t_popup_dismissed_flag;
#[path = "popup_order.rs"]
mod t_popup_order;
#[path = "popup_paint.rs"]
mod t_popup_paint;
#[path = "popup_positioner_wayland.rs"]
mod t_popup_positioner_wayland;
#[path = "popup_stack_wayland.rs"]
mod t_popup_stack_wayland;
#[path = "popup_submenu_place.rs"]
mod t_popup_submenu_place;
#[path = "popup_switch.rs"]
mod t_popup_switch;
#[path = "popup_wayland_grab.rs"]
mod t_popup_wayland_grab;
#[path = "popup_wayland_on.rs"]
mod t_popup_wayland_on;
#[path = "portal.rs"]
mod t_portal;
#[path = "primary_buttons.rs"]
mod t_primary_buttons;
#[path = "print_setup.rs"]
mod t_print_setup;
#[path = "print_setup_ui.rs"]
mod t_print_setup_ui;
#[path = "profile_board_ui.rs"]
mod t_profile_board_ui;
#[path = "publish_script.rs"]
mod t_publish_script;
#[path = "recent.rs"]
mod t_recent;
#[path = "release_script.rs"]
mod t_release_script;
#[path = "scale_stale.rs"]
mod t_scale_stale;
#[path = "shadows_panel.rs"]
mod t_shadows_panel;
#[path = "shortcut_glyphs.rs"]
mod t_shortcut_glyphs;
#[path = "sign_release_script.rs"]
mod t_sign_release_script;
#[path = "slider_visuals.rs"]
mod t_slider_visuals;
#[path = "solid_ui.rs"]
mod t_solid_ui;
#[path = "start_state.rs"]
mod t_start_state;
#[path = "status.rs"]
mod t_status;
#[path = "status_hint.rs"]
mod t_status_hint;
#[path = "stock_field_ui.rs"]
mod t_stock_field_ui;
#[path = "stock_profile_ui.rs"]
mod t_stock_profile_ui;
#[path = "stock_ui.rs"]
mod t_stock_ui;
#[path = "sun_windows.rs"]
mod t_sun_windows;
#[path = "swatches.rs"]
mod t_swatches;
#[path = "symbol_font.rs"]
mod t_symbol_font;
#[path = "tags_assign.rs"]
mod t_tags_assign;
#[path = "tags_eye_icon.rs"]
mod t_tags_eye_icon;
#[path = "tags_hidden_export_ui.rs"]
mod t_tags_hidden_export_ui;
#[path = "tags_icon_buttons.rs"]
mod t_tags_icon_buttons;
#[path = "tags_panel.rs"]
mod t_tags_panel;
#[path = "tags_panel_width.rs"]
mod t_tags_panel_width;
#[path = "tags_row_layout.rs"]
mod t_tags_row_layout;
#[path = "test_programs.rs"]
mod t_test_programs;
#[path = "text_preview_cache.rs"]
mod t_text_preview_cache;
#[path = "text_tool.rs"]
mod t_text_tool;
#[path = "text_tool_ui.rs"]
mod t_text_tool_ui;
#[path = "texture_handles.rs"]
mod t_texture_handles;
#[path = "texture_handles_button.rs"]
mod t_texture_handles_button;
#[path = "texture_panel.rs"]
mod t_texture_panel;
#[path = "texture_panel_dock.rs"]
mod t_texture_panel_dock;
#[path = "tool_windows.rs"]
mod t_tool_windows;
#[path = "toolbar_customize.rs"]
mod t_toolbar_customize;
#[path = "toolbar_customize_lists.rs"]
mod t_toolbar_customize_lists;
#[path = "toolbar_customize_rename.rs"]
mod t_toolbar_customize_rename;
#[path = "toolbar_drag.rs"]
mod t_toolbar_drag;
#[path = "toolbar_layout.rs"]
mod t_toolbar_layout;
#[path = "toolbar_side.rs"]
mod t_toolbar_side;
#[path = "toolbar_ui.rs"]
mod t_toolbar_ui;
#[path = "units_ui.rs"]
mod t_units_ui;
#[path = "update_ui.rs"]
mod t_update_ui;
#[path = "version_everywhere.rs"]
mod t_version_everywhere;
#[path = "viewport_look.rs"]
mod t_viewport_look;
#[path = "viewport_projector.rs"]
mod t_viewport_projector;
#[path = "viewstate.rs"]
mod t_viewstate;
#[path = "viewstate_pivot.rs"]
mod t_viewstate_pivot;
#[path = "viewstate_through.rs"]
mod t_viewstate_through;
#[path = "viewstate_zoom.rs"]
mod t_viewstate_zoom;
#[path = "volume_stretch.rs"]
mod t_volume_stretch;
#[path = "wayland_dialog_buttons.rs"]
mod t_wayland_dialog_buttons;
#[path = "win_exe.rs"]
mod t_win_exe;
#[path = "winpaths_layout.rs"]
mod t_winpaths_layout;
