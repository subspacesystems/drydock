// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The state and drawing of the menu and submenu pop-ups: the open-menu and open-submenu
//! keys and functions, the pop-up placement, the rules for closing the menus from the root
//! viewport's input and the menu-step handling (`docs/specs/m12-menu-popups.md`).

use crate::menubar::menu_item_layout;
use crate::popup::{
    PopupMode, PopupWindow, popup_mode_in, popup_root_inner, popup_window, wayland_in,
};
use eframe::egui::{
    Align2, Id, InnerResponse, Rect, ScrollArea, Sense, Shape, Stroke, TextStyle, Ui, UiBuilder,
    WidgetInfo, WidgetType, pos2, vec2,
};
use std::time::Duration;

/// Room left between a menu's bottom and the window's bottom edge.
pub(crate) const MENU_MARGIN: f32 = 8.0;

/// The menu bar's bottom, put in the context for [`submenu_button`] to cap submenus.
pub(crate) const MENU_BAR_BOTTOM: &str = "drydock_menu_bar_bottom";

/// The label of the top-level menu that is open now.
const OPEN_MENU: &str = "drydock_open_menu";

/// The menu whose pop-up window was shown on the last frame.
const SHOWN_MENU: &str = "drydock_shown_menu";

/// The last frame in which a top-level menu's pop-up was shown.
const MENU_POPUP_SHOWN_AT: &str = "drydock_menu_popup_shown_at";

/// The last frame in which the submenu opened from a top-level menu was shown.
const SUBMENU_POPUP_SHOWN_AT: &str = "drydock_submenu_popup_shown_at";

/// The label of the submenu that is open now.
const OPEN_SUBMENU: &str = "drydock_open_submenu";

/// The submenu row's rectangle, for placing its pop-up.
const SUBMENU_ROW: &str = "drydock_submenu_row";

/// The submenu pop-up's last content size.
const SUBMENU_SIZE: &str = "drydock_submenu_size";

/// Whether the rows being drawn are the open submenu's (so its check items stay check boxes).
pub(crate) const IN_SUBMENU: &str = "drydock_in_submenu";

/// A top-level menu title's rectangle, kept for [`request_menu`].
const MENU_TITLE: &str = "drydock_menu_title";
const SUBMENU_ROW_SEEN: &str = "drydock_submenu_row_seen";

/// A menu step requested by a focused pop-up window, waiting for the next `menu_bar`.
pub(crate) const MENU_STEP: &str = "drydock_menu_step";

/// The menu a step moved to and when, while its pop-up is still due to take focus.
pub(crate) const MENU_STEP_FOCUS: &str = "drydock_menu_step_focus";

/// When the root viewport lost focus, for [`close_menus_from_root`]'s grace time.
const ROOT_UNFOCUSED_SINCE: &str = "drydock_root_unfocused_since";

/// The root viewport's focus state on the previous frame.
const ROOT_FOCUSED_LAST: &str = "drydock_root_focused_last";

/// The frame time of the last [`close_menus_from_root`] call.
const ROOT_CLOSE_TIME: &str = "drydock_root_close_time";

/// A menu that closed because its pop-up lost focus, and when (to keep the title click that
/// caused the loss from reopening it).
const MENU_CLOSED: &str = "drydock_menu_closed";

/// The menu opened by hovering another title (label, time), so the click that follows can keep
/// it open.
const HOVER_OPENED: &str = "drydock_hover_opened_menu";

/// The root viewport's inner rectangle (a pop-up's own `inner_rect` is its window's).
pub(crate) const ROOT_INNER: &str = "drydock_root_inner";

/// The labels of the menu bar's menus, in order.
pub(crate) const MENU_LABELS: [&str; 6] = ["File", "Edit", "View", "Tools", "Make", "Help"];

/// Wrap a menu's rows so content that doesn't fit scrolls inside the menu instead of
/// overflowing the window.
fn menu_scroll<R>(ui: &mut Ui, max_height: f32, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let max_height = max_height.max(0.0);
    ui.set_max_height(max_height);
    ScrollArea::vertical()
        .auto_shrink([true, true])
        .max_height(max_height)
        .show(ui, add_contents)
        .inner
}

