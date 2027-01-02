// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Erasing edges: coplanar faces on both sides of an erased edge join.
//!
//! Behaviour: `docs/specs/m23-erase-joins-faces.md`.

use std::collections::BTreeSet;

use crate::sticky::StickyError;
use crate::topology::{Context, EdgeId, Edit};

impl Context {
    /// Erase `edges` together: the result doesn't depend on their ids. Coplanar faces on both
    /// sides of an erased edge join under the id of the largest; the other faces on it go, or
    /// lose the hole it borders. End vertices left without edges go. On an error nothing
    /// changes.
    pub fn erase_edges(
        &mut self,
        edges: &BTreeSet<EdgeId>,
        log: &mut Edit,
    ) -> Result<(), StickyError> {
        // Skeleton: one after the other, which is what the spec replaces.
        for &e in edges {
            self.erase_edge(e, log)?;
        }
        Ok(())
    }
}
