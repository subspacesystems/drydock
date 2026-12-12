// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The test library's built-in data. Also compiled into `tests/test_server.rs`.
#![allow(dead_code)]

use drydock_library::fake::FakeServer;

/// The handshake's `library` id (and so the app's cache id for it).
pub const LIBRARY_ID: &str = "local-test";

pub const ROUND_LEG: &str = "component/furniture/legs/round-leg";
pub const SQUARE_LEG: &str = "component/furniture/legs/square-leg";
pub const BUTT_HINGE: &str = "component/hardware/hinges/butt-hinge";
pub const WALNUT: &str = "material/wood/walnut";
pub const BLUE_PAINT: &str = "material/paint/blue";
pub const PINE_1X4: &str = "stock/us/lumber/1x4-pine";
pub const PLY_3_4: &str = "stock/us/sheet/ply-3-4";

/// All seven ids, in id order.
pub const ALL_IDS: [&str; 7] = [
    ROUND_LEG, SQUARE_LEG, BUTT_HINGE, BLUE_PAINT, WALNUT, PINE_1X4, PLY_3_4,
];

/// The fake server with every sample item, answering at `root` (such as
/// `http://127.0.0.1:4000`), with a page size of 50.
pub fn build(_root: &str) -> FakeServer {
    unimplemented!("m14-library-test-server")
}