/// A menu's rows in a scope that [`Ui::close`] can close. Returns the rows' result and
/// whether they asked to close.
pub(crate) fn popup_rows<R>(
    ui: &mut Ui,
    max_height: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    ui.scope_builder(UiBuilder::new().closable(), |ui| {
        let inner = menu_scroll(ui, max_height, add_contents);
        (inner, ui.should_close())
    })
    .inner
}

/// The height cap for a pop-up menu's rows.
pub(crate) fn popup_max_height(
    ui: &Ui,
    mode: PopupMode,
    popup_y: f32,
    inline_bar_bottom: f32,
) -> f32 {
    let frame = ui.spacing().menu_margin.sum().y;
    let inline = ui.ctx().content_rect().bottom() - inline_bar_bottom - MENU_MARGIN - frame;
    match mode {
        PopupMode::Window => ui
            .ctx()
            .input(|input| input.viewport().monitor_size)
            .map(|monitor| monitor.y - popup_y - MENU_MARGIN - frame)
            .unwrap_or(inline),
        PopupMode::Inline => inline,
    }
}

/// Clears the open submenu.
pub(crate) fn clear_submenu(ctx: &eframe::egui::Context) {
    let label = open_submenu(ctx);
    ctx.data_mut(|data| {
        data.remove_temp::<String>(Id::new(OPEN_SUBMENU));
        data.remove::<Rect>(Id::new(SUBMENU_ROW));
        data.remove_temp::<eframe::egui::Vec2>(Id::new(SUBMENU_SIZE));
    });
    if let Some(label) = label
        && popup_mode_in(ctx) == PopupMode::Window
    {
        let title = submenu_popup_title(&label);
        ctx.send_viewport_cmd_to(
            crate::popup::popup_viewport_id(&title),
            eframe::egui::ViewportCommand::Close,
        );
    }
}

/// Puts back the window flags of a pop-up whose focus-loss close we ignored (its submenu
/// has the focus).
fn restore_popup_window_state(ctx: &eframe::egui::Context, title: &str) {
    let viewport_id = crate::popup::popup_viewport_id(title);
    ctx.data_mut(|data| {
        data.insert_temp(viewport_id.0.with("popup-shown"), true);
        data.insert_temp(viewport_id.0.with("popup-focused"), true);
    });
}

/// The pop-up title (and viewport name) of the top-level menu labelled `label`, e.g. "File":
/// distinct per label, never empty (`docs/specs/m12-menu-popups.md`).
pub fn menu_popup_title(label: &str) -> String {
    format!("drydock-menu-{label}")
}

/// Where a top-level menu's pop-up goes: the left edge and bottom of its title button
/// (`title`, in the calling viewport's points) in screen points, i.e. plus `root_inner.min`
/// when that is known.
pub fn menu_popup_position(root_inner: Option<Rect>, title: Rect) -> eframe::egui::Pos2 {
    let position = title.left_bottom();
    root_inner.map_or(position, |root| position + root.min.to_vec2())
}

/// The label of the top-level menu that is open now, if any.
pub fn open_menu(ctx: &eframe::egui::Context) -> Option<String> {
    ctx.data(|data| data.get_temp::<String>(Id::new(OPEN_MENU)))
}

/// Sets (or clears) the open top-level menu.
pub(crate) fn set_open_menu(ctx: &eframe::egui::Context, label: Option<&str>) {
    ctx.data_mut(|data| {
        if let Some(label) = label {
            data.insert_temp(Id::new(OPEN_MENU), label.to_owned());
        } else {
            data.remove_temp::<String>(Id::new(OPEN_MENU));
            data.remove_temp::<String>(Id::new(SHOWN_MENU));
        }
    });
}

/// Opens the top-level menu labelled `label` as if its title had been clicked (an unknown
/// label opens nothing). The next `menu_bar` call shows it.
pub fn request_menu(ctx: &eframe::egui::Context, label: &str) {
    if MENU_LABELS.contains(&label) {
        set_open_menu(ctx, Some(label));
    }
}

/// Test hook (`m12-wayland-popup-order`): opens the submenu labelled `label` as if its row had
/// been clicked (its pop-up appears on the next `submenu_button` call for that label).
pub fn request_submenu(ctx: &eframe::egui::Context, label: &str) {
    set_open_submenu(ctx, Some(label));
}

