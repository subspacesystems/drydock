// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Where a definition or material came from (its library source), and typed attributes on
//! definitions.
//!
//! Behaviour: `docs/specs/m14-format-source-attr.md`; in the native file, the `source` and
//! `attr` records (`docs/format.md`, version 10). Every change is a `MetaRecord` inside
//! `ModelRecord::Meta`, applied by `Model::apply` and undone by its inverse.

use std::collections::BTreeMap;

use crate::model::{DefinitionId, MaterialId, Model, ModelEdit, ModelError, ModelRecord};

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
    let field_is_good = |field: &str| {
        !field.is_empty() && field.len() <= MAX_SOURCE_FIELD && !field.chars().any(char::is_control)
    };
    field_is_good(&source.library) && field_is_good(&source.item) && field_is_good(&source.version)
}

/// Whether `key` can name an attribute: 1 to `MAX_ATTR_KEY` bytes, one or more segments
/// joined by single `.`; each segment starts with `a`-`z` and goes on with `a`-`z`, `0`-`9`,
/// `_` or `-`. Examples: `width`, `shop.finish`, `board.rip-width_2`.
pub fn attr_key_is_good(key: &str) -> bool {
    if key.is_empty() || key.len() > MAX_ATTR_KEY {
        return false;
    }
    key.split('.').all(|segment| {
        let mut chars = segment.chars();
        match chars.next() {
            Some(c) if c.is_ascii_lowercase() => {}
            _ => return false,
        }
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    })
}

