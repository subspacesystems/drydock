// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The wording of `RenderError`, which no other test covers.

use drydock_render::RenderError;

#[test]
fn render_errors_say_what_failed() {
    let no_device = RenderError::NoDevice("no adapter".into());
    let readback = RenderError::Readback("map failed".into());
    assert_eq!(no_device.to_string(), "no GPU device: no adapter");
    assert_eq!(readback.to_string(), "readback failed: map failed");
    let as_error: &dyn std::error::Error = &no_device;
    assert!(as_error.source().is_none());
}