/// Test hook (`m12-wayland-popup-order`): where the title of the top-level menu `label` was
/// drawn on the last frame, in the main window's points; `None` before the first frame.
pub fn menu_title_rect(ctx: &eframe::egui::Context, label: &str) -> Option<Rect> {
    ctx.data(|data| data.get_temp::<Rect>(Id::new((MENU_TITLE, label))))
}

/// Test hook (`m12-wayland-submenu-place`): where the row of the submenu `label` was drawn on
/// the last frame, in the points of the viewport that holds it (a pop-up menu's own, for
/// View > Toolbars); `None` before it was drawn.
pub fn submenu_row_rect(ctx: &eframe::egui::Context, label: &str) -> Option<Rect> {
    ctx.data(|data| data.get_temp::<Rect>(Id::new((SUBMENU_ROW_SEEN, label))))
}

/// The pop-up title (and viewport name) of the submenu labelled `label` (e.g. "Toolbars"):
/// distinct per label and from every [`menu_popup_title`] (`docs/specs/m12-submenu-popups.md`).
pub fn submenu_popup_title(label: &str) -> String {
    format!("drydock-submenu-{label}")
}

/// Where a submenu's pop-up of size `size` goes, in screen points. `row` is the submenu's
/// row in the calling viewport's points. Preferred: its top-left at the row's right edge and
/// top, plus `root_inner.min` when known. When `monitor` (the monitor size) is known and the
/// pop-up would pass its right edge, its right edge goes at the row's left edge instead; when
/// it would pass the bottom, it moves up until its bottom is at the monitor's bottom. Never
/// left of or above 0 in either direction.
pub fn submenu_popup_position(
    root_inner: Option<Rect>,
    row: Rect,
    size: eframe::egui::Vec2,
    monitor: Option<eframe::egui::Vec2>,
) -> eframe::egui::Pos2 {
    let offset = root_inner.map_or(eframe::egui::Vec2::ZERO, |root| root.min.to_vec2());
    let mut x = row.right() + offset.x;
    let mut y = row.top() + offset.y;
    if let Some(monitor) = monitor {
        if x + size.x > monitor.x {
            x = row.left() + offset.x - size.x;
        }
        if y + size.y > monitor.y {
            y = monitor.y - size.y;
        }
    }
    pos2(x.max(0.0), y.max(0.0))
}

/// The label of the submenu that is open now, if any (at most one at a time).
pub fn open_submenu(ctx: &eframe::egui::Context) -> Option<String> {
    ctx.data(|data| data.get_temp::<String>(Id::new(OPEN_SUBMENU)))
}

/// Sets (or clears) the open submenu.
fn set_open_submenu(ctx: &eframe::egui::Context, label: Option<&str>) {
    ctx.data_mut(|data| {
        if let Some(label) = label {
            data.insert_temp(Id::new(OPEN_SUBMENU), label.to_owned());
        } else {
            data.remove_temp::<String>(Id::new(OPEN_SUBMENU));
        }
    });
}

/// What the main window's input does to the open menus while they are OS pop-up windows
/// (`m12-menu-close-outside`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootClose {
    /// Leave everything open.
    Nothing,
    /// Close the open submenu only.
    Submenu,
    /// Close the submenu and the menu.
    All,
}

/// How long (seconds) the main window must have been unfocused, with no pop-up focused,
/// before the menus close: focus moving from the main window to the pop-up takes a moment.
pub const FOCUS_GRACE: f64 = 0.25;

/// What the main window saw this frame.
#[derive(Clone, Copy, Debug)]
pub struct RootInput<'a> {
    /// A top-level menu is open.
    pub menu_open: bool,
    /// A submenu is open.
    pub submenu_open: bool,
    /// Where a primary press happened this frame in the main window, if one did.
    pub press: Option<eframe::egui::Pos2>,
    /// Escape was pressed this frame in the main window.
    pub escape: bool,
    /// The menu-bar title rectangles (main window coordinates).
    pub titles: &'a [Rect],
    /// Seconds the main window has been unfocused after having had focus; `None` while it
    /// has focus or never had it.
    pub unfocused_for: Option<f64>,
    /// Some pop-up window has focus.
    pub popup_has_focus: bool,
}

