// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m19-mac-menu-ampersand: `&` survives in the macOS menu bar. See
//! docs/specs/m19-mac-menu-ampersand.md.

use drydock::menu_model::{Menu, MenuEntry, MenuItem, MenuModel};
use drydock::native_menu::{
    NativeContext, NativeEntry, NativeMenu, escape_ampersands, native_menus,
};
use proptest::prelude::*;

/// What `muda` does on macOS to the text of a submenu, a plain item, Hide and `set_text`.
fn muda_shows(text: &str) -> String {
    text.replace("&&", "\u{1}")
        .replace('&', "")
        .replace('\u{1}', "&")
}

#[test]
fn every_ampersand_is_doubled() {
    for (text, escaped) in [
        ("", ""),
        ("Save", "Save"),
        ("Nuts & Bolts", "Nuts && Bolts"),
        ("&", "&&"),
        ("&&", "&&&&"),
        ("R&D&", "R&&D&&"),
        (
            "Caf\u{e9} & th\u{e9}\u{2026}",
            "Caf\u{e9} && th\u{e9}\u{2026}",
        ),
    ] {
        assert_eq!(escape_ampersands(text), escaped, "{text:?}");
    }
}

proptest! {
    #[test]
    fn muda_shows_the_original_text(text in "[a-zA-Z0-9 &._()\u{e9}-]{0,40}") {
        prop_assert_eq!(muda_shows(&escape_ampersands(&text)), text);
    }
}

fn find<'a>(menu: &'a NativeMenu, id: &str) -> Option<&'a str> {
    menu.entries.iter().find_map(|entry| match entry {
        NativeEntry::Item(item) if item.id == id => Some(item.label.as_str()),
        NativeEntry::Submenu(child) => find(child, id),
        _ => None,
    })
}

#[test]
fn the_platform_free_bar_keeps_labels_unescaped() {
    let item = |id: &str, label: &str, checked| {
        MenuEntry::Item(MenuItem {
            id: id.to_string(),
            label: label.to_string(),
            shortcut: "",
            enabled: true,
            checked,
            icon: None,
            hover: Default::default(),
            command: drydock::menu_model::MenuCommand::ResetToolbars,
        })
    };
    let model = MenuModel {
        menus: vec![Menu {
            id: "file".to_string(),
            title: "Files & Folders".to_string(),
            entries: vec![
                item("a", "Nuts & Bolts", None),
                item("b", "Snap & Align", Some(true)),
            ],
        }],
    };
    let bar = native_menus(&model, true, NativeContext::default());
    let file = bar.menus.iter().find(|menu| menu.id == "file").unwrap();
    assert_eq!(file.title, "Files & Folders");
    assert_eq!(find(file, "a"), Some("Nuts & Bolts"));
    assert_eq!(find(file, "b"), Some("Snap & Align"));
}

const MAC_SOURCE: &str = include_str!("../src/app_menu_mac.rs");

/// The argument list of each call that starts with `marker` (which ends in `(`), skipping
/// matches preceded by `not_after`.
fn arguments(marker: &str, not_after: Option<&str>) -> Vec<&'static str> {
    MAC_SOURCE
        .match_indices(marker)
        .filter(|(at, _)| !not_after.is_some_and(|p| MAC_SOURCE[..*at].ends_with(p)))
        .map(|(at, _)| {
            let rest = &MAC_SOURCE[at + marker.len()..];
            let mut depth = 1;
            let end = rest
                .char_indices()
                .find(|&(_, c)| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth == 0
                })
                .map_or(rest.len(), |(i, _)| i);
            &rest[..end]
        })
        .collect()
}

#[test]
fn the_mac_menu_escapes_what_muda_would_strip() {
    for (marker, not_after) in [
        ("Submenu::with_id(", None),
        ("MenuItem::with_id(", Some("Check")),
        ("PredefinedMenuItem::hide(", None),
        (".set_text(", None),
    ] {
        let calls = arguments(marker, not_after);
        assert!(!calls.is_empty(), "no `{marker}` call found");
        for call in calls {
            assert!(
                call.contains("escape_ampersands("),
                "`{marker}{call})` is not escaped"
            );
        }
    }
}

#[test]
fn a_new_tick_item_is_not_escaped() {
    let calls = arguments("CheckMenuItem::with_id(", None);
    assert!(!calls.is_empty());
    for call in calls {
        assert!(
            !call.contains("escape_ampersands("),
            "muda shows it as given"
        );
    }
}
