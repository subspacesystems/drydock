// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! m22-snap-hover-point: the user guide, the README and the patent note say what M23 does.

const DRAWING: &str = include_str!("../../../../docs/guide/drawing.md");
const MODIFY: &str = include_str!("../../../../docs/guide/modify.md");
const README: &str = include_str!("../../../../README.md");

#[test]
fn the_drawing_guide_covers_all_snapping() {
    let text = DRAWING.to_lowercase();
    for words in [
        "intersection",
        "parallel",
        "perpendicular",
        "from point",
        "shift",
        "axis from the last point crosses an edge",
    ] {
        assert!(
            text.contains(words),
            "drawing.md does not mention {words:?}"
        );
    }
}

#[test]
fn the_guide_promises_no_center_snap() {
    assert!(
        !DRAWING.contains("midpoints, centers"),
        "drawing.md still lists centers among the snaps"
    );
}

#[test]
fn the_move_guide_and_readme_mention_the_new_snaps() {
    let modify = MODIFY.to_lowercase();
    for words in ["shift", "arrow", "parallel", "from point"] {
        assert!(
            modify.contains(words),
            "modify.md does not mention {words:?}"
        );
    }
    let readme = README.to_lowercase();
    assert!(
        readme.contains("parallel"),
        "README does not mention parallel"
    );
}