/// The rules: nothing open gives `Nothing`. Otherwise, in this order: the main window
/// unfocused for at least [`FOCUS_GRACE`] with no pop-up focused gives `All`; Escape gives
/// `Submenu` when a submenu is open, else `All`; a primary press not on any title gives
/// `All` (on a title: `Nothing`, the title's own click handles it).
pub fn root_close(input: &RootInput<'_>) -> RootClose {
    if !input.menu_open {
        return RootClose::Nothing;
    }
    if !input.popup_has_focus && input.unfocused_for.is_some_and(|secs| secs >= FOCUS_GRACE) {
        return RootClose::All;
    }
    if input.escape {
        return if input.submenu_open {
            RootClose::Submenu
        } else {
            RootClose::All
        };
    }
    if let Some(press) = input.press
        && !input.titles.iter().any(|title| title.contains(press))
    {
        return RootClose::All;
    }
    RootClose::Nothing
}

/// How long (seconds) after a pop-up asked for a menu step the new menu counts as focused
/// even though its pop-up has not yet reported focus.
pub const STEP_FOCUS_WINDOW: f64 = 0.5;

/// When the main window should be repainted so a focus-loss close happens on time: `Some`
/// of the seconds left until [`FOCUS_GRACE`] is reached when a menu is open, the main
/// window is unfocused (`unfocused_for` is `Some` and below the grace), and no pop-up has
/// focus; `None` in every other case (including when the grace has already passed).
pub fn root_close_repaint_after(input: &RootInput<'_>) -> Option<f64> {
    if !input.menu_open || input.popup_has_focus {
        return None;
    }
    match input.unfocused_for {
        Some(secs) if secs < FOCUS_GRACE => Some(FOCUS_GRACE - secs),
        _ => None,
    }
}

