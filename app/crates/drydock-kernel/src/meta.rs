// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Where a definition or material came from (its library source), and typed attributes on
//! definitions.
//!
//! Behaviour: `docs/specs/m14-format-source-attr.md`; in the native file, the `source` and
//! `attr` records (`docs/format.md`, version 10). Every change is a `MetaRecord` inside
//! `ModelRecord::Meta`, applied by `Model::apply` and undone by its inverse.

use std::collections::BTreeMap;

use crate::model::{DefinitionId, MaterialId, Model, ModelEdit, ModelError};

/// Longest `Source` field, in bytes.
pub const MAX_SOURCE_FIELD: usize = 256;
/// Longest attribute key, in bytes.
pub const MAX_ATTR_KEY: usize = 64;
/// Longest `AttrValue::Text`, in bytes.
pub const MAX_ATTR_TEXT: usize = 4096;

/// The library item a definition or material was inserted from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    /// The library's stable id from the server handshake (`official` for the built-in one).
    pub library: String,
    /// The item's id in that library.
    pub item: String,
    /// The item's version, as the library names it.
    pub version: String,
}

impl Source {
    pub fn new(library: &str, item: &str, version: &str) -> Source {
        Source {
            library: library.to_string(),
            item: item.to_string(),
            version: version.to_string(),
        }
    }
}

/// What a `Source` belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SourceTarget {
    Definition(DefinitionId),
    Material(MaterialId),
}

/// A typed attribute value.
#[derive(Clone, Debug, PartialEq)]
pub enum AttrValue {
    /// Any text up to `MAX_ATTR_TEXT` bytes, empty included.
    Text(String),
    /// A finite number without a unit.
    Number(f64),
    /// A finite length in meters.
    Length(f64),
    Bool(bool),
}

/// Whether every field of `source` is good: not empty, at most `MAX_SOURCE_FIELD` bytes, and
/// no control characters (`char::is_control`).
pub fn source_is_good(source: &Source) -> bool {
    let _ = source;
    unimplemented!("m14-format-source-attr")
}

/// Whether `key` can name an attribute: 1 to `MAX_ATTR_KEY` bytes, one or more segments
/// joined by single `.`; each segment starts with `a`-`z` and goes on with `a`-`z`, `0`-`9`,
/// `_` or `-`. Examples: `width`, `shop.finish`, `board.rip-width_2`.
pub fn attr_key_is_good(key: &str) -> bool {
    let _ = key;
    unimplemented!("m14-format-source-attr")
}

/// Whether `value` is good: text of at most `MAX_ATTR_TEXT` bytes, or a finite number or
/// length. Booleans are always good.
pub fn attr_value_is_good(value: &AttrValue) -> bool {
    let _ = value;
    unimplemented!("m14-format-source-attr")
}

/// One primitive change to sources or attributes. `from` is the stored value before (`None`
/// when there was none), `to` the value after (`None` removes it).
#[derive(Clone, Debug, PartialEq)]
pub enum MetaRecord {
    SetSource {
        target: SourceTarget,
        from: Option<Source>,
        to: Option<Source>,
    },
    SetAttr {
        definition: DefinitionId,
        key: String,
        from: Option<AttrValue>,
        to: Option<AttrValue>,
    },
}

impl MetaRecord {
    /// The record that undoes this one: `from` and `to` swapped.
    pub fn inverse(&self) -> MetaRecord {
        match self {
            MetaRecord::SetSource { target, from, to } => MetaRecord::SetSource {
                target: *target,
                from: to.clone(),
                to: from.clone(),
            },
            MetaRecord::SetAttr {
                definition,
                key,
                from,
                to,
            } => MetaRecord::SetAttr {
                definition: *definition,
                key: key.clone(),
                from: to.clone(),
                to: from.clone(),
            },
        }
    }
}

/// The model's sources and attributes. Never holds an empty attribute map for a
/// definition, so two models with the same sources and attributes compare equal however
/// they got there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    sources: BTreeMap<SourceTarget, Source>,
    attrs: BTreeMap<DefinitionId, BTreeMap<String, AttrValue>>,
}

impl Meta {
    /// True when there are no sources and no attributes.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.attrs.is_empty()
    }
}

impl Model {
    /// The source of a definition or material; `None` when it has none or doesn't exist.
    pub fn source(&self, target: SourceTarget) -> Option<&Source> {
        let _ = target;
        unimplemented!("m14-format-source-attr")
    }

    /// Every source, ascending target (definitions first, then materials, each ascending id).
    #[allow(unreachable_code)]
    pub fn sources(&self) -> impl Iterator<Item = (SourceTarget, &Source)> + '_ {
        unimplemented!("m14-format-source-attr");
        std::iter::empty()
    }

    /// Set (`Some`) or remove (`None`) the source as one record in `log`. Nothing is
    /// appended when it is unchanged. Errors (nothing changes): `MissingDefinition`,
    /// `MissingMaterial`, `BadSource`.
    pub fn set_source(
        &mut self,
        target: SourceTarget,
        source: Option<Source>,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let _ = (target, source, log);
        unimplemented!("m14-format-source-attr")
    }

    /// The attribute `key` of the definition; `None` when unset or the definition doesn't
    /// exist.
    pub fn attr(&self, definition: DefinitionId, key: &str) -> Option<&AttrValue> {
        let _ = (definition, key);
        unimplemented!("m14-format-source-attr")
    }

    /// The definition's attributes in ascending key order (byte order); empty when it has
    /// none or doesn't exist.
    #[allow(unreachable_code)]
    pub fn attrs(&self, definition: DefinitionId) -> impl Iterator<Item = (&str, &AttrValue)> + '_ {
        let _ = definition;
        unimplemented!("m14-format-source-attr");
        std::iter::empty()
    }

    /// Set the attribute as one record in `log`, adding or replacing it. Nothing is appended
    /// when the stored value is equal (`==`). Errors (nothing changes): `MissingDefinition`,
    /// `BadAttrKey`, `BadAttrValue`.
    pub fn set_attr(
        &mut self,
        definition: DefinitionId,
        key: &str,
        value: AttrValue,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        let _ = (definition, key, value, log);
        unimplemented!("m14-format-source-attr")
    }

    /// Remove the attribute as one record in `log`; returns the old value. `Ok(None)` and
    /// nothing appended when it isn't set. Errors: `MissingDefinition`.
    pub fn remove_attr(
        &mut self,
        definition: DefinitionId,
        key: &str,
        log: &mut ModelEdit,
    ) -> Result<Option<AttrValue>, ModelError> {
        let _ = (definition, key, log);
        unimplemented!("m14-format-source-attr")
    }

    /// Apply one `MetaRecord` (called by `Model::apply`). On error, nothing changes.
    pub(crate) fn apply_meta_record(&mut self, record: &MetaRecord) -> Result<(), ModelError> {
        let _ = record;
        unimplemented!("m14-format-source-attr")
    }
}
