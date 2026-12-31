// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Writes the example model of the README, `docs/examples/house.drydock`
//! (`docs/specs/m22-readme-model.md`). From `app/`:
//!
//! ```sh
//! cargo run -p drydock --example garden_workshop
//! ```

mod scene;

use std::path::Path;

fn main() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/examples/house.drydock");
    match drydock_kernel::format::save(&scene::build(), &path) {
        Ok(()) => println!("wrote {}", path.display()),
        Err(err) => {
            eprintln!("cannot write {}: {err:?}", path.display());
            std::process::exit(1);
        }
    }
}