/// Applies [`root_close`] to the main window's input. Does nothing unless `mode` is
/// `PopupMode::Window` and a menu is open (inline pop-ups close themselves). Reads the
/// ROOT viewport's input, consumes the Escape it acts on, records unfocused time and the
/// pop-up windows' focus, and returns whether it closed anything. Call it from `menu_bar`.
pub fn close_menus_from_root(ctx: &eframe::egui::Context, mode: PopupMode) -> bool {
    if mode != PopupMode::Window {
        return false;
    }
    let embedded = ctx.embed_viewports();
    let now = ctx.input_for(eframe::egui::ViewportId::ROOT, |input| input.time);
    let first_call = ctx.data_mut(|data| {
        let id = Id::new(ROOT_CLOSE_TIME);
        let first = data.get_temp::<f64>(id) != Some(now);
        if first {
            data.insert_temp(id, now);
        }
        first
    });
    if embedded && !first_call {
        let Some(_) = open_menu(ctx) else {
            return false;
        };
        let escape = ctx.input_for(eframe::egui::ViewportId::ROOT, |input| {
            input.key_pressed(eframe::egui::Key::Escape)
        });
        if escape {
            ctx.input_mut_for(eframe::egui::ViewportId::ROOT, |input| {
                input.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::Escape);
            });
        }
        clear_submenu(ctx);
        set_open_menu(ctx, None);
        return true;
    }
    let Some(menu_label) = open_menu(ctx) else {
        ctx.data_mut(|data| data.remove_temp::<(String, f64)>(Id::new(MENU_STEP_FOCUS)));
        return false;
    };
    let submenu_label = open_submenu(ctx);
    let (now, focused, press, escape) = ctx.input_for(eframe::egui::ViewportId::ROOT, |input| {
        let press = input
            .pointer
            .button_pressed(eframe::egui::PointerButton::Primary)
            .then(|| input.pointer.interact_pos())
            .flatten();
        (
            input.time,
            input.viewport().focused,
            press,
            input.key_pressed(eframe::egui::Key::Escape),
        )
    });

    let unfocused_for = ctx.data_mut(|data| {
        let last_id = Id::new(ROOT_FOCUSED_LAST);
        let since_id = Id::new(ROOT_UNFOCUSED_SINCE);
        match focused {
            Some(true) => {
                data.remove_temp::<f64>(since_id);
                data.insert_temp(last_id, Some(true));
                None
            }
            Some(false) => {
                if data.get_temp::<Option<bool>>(last_id).flatten() == Some(true) {
                    data.insert_temp(since_id, now);
                }
                data.insert_temp(last_id, Some(false));
                data.get_temp::<f64>(since_id).map(|since| now - since)
            }
            None => {
                data.insert_temp(last_id, None::<bool>);
                data.remove_temp::<f64>(since_id);
                None
            }
        }
    });

    let titles: Vec<Rect> = ctx.data(|data| {
        MENU_LABELS
            .iter()
            .filter_map(|label| data.get_temp::<Rect>(Id::new((MENU_TITLE, *label))))
            .collect()
    });
    let popup_titles = [
        Some(menu_popup_title(&menu_label)),
        submenu_label.as_deref().map(submenu_popup_title),
    ];
    let popup_has_focus = ctx.data(|data| {
        popup_titles.into_iter().flatten().any(|title| {
            data.get_temp::<bool>(
                crate::popup::popup_viewport_id(&title)
                    .0
                    .with("popup-has-focus"),
            )
            .unwrap_or(false)
        })
    });
    let step_focus_pending = ctx.data_mut(|data| {
        let id = Id::new(MENU_STEP_FOCUS);
        let Some((label, since)) = data.get_temp::<(String, f64)>(id) else {
            return false;
        };
        if label != menu_label {
            data.remove_temp::<(String, f64)>(id);
            return false;
        }
        let focused = data
            .get_temp::<bool>(
                crate::popup::popup_viewport_id(&menu_popup_title(&label))
                    .0
                    .with("popup-has-focus"),
            )
            .unwrap_or(false);
        if focused || now - since >= STEP_FOCUS_WINDOW {
            data.remove_temp::<(String, f64)>(id);
            false
        } else {
            true
        }
    });
    if step_focus_pending {
        // Frames keep coming while the step waits, so `menu_bar` resends the focus request
        // once the new pop-up exists and the marker is dropped when the window passes.
        ctx.request_repaint_after_for(Duration::from_millis(50), eframe::egui::ViewportId::ROOT);
    }
    let popup_has_focus = popup_has_focus || step_focus_pending;

    let input = RootInput {
        menu_open: true,
        submenu_open: submenu_label.is_some(),
        press: if embedded && crate::popup::wayland_forced(ctx) {
            None
        } else {
            press
        },
        escape,
        titles: &titles,
        unfocused_for,
        popup_has_focus,
    };
    if let Some(secs) = root_close_repaint_after(&input) {
        ctx.request_repaint_after_for(
            Duration::from_secs_f64(secs),
            eframe::egui::ViewportId::ROOT,
        );
    }
    let close = root_close(&input);
    if close == RootClose::Nothing {
        return false;
    }
    if escape {
        ctx.input_mut_for(eframe::egui::ViewportId::ROOT, |input| {
            input.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::Escape);
        });
    }
    match close {
        RootClose::Submenu => clear_submenu(ctx),
        RootClose::All => {
            clear_submenu(ctx);
            set_open_menu(ctx, None);
            ctx.data_mut(|data| data.remove_temp::<(String, f64)>(Id::new(MENU_STEP_FOCUS)));
        }
        RootClose::Nothing => {}
    }
    !embedded
}

/// What a top-level menu does on the frame its title becomes the open one (Wayland only: a
/// grabbing pop-up cannot be created while the previous menu's still exists).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSwitch {
    /// Show the pop-up this frame.
    Show,
    /// Show no pop-up this frame (close the previous menu's), open the new one next frame.
    HideThenShow,
}

/// `shown`: the menu whose pop-up was shown last frame; `open`: the menu to show now;
/// `wayland_window`: pop-ups are windows on Wayland. `HideThenShow` only when `wayland_window`
/// and `shown` is another menu than `open`; otherwise `Show`.
pub fn menu_switch_step(shown: Option<&str>, open: &str, wayland_window: bool) -> MenuSwitch {
    if wayland_window && shown.is_some_and(|shown| shown != open) {
        MenuSwitch::HideThenShow
    } else {
        MenuSwitch::Show
    }
}

/// The menu whose pop-up window was shown on the last frame (`None` when none; cleared when
/// the menu closes or on a hidden switch frame).
pub fn shown_menu(ctx: &eframe::egui::Context) -> Option<String> {
    ctx.data(|data| data.get_temp::<String>(Id::new(SHOWN_MENU)))
}