/// Whether `value` is good: text of at most `MAX_ATTR_TEXT` bytes, or a finite number or
/// length. Booleans are always good.
pub fn attr_value_is_good(value: &AttrValue) -> bool {
    match value {
        AttrValue::Text(text) => text.len() <= MAX_ATTR_TEXT,
        AttrValue::Number(number) | AttrValue::Length(number) => number.is_finite(),
        AttrValue::Bool(_) => true,
    }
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
    SetFinish {
        definition: DefinitionId,
        from: Option<MaterialId>,
        to: Option<MaterialId>,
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
            MetaRecord::SetFinish {
                definition,
                from,
                to,
            } => MetaRecord::SetFinish {
                definition: *definition,
                from: *to,
                to: *from,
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
    finishes: BTreeMap<DefinitionId, MaterialId>,
}

impl Meta {
    /// True when there are no sources, attributes or finishes.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.attrs.is_empty() && self.finishes.is_empty()
    }
}

impl Model {
    /// The source of a definition or material; `None` when it has none or doesn't exist.
    pub fn source(&self, target: SourceTarget) -> Option<&Source> {
        self.meta().sources.get(&target)
    }

    /// Every source, ascending target (definitions first, then materials, each ascending id).
    pub fn sources(&self) -> impl Iterator<Item = (SourceTarget, &Source)> + '_ {
        self.meta()
            .sources
            .iter()
            .map(|(target, source)| (*target, source))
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
        match target {
            SourceTarget::Definition(id) => {
                if self.definition(id).is_none() {
                    return Err(ModelError::MissingDefinition(id));
                }
            }
            SourceTarget::Material(id) => {
                if self.material(id).is_none() {
                    return Err(ModelError::MissingMaterial(id));
                }
            }
        }
        if let Some(source) = &source
            && !source_is_good(source)
        {
            return Err(ModelError::BadSource);
        }
        let from = self.source(target).cloned();
        if from.as_ref() == source.as_ref() {
            return Ok(());
        }
        let record = ModelRecord::Meta(MetaRecord::SetSource {
            target,
            from,
            to: source,
        });
        self.apply(&record)?;
        log.records.push(record);
        Ok(())
    }

    /// The attribute `key` of the definition; `None` when unset or the definition doesn't
    /// exist.
    pub fn attr(&self, definition: DefinitionId, key: &str) -> Option<&AttrValue> {
        self.meta().attrs.get(&definition)?.get(key)
    }

    /// The definition's attributes in ascending key order (byte order); empty when it has
    /// none or doesn't exist.
    pub fn attrs(&self, definition: DefinitionId) -> impl Iterator<Item = (&str, &AttrValue)> + '_ {
        self.meta()
            .attrs
            .get(&definition)
            .into_iter()
            .flat_map(|attrs| attrs.iter().map(|(key, value)| (key.as_str(), value)))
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
        if self.definition(definition).is_none() {
            return Err(ModelError::MissingDefinition(definition));
        }
        if !attr_key_is_good(key) {
            return Err(ModelError::BadAttrKey);
        }
        if !attr_value_is_good(&value) {
            return Err(ModelError::BadAttrValue);
        }
        let from = self.attr(definition, key).cloned();
        if from.as_ref() == Some(&value) {
            return Ok(());
        }
        let record = ModelRecord::Meta(MetaRecord::SetAttr {
            definition,
            key: key.to_string(),
            from,
            to: Some(value),
        });
        self.apply(&record)?;
        log.records.push(record);
        Ok(())
    }

    /// Remove the attribute as one record in `log`; returns the old value. `Ok(None)` and
    /// nothing appended when it isn't set. Errors: `MissingDefinition`.
    pub fn remove_attr(
        &mut self,
        definition: DefinitionId,
        key: &str,
        log: &mut ModelEdit,
    ) -> Result<Option<AttrValue>, ModelError> {
        if self.definition(definition).is_none() {
            return Err(ModelError::MissingDefinition(definition));
        }
        let Some(from) = self.attr(definition, key).cloned() else {
            return Ok(None);
        };
        let record = ModelRecord::Meta(MetaRecord::SetAttr {
            definition,
            key: key.to_string(),
            from: Some(from.clone()),
            to: None,
        });
        self.apply(&record)?;
        log.records.push(record);
        Ok(Some(from))
    }

    /// The material new instances of `definition` are placed with (a library item's default
    /// finish). Behaviour: `docs/specs/m22-library-instance-material.md`.
    pub fn finish(&self, definition: DefinitionId) -> Option<MaterialId> {
        self.meta().finishes.get(&definition).copied()
    }

    /// Set (`Some`) or remove (`None`) the finish of `definition` as one record in `log`.
    /// Nothing is appended when it is unchanged. Errors (nothing changes):
    /// `MissingDefinition`, `MissingMaterial`.
    pub fn set_finish(
        &mut self,
        definition: DefinitionId,
        material: Option<MaterialId>,
        log: &mut ModelEdit,
    ) -> Result<(), ModelError> {
        if self.definition(definition).is_none() {
            return Err(ModelError::MissingDefinition(definition));
        }
        if let Some(material) = material
            && self.material(material).is_none()
        {
            return Err(ModelError::MissingMaterial(material));
        }
        let from = self.finish(definition);
        if from == material {
            return Ok(());
        }
        let record = ModelRecord::Meta(MetaRecord::SetFinish {
            definition,
            from,
            to: material,
        });
        self.apply(&record)?;
        log.records.push(record);
        Ok(())
    }

    /// Apply one `MetaRecord` (called by `Model::apply`). On error, nothing changes.
    pub(crate) fn apply_meta_record(&mut self, record: &MetaRecord) -> Result<(), ModelError> {
        match record {
            MetaRecord::SetSource { target, from, to } => {
                match target {
                    SourceTarget::Definition(id) => {
                        if self.definition(*id).is_none() {
                            return Err(ModelError::MissingDefinition(*id));
                        }
                    }
                    SourceTarget::Material(id) => {
                        if self.material(*id).is_none() {
                            return Err(ModelError::MissingMaterial(*id));
                        }
                    }
                }
                if let Some(source) = to
                    && !source_is_good(source)
                {
                    return Err(ModelError::BadSource);
                }
                let stored = self.source(*target).cloned();
                if stored.as_ref() != from.as_ref() {
                    return Err(ModelError::Mismatch);
                }
                match to {
                    Some(source) => {
                        self.meta_mut().sources.insert(*target, source.clone());
                    }
                    None => {
                        self.meta_mut().sources.remove(target);
                    }
                }
                Ok(())
            }
            MetaRecord::SetAttr {
                definition,
                key,
                from,
                to,
            } => {
                if self.definition(*definition).is_none() {
                    return Err(ModelError::MissingDefinition(*definition));
                }
                if !attr_key_is_good(key) {
                    return Err(ModelError::BadAttrKey);
                }
                if let Some(value) = to
                    && !attr_value_is_good(value)
                {
                    return Err(ModelError::BadAttrValue);
                }
                let stored = self.attr(*definition, key).cloned();
                if stored.as_ref() != from.as_ref() {
                    return Err(ModelError::Mismatch);
                }
                match to {
                    Some(value) => {
                        self.meta_mut()
                            .attrs
                            .entry(*definition)
                            .or_default()
                            .insert(key.clone(), value.clone());
                    }
                    None => {
                        let meta = self.meta_mut();
                        if let Some(attrs) = meta.attrs.get_mut(definition) {
                            attrs.remove(key);
                            if attrs.is_empty() {
                                meta.attrs.remove(definition);
                            }
                        }
                    }
                }
                Ok(())
            }
            MetaRecord::SetFinish {
                definition,
                from,
                to,
            } => {
                if self.definition(*definition).is_none() {
                    return Err(ModelError::MissingDefinition(*definition));
                }
                if let Some(material) = to
                    && self.material(*material).is_none()
                {
                    return Err(ModelError::MissingMaterial(*material));
                }
                let stored = self.finish(*definition);
                if stored != *from {
                    return Err(ModelError::Mismatch);
                }
                match to {
                    Some(material) => {
                        self.meta_mut().finishes.insert(*definition, *material);
                    }
                    None => {
                        self.meta_mut().finishes.remove(definition);
                    }
                }
                Ok(())
            }
        }
    }
}