/// Asks the menu bar to move the open menu `step` titles along (wrapping), as the arrow
/// keys do; for a pop-up window that has the keyboard focus. The next `menu_bar` call
/// applies it; with no menu open it does nothing.
pub fn request_menu_step(ctx: &eframe::egui::Context, step: i32) {
    ctx.data_mut(|data| data.insert_temp(Id::new(MENU_STEP), step));
}

/// A top-level menu title whose rows open in a pop-up and scroll when taller than the window.
pub(crate) fn top_menu<R>(ui: &mut Ui, label: &str, add_contents: impl FnOnce(&mut Ui) -> R) {
    let ctx = ui.ctx().clone();
    let is_open = open_menu(&ctx).as_deref() == Some(label);
    let response = ui.add(eframe::egui::Button::new(label).selected(is_open));
    ctx.data_mut(|data| data.insert_temp(Id::new((MENU_TITLE, label)), response.rect));

    if response.clicked() {
        let now = ctx.input(|input| input.time);
        let hover_opened = ctx.data_mut(|data| {
            let id = Id::new(HOVER_OPENED);
            let opened = data.get_temp::<(String, f64)>(id);
            data.remove_temp::<(String, f64)>(id);
            opened
        });
        let hover_opened_here =
            hover_opened.is_some_and(|(opened, at)| opened == label && now - at < 0.3);
        let recently_closed = !hover_opened_here
            && ctx.data(|data| {
                data.get_temp::<(String, f64)>(Id::new(MENU_CLOSED))
                    .is_some_and(|(closed, at)| closed == label && now - at < 0.3)
            });
        if is_open {
            if !hover_opened_here {
                set_open_menu(&ctx, None);
                clear_submenu(&ctx);
            }
        } else if !recently_closed {
            set_open_menu(&ctx, Some(label));
            clear_submenu(&ctx);
        }
    }

    if is_open && ctx.input(|input| input.pointer.primary_pressed()) {
        let now = ctx.input(|input| input.time);
        ctx.data_mut(|data| {
            let id = Id::new(HOVER_OPENED);
            if let Some((opened, at)) = data.get_temp::<(String, f64)>(id) {
                if opened == label && now - at < 0.3 {
                    data.insert_temp(id, (opened, now));
                } else {
                    data.remove_temp::<(String, f64)>(id);
                }
            }
        });
    }
    if !is_open && !response.clicked() {
        ctx.data_mut(|data| {
            let id = Id::new(HOVER_OPENED);
            if data
                .get_temp::<(String, f64)>(id)
                .is_some_and(|(opened, _)| opened == label)
            {
                data.remove_temp::<(String, f64)>(id);
            }
        });
    }

    let hovered = response.hovered()
        || ctx
            .pointer_hover_pos()
            .is_some_and(|pos| response.rect.contains(pos));
    let pointer_moved = ctx.input(|input| input.pointer.delta() != eframe::egui::Vec2::ZERO);
    let open_before = open_menu(&ctx);
    if open_before.is_some()
        && !response.clicked()
        && hovered
        && pointer_moved
        && open_before.as_deref() != Some(label)
    {
        set_open_menu(&ctx, Some(label));
        clear_submenu(&ctx);
        let now = ctx.input(|input| input.time);
        ctx.data_mut(|data| {
            data.insert_temp(Id::new(HOVER_OPENED), (label.to_owned(), now));
        });
    }

    let frame = ctx.cumulative_frame_nr_for(eframe::egui::ViewportId::ROOT);
    let shown_last_frame = |key: &str| {
        frame.checked_sub(1).is_some_and(|prev| {
            ctx.data(|data| data.get_temp::<u64>(Id::new((key, label)))) == Some(prev)
        })
    };
    let wayland_window = popup_mode_in(&ctx) == PopupMode::Window && wayland_in(&ctx);
    let keep_showing = !ctx.embed_viewports()
        && open_menu(&ctx).as_deref() != Some(label)
        && wayland_window
        && shown_last_frame(MENU_POPUP_SHOWN_AT)
        && shown_last_frame(SUBMENU_POPUP_SHOWN_AT);
    if open_menu(&ctx).as_deref() != Some(label) && !keep_showing {
        return;
    }
    if keep_showing {
        clear_submenu(&ctx);
    }

    let shown = shown_menu(&ctx);
    if menu_switch_step(shown.as_deref(), label, wayland_window) == MenuSwitch::HideThenShow {
        let old = shown.unwrap_or_default();
        let old_shown_now = ctx.data(|data| {
            data.get_temp::<u64>(Id::new((MENU_POPUP_SHOWN_AT, old.as_str()))) == Some(frame)
        });
        let old_submenu_shown_last = frame.checked_sub(1).is_some_and(|prev| {
            ctx.data(|data| {
                data.get_temp::<u64>(Id::new((SUBMENU_POPUP_SHOWN_AT, old.as_str()))) == Some(prev)
            })
        });
        if !ctx.embed_viewports() && (old_shown_now || old_submenu_shown_last) {
            ctx.request_repaint();
            return;
        }
        clear_submenu(&ctx);
        let old_title = menu_popup_title(&old);
        let old_id = crate::popup::popup_viewport_id(&old_title);
        ctx.send_viewport_cmd_to(old_id, eframe::egui::ViewportCommand::Close);
        crate::popup::forget_state(&ctx, old_id);
        ctx.data_mut(|data| data.remove_temp::<String>(Id::new(SHOWN_MENU)));
        ctx.request_repaint();
        return;
    }

    let title = menu_popup_title(label);
    let root_inner = ctx
        .data(|data| data.get_temp::<Option<Rect>>(Id::new(ROOT_INNER)))
        .flatten()
        .or_else(|| ctx.input(|input| input.viewport().inner_rect));
    let position = menu_popup_position(
        popup_root_inner(root_inner, wayland_in(&ctx)),
        response.rect,
    );
    let mode = popup_mode_in(&ctx);
    let bar_bottom = ctx
        .data(|data| data.get_temp::<f32>(Id::new(MENU_BAR_BOTTOM)))
        .unwrap_or_else(|| response.rect.bottom());
    let max_height = popup_max_height(ui, mode, position.y, bar_bottom);
    let popup = PopupWindow {
        title: &title,
        position,
        parent: None,
    };
    let mut shown = true;
    let mut closed = false;
    let mut content = Some(add_contents);
    popup_window(&ctx, &popup, &mut shown, |ui| {
        if let Some(content) = content.take() {
            if keep_showing {
                let _ = ui.add_enabled_ui(false, |ui| popup_rows(ui, max_height, content));
            } else {
                let (_, asked_to_close) = popup_rows(ui, max_height, content);
                closed = asked_to_close;
            }
        }
    });
    ctx.data_mut(|data| {
        data.insert_temp(Id::new(SHOWN_MENU), label.to_owned());
        data.insert_temp(Id::new((MENU_POPUP_SHOWN_AT, label)), frame);
    });
    if keep_showing {
        ctx.request_repaint();
        return;
    }

    if closed || open_menu(&ctx).as_deref() != Some(label) {
        set_open_menu(&ctx, None);
        clear_submenu(&ctx);
    } else if !shown {
        if open_submenu(&ctx).is_some() {
            restore_popup_window_state(&ctx, &title);
        } else {
            set_open_menu(&ctx, None);
            clear_submenu(&ctx);
            let now = ctx.input(|input| input.time);
            ctx.data_mut(|data| {
                data.insert_temp(Id::new(MENU_CLOSED), (label.to_owned(), now));
            });
        }
    }
}

/// A submenu row with a drawn arrow; `add_contents` fills the submenu.
pub fn submenu_button<R>(
    ui: &mut Ui,
    label: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<Option<R>> {
    let ctx = ui.ctx().clone();
    let font_id = TextStyle::Body.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), text_color);
    let row_height = ui.spacing().interact_size.y.max(label_galley.size().y);
    let needed = 26.0 + label_galley.size().x + 24.0 + 6.0;
    let width = if ui.is_sizing_pass() {
        needed
    } else {
        ui.available_width().max(needed)
    };
    let (row, response) = ui.allocate_exact_size(vec2(width, row_height), Sense::click());

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));

    let is_open = open_submenu(&ctx).as_deref() == Some(label);
    let visuals = ui.style().interact(&response);
    let painter = ui.painter().clone();
    if response.hovered() || is_open {
        painter.rect_filled(row, 4.0, visuals.weak_bg_fill);
    }
    let color = visuals.fg_stroke.color;
    painter.text(
        pos2(menu_item_layout(row, false, 0.0).label_left, row.center().y),
        Align2::LEFT_CENTER,
        label,
        font_id,
        color,
    );
    let cx = row.right() - 12.0;
    let cy = row.center().y;
    painter.add(Shape::convex_polygon(
        vec![
            pos2(cx - 4.0, cy - 5.0),
            pos2(cx + 4.0, cy),
            pos2(cx - 4.0, cy + 5.0),
        ],
        color,
        Stroke::NONE,
    ));

    ctx.data_mut(|data| data.insert_temp(Id::new((SUBMENU_ROW_SEEN, label)), row));
    let viewport_inner = ctx.input(|input| input.viewport().inner_rect);
    let root_inner = ctx
        .data(|data| data.get_temp::<Option<Rect>>(Id::new(ROOT_INNER)))
        .flatten()
        .or(viewport_inner);
    let row_in_root = match (viewport_inner, root_inner) {
        (Some(viewport), Some(root)) => row.translate(viewport.min - root.min),
        _ => row,
    };

    if response.clicked() {
        if is_open {
            set_open_submenu(&ctx, None);
        } else {
            set_open_submenu(&ctx, Some(label));
            ctx.data_mut(|data| data.insert_temp(Id::new(SUBMENU_ROW), row_in_root));
        }
    }

    let open_label = open_submenu(&ctx);
    if open_label.as_deref() != Some(label) || open_menu(&ctx).is_none() {
        return InnerResponse::new(None, response);
    }

    let row_rect = ctx
        .data(|data| data.get_temp::<Rect>(Id::new(SUBMENU_ROW)))
        .unwrap_or(row_in_root);
    let size = ctx
        .data(|data| data.get_temp::<eframe::egui::Vec2>(Id::new(SUBMENU_SIZE)))
        .unwrap_or_else(|| row.size());
    let monitor = ctx.input(|input| input.viewport().monitor_size);
    let mut position = submenu_popup_position(
        popup_root_inner(root_inner, wayland_in(&ctx)),
        row_rect,
        size,
        monitor,
    );
    let title = submenu_popup_title(label);
    let parent_label = open_menu(&ctx);
    let parent_title = parent_label.as_deref().map(menu_popup_title);
    let mode = popup_mode_in(&ctx);
    if mode == PopupMode::Window
        && let (Some(viewport), Some(root)) = (viewport_inner, root_inner)
        && (position.x - (row_rect.right() + root.min.x)).abs() < 0.5
    {
        position.x = position.x.max(viewport.right());
    }
    let bar_bottom = ctx
        .data(|data| data.get_temp::<f32>(Id::new(MENU_BAR_BOTTOM)))
        .unwrap_or_else(|| ui.max_rect().top());
    let max_height = popup_max_height(ui, mode, position.y, bar_bottom);
    let popup = PopupWindow {
        title: &title,
        position,
        parent: parent_title.as_deref(),
    };
    let mut shown = true;
    let mut content = Some(add_contents);
    let mut content_size = size;
    let mut closed = false;
    let mut escaped = false;
    let mut result = None;
    ctx.data_mut(|data| data.insert_temp(Id::new(IN_SUBMENU), true));
    popup_window(&ctx, &popup, &mut shown, |ui| {
        escaped = ui.input(|input| input.key_pressed(eframe::egui::Key::Escape));
        let start = ui.min_rect().min;
        if let Some(content) = content.take() {
            let (inner, asked_to_close) = popup_rows(ui, max_height, content);
            result = Some(inner);
            closed = asked_to_close;
        }
        content_size = ui.min_rect().max - start;
    });
    if let Some(parent) = parent_label.as_deref() {
        let frame = ctx.cumulative_frame_nr_for(eframe::egui::ViewportId::ROOT);
        ctx.data_mut(|data| {
            data.insert_temp(Id::new((SUBMENU_POPUP_SHOWN_AT, parent)), frame);
        });
    }
    ctx.data_mut(|data| data.remove_temp::<bool>(Id::new(IN_SUBMENU)));
    ctx.data_mut(|data| data.insert_temp(Id::new(SUBMENU_SIZE), content_size));

    if escaped || closed {
        clear_submenu(&ctx);
        set_open_menu(&ctx, None);
    } else if !shown && open_submenu(&ctx).as_deref() == Some(label) {
        clear_submenu(&ctx);
    }

    InnerResponse::new(result, response)
}
