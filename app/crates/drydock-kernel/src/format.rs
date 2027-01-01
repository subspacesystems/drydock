// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The native model file: a versioned text format, read and written exactly.
//!
//! Format: `docs/format.md`. Behaviour: `docs/specs/m1-format.md`. The reader builds the
//! model through `Model::apply`, so a file can only name things that already exist.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use glam::{DMat4, DVec2};

use crate::background::Background;
use crate::board::{BoardParams, EndCut, PanelParams, PartParams};
use crate::curve::Curve;
use crate::meta::{AttrValue, MetaRecord, Source, SourceTarget};
use crate::model::{
    Body, BodyId, DefinitionId, DefinitionInfo, FaceMaterials, Instance, InstanceId, Material,
    MaterialId, Model, ModelError, ModelRecord, Texture, TextureBlob,
};
use crate::paint::Side;
use crate::stock_items::{Grain, StockId, StockItem, StockKind, StockRecord};
use crate::sun::{Geolocation, LocalTime, ShadowSettings};
use crate::tags::{Tag, TagId, TagRecord};
use crate::tape::{Guide, GuideId};
use crate::topology::{
    CurveId, Edge, EdgeId, EdgeUse, Face, FaceId, Loop, Record, TopoError, Vertex, VertexId,
};
use crate::units::{LengthFormat, Unit};

/// The version this code writes, and the newest it reads.
pub const FORMAT_VERSION: u32 = 13;

/// Why a model can't be written. Nothing was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// A coordinate, color or transform entry is NaN or infinite.
    NonFinite,
}

/// Why a file's text can't be read, and the 1-based line where that was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    pub line: usize,
    pub kind: ReadErrorKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadErrorKind {
    /// The first line isn't `drydock-model <version>` or the older `modeler-model <version>`.
    NotAModelFile,
    /// The header names a version this reader doesn't know.
    UnsupportedVersion(u32),
    /// The line's first token isn't a known record name.
    UnknownRecord,
    /// Wrong number of tokens, a malformed number, string or edge use, or a non-finite number.
    BadField,
    /// A vertex, edge, face, paint or instance record before any `body` record.
    NoBody,
    /// A second `body` record for the same body.
    DuplicateBody,
    /// The record is well formed but the model refused it.
    Rejected(ModelError),
    /// The text ended without an `end` record.
    MissingEnd,
    /// Something other than blank lines after `end`.
    TrailingData,
}

/// Why `save` or `load` failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileError {
    Io {
        kind: std::io::ErrorKind,
        message: String,
    },
    /// The file isn't valid UTF-8.
    NotUtf8,
    Read(ReadError),
    Write(WriteError),
}

fn check_finite(value: f64) -> Result<(), WriteError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(WriteError::NonFinite)
    }
}

fn push_quoted(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_edge_use(out: &mut String, use_: EdgeUse) {
    out.push(if use_.reversed { '-' } else { '+' });
    out.push_str(&use_.edge.0.to_string());
}

fn write_source(out: &mut String, source: &Source) {
    push_quoted(out, &source.library);
    out.push(' ');
    push_quoted(out, &source.item);
    out.push(' ');
    push_quoted(out, &source.version);
    out.push('\n');
}

fn grain_word(grain: Grain) -> &'static str {
    match grain {
        Grain::Length => "length",
        Grain::Width => "width",
        Grain::None => "none",
    }
}

fn parse_grain(token: &Token) -> Result<Grain, ReadErrorKind> {
    match bare(token)? {
        "length" => Ok(Grain::Length),
        "width" => Ok(Grain::Width),
        "none" => Ok(Grain::None),
        _ => Err(ReadErrorKind::BadField),
    }
}

fn push_optional_id(out: &mut String, id: Option<u64>) {
    match id {
        Some(id) => out.push_str(&id.to_string()),
        None => out.push('-'),
    }
}

fn write_body(out: &mut String, id: BodyId, body: &Body) -> Result<(), WriteError> {
    match id {
        BodyId::Root => out.push_str("body root\n"),
        BodyId::Definition(definition) => {
            out.push_str(&format!("body {}\n", definition.0));
        }
    }

    for (vid, vertex) in body.geometry().vertices() {
        let p = vertex.position;
        check_finite(p.x)?;
        check_finite(p.y)?;
        check_finite(p.z)?;
        out.push_str(&format!("vertex {} {} {} {}\n", vid.0, p.x, p.y, p.z));
    }

    for (eid, edge) in body.geometry().edges() {
        out.push_str(&format!(
            "edge {} {} {}\n",
            eid.0, edge.ends[0].0, edge.ends[1].0
        ));
    }

    for (fid, face) in body.geometry().faces() {
        out.push_str(&format!("face {}", fid.0));
        for use_ in &face.outer.uses {
            out.push(' ');
            push_edge_use(out, *use_);
        }
        for inner in &face.inner {
            out.push_str(" |");
            for use_ in &inner.uses {
                out.push(' ');
                push_edge_use(out, *use_);
            }
        }
        out.push('\n');
    }

    for (cid, curve) in body.geometry().curves() {
        for value in [
            curve.center.x,
            curve.center.y,
            curve.center.z,
            curve.normal.x,
            curve.normal.y,
            curve.normal.z,
            curve.x_axis.x,
            curve.x_axis.y,
            curve.x_axis.z,
            curve.radius,
            curve.start,
            curve.end,
        ] {
            check_finite(value)?;
        }
        out.push_str(&format!(
            "curve {} {} {} {} {} {} {} {} {} {} {} {} {}",
            cid.0,
            curve.center.x,
            curve.center.y,
            curve.center.z,
            curve.normal.x,
            curve.normal.y,
            curve.normal.z,
            curve.x_axis.x,
            curve.x_axis.y,
            curve.x_axis.z,
            curve.radius,
            curve.start,
            curve.end
        ));
        for vertex in &curve.vertices {
            out.push(' ');
            out.push_str(&vertex.0.to_string());
        }
        out.push('\n');
    }

    for (fid, materials) in body.face_material_entries() {
        if body.geometry().face(fid).is_none() {
            continue;
        }
        if materials.front.is_none() && materials.back.is_none() {
            continue;
        }
        out.push_str(&format!("paint {}", fid.0));
        out.push(' ');
        push_optional_id(out, materials.front.map(|m| m.0));
        out.push(' ');
        push_optional_id(out, materials.back.map(|m| m.0));
        out.push('\n');
    }

    for (fid, materials) in body.face_material_entries() {
        if body.geometry().face(fid).is_none() {
            continue;
        }
        for (side, map) in [("front", materials.front_map), ("back", materials.back_map)] {
            let Some(map) = map else {
                continue;
            };
            for value in map.u.to_array().into_iter().chain(map.v.to_array()) {
                check_finite(value)?;
            }
            out.push_str(&format!(
                "texmap {} {} {} {} {} {} {} {} {} {}\n",
                fid.0, side, map.u.x, map.u.y, map.u.z, map.u.w, map.v.x, map.v.y, map.v.z, map.v.w
            ));
        }
    }

    for (iid, instance) in body.instances() {
        let cols = instance.transform.to_cols_array();
        for value in cols {
            check_finite(value)?;
        }
        out.push_str(&format!("instance {} {} ", iid.0, instance.definition.0));
        push_optional_id(out, instance.material.map(|m| m.0));
        for value in cols {
            out.push(' ');
            out.push_str(&value.to_string());
        }
        out.push(' ');
        push_quoted(out, &instance.name);
        out.push('\n');
    }

    for (gid, guide) in body.guides().iter() {
        match guide {
            Guide::Line { point, dir } => {
                check_finite(point.x)?;
                check_finite(point.y)?;
                check_finite(point.z)?;
                check_finite(dir.x)?;
                check_finite(dir.y)?;
                check_finite(dir.z)?;
                out.push_str(&format!(
                    "guide {} line {} {} {} {} {} {}\n",
                    gid.0, point.x, point.y, point.z, dir.x, dir.y, dir.z
                ));
            }
            Guide::Point(point) => {
                check_finite(point.x)?;
                check_finite(point.y)?;
                check_finite(point.z)?;
                out.push_str(&format!(
                    "guide {} point {} {} {}\n",
                    gid.0, point.x, point.y, point.z
                ));
            }
        }
    }

    Ok(())
}

/// The model as file text.
pub fn to_text(model: &Model) -> Result<String, WriteError> {
    let bodies = || {
        std::iter::once(model.root()).chain(
            model
                .definitions()
                .filter_map(|(id, _)| model.body(BodyId::Definition(id))),
        )
    };
    let needs_three = model.materials().any(|(_, material)| {
        material
            .texture
            .as_ref()
            .is_some_and(|texture| texture.size != DVec2::ONE)
    }) || bodies().any(|body| {
        body.face_material_entries().any(|(face, materials)| {
            body.geometry().face(face).is_some()
                && (materials.front_map.is_some() || materials.back_map.is_some())
        })
    });
    let has_guides = bodies().any(|body| !body.guides().is_empty());
    let has_settings = model.geolocation() != Geolocation::default()
        || model.shadow_settings() != ShadowSettings::default();
    let has_units = model.length_format() != LengthFormat::default();
    let has_curves = bodies().any(|body| body.geometry().curve_count() > 0);
    let has_tags = !model.tags().is_empty();
    let has_background = model.background() != Background::default();
    let has_meta = !model.meta().is_empty();
    let has_stock = model.stock_items().next().is_some();
    let has_profile = model.stock_items().any(|(_, item)| item.profile.is_some());
    let has_finish = model
        .definitions()
        .any(|(id, _)| model.finish(id).is_some());
    let has_library_texture = model.materials().any(|(_, material)| {
        material
            .texture
            .as_ref()
            .is_some_and(|texture| texture.blob.is_some())
    });
    let version = if has_finish {
        13
    } else if has_profile {
        12
    } else if has_library_texture {
        11
    } else if has_meta || has_stock {
        10
    } else if has_background {
        8
    } else if has_tags {
        7
    } else if has_curves {
        6
    } else if has_units {
        5
    } else if has_settings {
        4
    } else if needs_three {
        3
    } else if has_guides {
        2
    } else {
        1
    };
    let mut out = String::new();
    out.push_str(&format!("drydock-model {version}\n"));

    if model.geolocation() != Geolocation::default() {
        let g = model.geolocation();
        check_finite(g.latitude)?;
        check_finite(g.longitude)?;
        check_finite(g.north_angle)?;
        check_finite(g.utc_offset)?;
        out.push_str(&format!(
            "geolocation {} {} {} {}\n",
            g.latitude, g.longitude, g.north_angle, g.utc_offset
        ));
    }
    if model.shadow_settings() != ShadowSettings::default() {
        let s = model.shadow_settings();
        check_finite(s.light)?;
        check_finite(s.dark)?;
        let flag = |on: bool| if on { "on" } else { "off" };
        out.push_str(&format!(
            "sun {} {} {} {} {} {} {} {} {} {}\n",
            s.time.year,
            s.time.month,
            s.time.day,
            s.time.hour,
            s.time.minute,
            flag(s.shadows),
            flag(s.sun_shading),
            s.light,
            s.dark,
            flag(s.on_ground)
        ));
    }

    if has_units {
        match model.length_format() {
            LengthFormat::Decimal { unit, decimals } => {
                let unit = match unit {
                    Unit::Millimeter => "mm",
                    Unit::Centimeter => "cm",
                    Unit::Meter => "m",
                    Unit::Inch => "in",
                    Unit::Foot => "ft",
                };
                out.push_str(&format!("units decimal {unit} {decimals}\n"));
            }
            LengthFormat::Architectural { denominator } => {
                out.push_str(&format!("units architectural {denominator}\n"));
            }
        }
    }

    if has_background {
        let b = model.background();
        let flag = |on: bool| if on { "on" } else { "off" };
        out.push_str(&format!(
            "background {} {} {} {} {} {} {} {} {} {} {}\n",
            b.color[0],
            b.color[1],
            b.color[2],
            flag(b.sky),
            b.sky_color[0],
            b.sky_color[1],
            b.sky_color[2],
            flag(b.ground),
            b.ground_color[0],
            b.ground_color[1],
            b.ground_color[2]
        ));
    }

    for (id, material) in model.materials() {
        for component in material.color {
            check_finite(component as f64)?;
        }
        out.push_str(&format!(
            "material {} {} {} {} {} ",
            id.0, material.color[0], material.color[1], material.color[2], material.color[3]
        ));
        push_quoted(&mut out, &material.name);
        out.push(' ');
        match &material.texture {
            Some(texture) => {
                check_finite(texture.size.x)?;
                check_finite(texture.size.y)?;
                if let Some(blob) = &texture.blob {
                    out.push_str("library ");
                    push_quoted(&mut out, &blob.sha256);
                    out.push(' ');
                    push_quoted(&mut out, &blob.file);
                } else {
                    push_quoted(&mut out, &texture.path);
                }
                if version >= 3 {
                    out.push(' ');
                    out.push_str(&texture.size.x.to_string());
                    out.push(' ');
                    out.push_str(&texture.size.y.to_string());
                }
            }
            None => out.push('-'),
        }
        out.push('\n');
        if let Some(source) = model.source(SourceTarget::Material(id)) {
            out.push_str(&format!("source material {} ", id.0));
            write_source(&mut out, source);
        }
    }

    for (id, item) in model.stock_items() {
        check_finite(item.thickness)?;
        out.push_str(&format!("stockitem {} ", id.0));
        match &item.kind {
            StockKind::Board { width, lengths } => {
                check_finite(*width)?;
                out.push_str(&format!(
                    "board {} {} {} ",
                    item.thickness,
                    width,
                    grain_word(item.grain)
                ));
                push_optional_id(&mut out, item.material.map(|material| material.0));
                out.push(' ');
                push_quoted(&mut out, &item.name);
                out.push(' ');
                push_quoted(&mut out, &item.nominal);
                for length in lengths {
                    check_finite(*length)?;
                    out.push(' ');
                    out.push_str(&length.to_string());
                }
            }
            StockKind::Sheet { length, width } => {
                check_finite(*length)?;
                check_finite(*width)?;
                out.push_str(&format!(
                    "sheet {} {} {} {} ",
                    item.thickness,
                    length,
                    width,
                    grain_word(item.grain)
                ));
                push_optional_id(&mut out, item.material.map(|material| material.0));
                out.push(' ');
                push_quoted(&mut out, &item.name);
                out.push(' ');
                push_quoted(&mut out, &item.nominal);
            }
        }
        out.push('\n');
        if let Some(source) = &item.source {
            out.push_str(&format!("source stock {} ", id.0));
            write_source(&mut out, source);
        }
        if let Some(profile) = &item.profile {
            out.push_str(&format!("stockprofile {} ", id.0));
            for (index, point) in profile.iter().enumerate() {
                check_finite(point.x)?;
                check_finite(point.y)?;
                if index > 0 {
                    out.push(' ');
                }
                out.push_str(&format!("{} {}", point.x, point.y));
            }
            out.push('\n');
        }
    }

    for (id, info) in model.definitions() {
        out.push_str(&format!(
            "definition {} {} ",
            id.0,
            if info.group { "group" } else { "component" }
        ));
        push_quoted(&mut out, &info.name);
        out.push('\n');
        if let Some(source) = model.source(SourceTarget::Definition(id)) {
            out.push_str(&format!("source definition {} ", id.0));
            write_source(&mut out, source);
        }
        for (key, value) in model.attrs(id) {
            out.push_str(&format!("attr {} ", id.0));
            push_quoted(&mut out, key);
            out.push(' ');
            match value {
                AttrValue::Text(text) => {
                    out.push_str("text ");
                    push_quoted(&mut out, text);
                }
                AttrValue::Number(number) => {
                    check_finite(*number)?;
                    out.push_str(&format!("number {number}"));
                }
                AttrValue::Length(number) => {
                    check_finite(*number)?;
                    out.push_str(&format!("length {number}"));
                }
                AttrValue::Bool(value) => {
                    out.push_str(if *value { "bool on" } else { "bool off" });
                }
            }
            out.push('\n');
        }
        if let Some(stock) = model.made_from(id) {
            out.push_str(&format!("madefrom {} {}\n", id.0, stock.0));
        }
        if let Some(params) = model.board_params(id) {
            match params {
                PartParams::Board(BoardParams {
                    stock,
                    length,
                    rip,
                    planed,
                    ends,
                }) => {
                    check_finite(*length)?;
                    if let Some(rip) = rip {
                        check_finite(*rip)?;
                    }
                    if let Some(planed) = planed {
                        check_finite(*planed)?;
                    }
                    let optional = |value: Option<f64>| {
                        value.map_or_else(|| "-".to_string(), |value| value.to_string())
                    };
                    out.push_str(&format!(
                        "board {} {} {} {} {}",
                        id.0,
                        stock.0,
                        length,
                        optional(*rip),
                        optional(*planed)
                    ));
                    if ends.iter().any(|cut| !cut.is_square()) {
                        for cut in ends {
                            check_finite(cut.miter)?;
                            check_finite(cut.bevel)?;
                            out.push_str(&format!(" {} {}", cut.miter, cut.bevel));
                        }
                    }
                    out.push('\n');
                }
                PartParams::Panel(PanelParams {
                    stock,
                    length,
                    width,
                }) => {
                    check_finite(*length)?;
                    check_finite(*width)?;
                    out.push_str(&format!(
                        "panel {} {} {} {}\n",
                        id.0, stock.0, length, width
                    ));
                }
            }
        }
        if let Some(material) = model.finish(id) {
            out.push_str(&format!("finish {} {}\n", id.0, material.0));
        }
    }

    for (id, tag) in model.tags().iter() {
        out.push_str(&format!(
            "tag {} {} ",
            id.0,
            if tag.visible { "on" } else { "off" }
        ));
        push_quoted(&mut out, &tag.name);
        out.push('\n');
    }

    write_body(&mut out, BodyId::Root, model.root())?;
    for (id, _) in model.definitions() {
        let body = model
            .body(BodyId::Definition(id))
            .expect("definition bodies always exist");
        write_body(&mut out, BodyId::Definition(id), body)?;
    }

    for (instance, tag) in model.tags().assignments() {
        out.push_str(&format!("tagged {} {}\n", instance.0, tag.0));
    }

    out.push_str("end\n");
    Ok(out)
}

enum Token {
    Bare(String),
    Quoted(String),
}

fn tokenize(line: &str) -> Result<Vec<Token>, ReadErrorKind> {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut i = 0;
    let mut tokens = Vec::new();

    loop {
        while i < n && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        if i >= n {
            break;
        }

        if chars[i] == '"' {
            i += 1;
            let mut text = String::new();
            loop {
                if i >= n {
                    return Err(ReadErrorKind::BadField);
                }
                let c = chars[i];
                if c == '"' {
                    i += 1;
                    if i < n && chars[i] != ' ' && chars[i] != '\t' {
                        return Err(ReadErrorKind::BadField);
                    }
                    break;
                }
                if c == '\\' {
                    i += 1;
                    if i >= n {
                        return Err(ReadErrorKind::BadField);
                    }
                    match chars[i] {
                        '\\' => text.push('\\'),
                        '"' => text.push('"'),
                        'n' => text.push('\n'),
                        'r' => text.push('\r'),
                        't' => text.push('\t'),
                        'u' => {
                            i += 1;
                            if i >= n || chars[i] != '{' {
                                return Err(ReadErrorKind::BadField);
                            }
                            i += 1;
                            let start = i;
                            while i < n && chars[i].is_ascii_hexdigit() {
                                i += 1;
                            }
                            let digits = i - start;
                            if !(1..=6).contains(&digits) || i >= n || chars[i] != '}' {
                                return Err(ReadErrorKind::BadField);
                            }
                            let hex: String = chars[start..i].iter().collect();
                            let code = u32::from_str_radix(&hex, 16)
                                .map_err(|_| ReadErrorKind::BadField)?;
                            let c = char::from_u32(code).ok_or(ReadErrorKind::BadField)?;
                            text.push(c);
                        }
                        _ => return Err(ReadErrorKind::BadField),
                    }
                    i += 1;
                } else {
                    text.push(c);
                    i += 1;
                }
            }
            tokens.push(Token::Quoted(text));
        } else {
            let start = i;
            while i < n && chars[i] != ' ' && chars[i] != '\t' {
                if chars[i] == '"' {
                    return Err(ReadErrorKind::BadField);
                }
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            tokens.push(Token::Bare(text));
        }
    }

    Ok(tokens)
}

fn expect_count(tokens: &[Token], count: usize) -> Result<(), ReadErrorKind> {
    if tokens.len() == count {
        Ok(())
    } else {
        Err(ReadErrorKind::BadField)
    }
}

fn bare(token: &Token) -> Result<&str, ReadErrorKind> {
    match token {
        Token::Bare(text) => Ok(text),
        Token::Quoted(_) => Err(ReadErrorKind::BadField),
    }
}

fn quoted(token: &Token) -> Result<&str, ReadErrorKind> {
    match token {
        Token::Quoted(text) => Ok(text),
        Token::Bare(_) => Err(ReadErrorKind::BadField),
    }
}

fn parse_u64(token: &Token) -> Result<u64, ReadErrorKind> {
    bare(token)?
        .parse::<u64>()
        .map_err(|_| ReadErrorKind::BadField)
}

fn parse_f64(token: &Token) -> Result<f64, ReadErrorKind> {
    let value = bare(token)?
        .parse::<f64>()
        .map_err(|_| ReadErrorKind::BadField)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(ReadErrorKind::BadField)
    }
}

fn parse_f32(token: &Token) -> Result<f32, ReadErrorKind> {
    let value = bare(token)?
        .parse::<f32>()
        .map_err(|_| ReadErrorKind::BadField)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(ReadErrorKind::BadField)
    }
}

fn parse_i32(token: &Token) -> Result<i32, ReadErrorKind> {
    bare(token)?
        .parse::<i32>()
        .map_err(|_| ReadErrorKind::BadField)
}

fn parse_u32(token: &Token) -> Result<u32, ReadErrorKind> {
    bare(token)?
        .parse::<u32>()
        .map_err(|_| ReadErrorKind::BadField)
}

fn parse_flag(token: &Token) -> Result<bool, ReadErrorKind> {
    match bare(token)? {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(ReadErrorKind::BadField),
    }
}

fn parse_optional_id(token: &Token) -> Result<Option<u64>, ReadErrorKind> {
    match bare(token)? {
        "-" => Ok(None),
        text => text
            .parse::<u64>()
            .map(Some)
            .map_err(|_| ReadErrorKind::BadField),
    }
}

fn parse_optional_real(token: &Token) -> Result<Option<f64>, ReadErrorKind> {
    match bare(token)? {
        "-" => Ok(None),
        _ => parse_f64(token).map(Some),
    }
}

fn parse_edge_use(token: &Token) -> Result<EdgeUse, ReadErrorKind> {
    let text = bare(token)?;
    let (reversed, digits) = match text.as_bytes().first() {
        Some(b'+') => (false, &text[1..]),
        Some(b'-') => (true, &text[1..]),
        _ => return Err(ReadErrorKind::BadField),
    };
    let edge = digits.parse::<u64>().map_err(|_| ReadErrorKind::BadField)?;
    Ok(EdgeUse {
        edge: EdgeId(edge),
        reversed,
    })
}

fn rejected(error: ModelError) -> ReadErrorKind {
    ReadErrorKind::Rejected(error)
}

/// The state shared between the lines of one file: the model being built, the header's
/// version, and the sets the record readers consult.
struct Reader {
    model: Model,
    version: u32,
    current: Option<BodyId>,
    seen: BTreeSet<BodyId>,
    settings_seen: BTreeSet<&'static str>,
    stock_seen: BTreeSet<MaterialId>,
}

impl Reader {
    /// A record this version doesn't know yet is an unknown record.
    fn check_version(&self, minimum: u32) -> Result<(), ReadErrorKind> {
        if self.version < minimum {
            Err(ReadErrorKind::UnknownRecord)
        } else {
            Ok(())
        }
    }

    /// A settings record may only appear once.
    fn settings_once(&mut self, name: &'static str) -> Result<(), ReadErrorKind> {
        if !self.settings_seen.insert(name) {
            Err(ReadErrorKind::BadField)
        } else {
            Ok(())
        }
    }

    fn read_end(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        expect_count(tokens, 1)?;
        Ok(true)
    }

    fn read_material(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        if self.version >= 3 {
            let library_ok = self.version >= 11 && tokens.len() == 12;
            if tokens.len() != 8 && tokens.len() != 10 && !library_ok {
                return Err(ReadErrorKind::BadField);
            }
        } else {
            expect_count(tokens, 8)?;
        }
        let id = MaterialId(parse_u64(&tokens[1])?);
        let color = [
            parse_f32(&tokens[2])?,
            parse_f32(&tokens[3])?,
            parse_f32(&tokens[4])?,
            parse_f32(&tokens[5])?,
        ];
        let name = quoted(&tokens[6])?.to_string();
        let texture = if self.version >= 3 {
            match (&tokens[7], tokens.len()) {
                (Token::Quoted(path), 10) => Some(Texture::new(
                    path,
                    DVec2::new(parse_f64(&tokens[8])?, parse_f64(&tokens[9])?),
                )),
                (Token::Bare(text), 8) if text == "-" => None,
                (Token::Bare(text), 12) if text == "library" && self.version >= 11 => {
                    let blob = TextureBlob::new(quoted(&tokens[8])?, quoted(&tokens[9])?);
                    if !blob.is_good() {
                        return Err(ReadErrorKind::BadField);
                    }
                    let size = DVec2::new(parse_f64(&tokens[10])?, parse_f64(&tokens[11])?);
                    Some(Texture::library(blob, size))
                }
                _ => return Err(ReadErrorKind::BadField),
            }
        } else {
            match &tokens[7] {
                Token::Quoted(path) => Some(Texture::from(path.as_str())),
                Token::Bare(text) if text == "-" => None,
                Token::Bare(_) => return Err(ReadErrorKind::BadField),
            }
        };
        let material = Material {
            name,
            color,
            texture,
        };
        self.model
            .apply(&ModelRecord::AddMaterial(id, material))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_stock(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(9)?;
        expect_count(tokens, 5)?;
        let id = MaterialId(parse_u64(&tokens[1])?);
        if bare(&tokens[2])? != "sheet" {
            return Err(ReadErrorKind::BadField);
        }
        parse_f64(&tokens[3])?;
        parse_f64(&tokens[4])?;
        if self.model.material(id).is_none() {
            return Err(rejected(ModelError::MissingMaterial(id)));
        }
        if !self.stock_seen.insert(id) {
            return Err(ReadErrorKind::BadField);
        }
        Ok(false)
    }

    fn read_source(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(10)?;
        expect_count(tokens, 6)?;
        if bare(&tokens[1])? == "stock" {
            let id = StockId(parse_u64(&tokens[2])?);
            let Some(item) = self.model.stock_item(id) else {
                return Err(rejected(ModelError::MissingStock(id)));
            };
            if item.source.is_some() {
                return Err(ReadErrorKind::BadField);
            }
            let library = quoted(&tokens[3])?.to_string();
            let item_text = quoted(&tokens[4])?.to_string();
            let version_text = quoted(&tokens[5])?.to_string();
            let from = item.clone();
            let mut to = from.clone();
            to.source = Some(Source::new(&library, &item_text, &version_text));
            self.model
                .apply(&ModelRecord::Stock(StockRecord::SetStock { id, from, to }))
                .map_err(rejected)?;
            return Ok(false);
        }
        let target = match bare(&tokens[1])? {
            "definition" => SourceTarget::Definition(DefinitionId(parse_u64(&tokens[2])?)),
            "material" => SourceTarget::Material(MaterialId(parse_u64(&tokens[2])?)),
            _ => return Err(ReadErrorKind::BadField),
        };
        match target {
            SourceTarget::Definition(id) if self.model.definition(id).is_none() => {
                return Err(rejected(ModelError::MissingDefinition(id)));
            }
            SourceTarget::Material(id) if self.model.material(id).is_none() => {
                return Err(rejected(ModelError::MissingMaterial(id)));
            }
            _ => {}
        }
        if self.model.source(target).is_some() {
            return Err(ReadErrorKind::BadField);
        }
        let library = quoted(&tokens[3])?.to_string();
        let item = quoted(&tokens[4])?.to_string();
        let version_text = quoted(&tokens[5])?.to_string();
        self.model
            .apply(&ModelRecord::Meta(MetaRecord::SetSource {
                target,
                from: None,
                to: Some(Source::new(&library, &item, &version_text)),
            }))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_attr(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(10)?;
        expect_count(tokens, 5)?;
        let definition = DefinitionId(parse_u64(&tokens[1])?);
        let key = quoted(&tokens[2])?.to_string();
        let value = match bare(&tokens[3])? {
            "text" => AttrValue::Text(quoted(&tokens[4])?.to_string()),
            "number" => AttrValue::Number(parse_f64(&tokens[4])?),
            "length" => AttrValue::Length(parse_f64(&tokens[4])?),
            "bool" => AttrValue::Bool(parse_flag(&tokens[4])?),
            _ => return Err(ReadErrorKind::BadField),
        };
        if self.model.definition(definition).is_none() {
            return Err(rejected(ModelError::MissingDefinition(definition)));
        }
        if self.model.attr(definition, &key).is_some() {
            return Err(ReadErrorKind::BadField);
        }
        self.model
            .apply(&ModelRecord::Meta(MetaRecord::SetAttr {
                definition,
                key,
                from: None,
                to: Some(value),
            }))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_stockitem(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(10)?;
        if tokens.len() < 3 {
            return Err(ReadErrorKind::BadField);
        }
        let word = bare(&tokens[2])?;
        let id = StockId(parse_u64(&tokens[1])?);
        let item = match word {
            "board" => {
                if tokens.len() < 9 {
                    return Err(ReadErrorKind::BadField);
                }
                let thickness = parse_f64(&tokens[3])?;
                let width = parse_f64(&tokens[4])?;
                let grain = parse_grain(&tokens[5])?;
                let material = parse_optional_id(&tokens[6])?.map(MaterialId);
                let name = quoted(&tokens[7])?.to_string();
                let nominal = quoted(&tokens[8])?.to_string();
                let mut lengths = Vec::new();
                for token in &tokens[9..] {
                    lengths.push(parse_f64(token)?);
                }
                StockItem {
                    name,
                    nominal,
                    thickness,
                    kind: StockKind::Board { width, lengths },
                    grain,
                    material,
                    source: None,
                    profile: None,
                }
            }
            "sheet" => {
                expect_count(tokens, 10)?;
                let thickness = parse_f64(&tokens[3])?;
                let length = parse_f64(&tokens[4])?;
                let width = parse_f64(&tokens[5])?;
                let grain = parse_grain(&tokens[6])?;
                let material = parse_optional_id(&tokens[7])?.map(MaterialId);
                let name = quoted(&tokens[8])?.to_string();
                let nominal = quoted(&tokens[9])?.to_string();
                StockItem {
                    name,
                    nominal,
                    thickness,
                    kind: StockKind::Sheet { length, width },
                    grain,
                    material,
                    source: None,
                    profile: None,
                }
            }
            _ => return Err(ReadErrorKind::BadField),
        };
        self.model
            .apply(&ModelRecord::Stock(StockRecord::AddStock(id, item)))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_stockprofile(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(12)?;
        if tokens.len() < 8 {
            return Err(ReadErrorKind::BadField);
        }
        let id = StockId(parse_u64(&tokens[1])?);
        let coords = &tokens[2..];
        if !coords.len().is_multiple_of(2) {
            return Err(ReadErrorKind::BadField);
        }
        let mut points = Vec::with_capacity(coords.len() / 2);
        for pair in coords.as_chunks::<2>().0 {
            points.push(DVec2::new(parse_f64(&pair[0])?, parse_f64(&pair[1])?));
        }
        let Some(item) = self.model.stock_item(id) else {
            return Err(rejected(ModelError::MissingStock(id)));
        };
        if item.profile.is_some() {
            return Err(ReadErrorKind::BadField);
        }
        let from = item.clone();
        let mut to = from.clone();
        to.profile = Some(points);
        self.model
            .apply(&ModelRecord::Stock(StockRecord::SetStock { id, from, to }))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_finish(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(13)?;
        expect_count(tokens, 3)?;
        let definition = DefinitionId(parse_u64(&tokens[1])?);
        let material = MaterialId(parse_u64(&tokens[2])?);
        if self.model.definition(definition).is_none() {
            return Err(rejected(ModelError::MissingDefinition(definition)));
        }
        if self.model.material(material).is_none() {
            return Err(rejected(ModelError::MissingMaterial(material)));
        }
        if self.model.finish(definition).is_some() {
            return Err(ReadErrorKind::BadField);
        }
        self.model
            .apply(&ModelRecord::Meta(MetaRecord::SetFinish {
                definition,
                from: None,
                to: Some(material),
            }))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_madefrom(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(10)?;
        expect_count(tokens, 3)?;
        let definition = DefinitionId(parse_u64(&tokens[1])?);
        let stock = StockId(parse_u64(&tokens[2])?);
        if self.model.definition(definition).is_none() {
            return Err(rejected(ModelError::MissingDefinition(definition)));
        }
        if self.model.made_from(definition).is_some() {
            return Err(ReadErrorKind::BadField);
        }
        self.model
            .apply(&ModelRecord::Stock(StockRecord::SetMadeFrom {
                definition,
                from: None,
                to: Some(stock),
            }))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_board(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(10)?;
        let (definition, params) = if bare(&tokens[0])? == "board" {
            if tokens.len() != 6 && tokens.len() != 10 {
                return Err(ReadErrorKind::BadField);
            }
            let definition = DefinitionId(parse_u64(&tokens[1])?);
            let stock = StockId(parse_u64(&tokens[2])?);
            let length = parse_f64(&tokens[3])?;
            let mut params = BoardParams::new(stock, length);
            params.rip = parse_optional_real(&tokens[4])?;
            params.planed = parse_optional_real(&tokens[5])?;
            if tokens.len() == 10 {
                for (end, at) in [(0, 6), (1, 8)] {
                    params.ends[end] =
                        EndCut::new(parse_f64(&tokens[at])?, parse_f64(&tokens[at + 1])?);
                }
            }
            (definition, PartParams::Board(params))
        } else {
            expect_count(tokens, 5)?;
            let definition = DefinitionId(parse_u64(&tokens[1])?);
            let stock = StockId(parse_u64(&tokens[2])?);
            let length = parse_f64(&tokens[3])?;
            let width = parse_f64(&tokens[4])?;
            (
                definition,
                PartParams::Panel(PanelParams::new(stock, length, width)),
            )
        };
        if self.model.definition(definition).is_none() {
            return Err(rejected(ModelError::MissingDefinition(definition)));
        }
        if self.model.board_params(definition).is_some() {
            return Err(ReadErrorKind::BadField);
        }
        self.model
            .apply(&ModelRecord::Stock(StockRecord::SetBoard {
                definition,
                from: None,
                to: Some(params),
            }))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_definition(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        expect_count(tokens, 4)?;
        let id = DefinitionId(parse_u64(&tokens[1])?);
        let group = match bare(&tokens[2])? {
            "component" => false,
            "group" => true,
            _ => return Err(ReadErrorKind::BadField),
        };
        let name = quoted(&tokens[3])?.to_string();
        self.model
            .apply(&ModelRecord::AddDefinition(
                id,
                DefinitionInfo { name, group },
            ))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_body(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        expect_count(tokens, 2)?;
        let text = bare(&tokens[1])?;
        let body = if text == "root" {
            BodyId::Root
        } else {
            let id = text.parse::<u64>().map_err(|_| ReadErrorKind::BadField)?;
            BodyId::Definition(DefinitionId(id))
        };
        if !self.seen.insert(body) {
            return Err(ReadErrorKind::DuplicateBody);
        }
        if let BodyId::Definition(id) = body
            && self.model.definition(id).is_none()
        {
            return Err(rejected(ModelError::MissingBody(body)));
        }
        self.current = Some(body);
        Ok(false)
    }

    fn read_vertex(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        expect_count(tokens, 5)?;
        let id = VertexId(parse_u64(&tokens[1])?);
        let position = glam::DVec3::new(
            parse_f64(&tokens[2])?,
            parse_f64(&tokens[3])?,
            parse_f64(&tokens[4])?,
        );
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        self.model
            .apply(&ModelRecord::Geometry(
                body,
                Record::AddVertex(id, Vertex { position }),
            ))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_edge(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        expect_count(tokens, 4)?;
        let id = EdgeId(parse_u64(&tokens[1])?);
        let ends = [
            VertexId(parse_u64(&tokens[2])?),
            VertexId(parse_u64(&tokens[3])?),
        ];
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        self.model
            .apply(&ModelRecord::Geometry(
                body,
                Record::AddEdge(id, Edge { ends }),
            ))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_face(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        if tokens.len() < 2 {
            return Err(ReadErrorKind::BadField);
        }
        let id = FaceId(parse_u64(&tokens[1])?);
        let mut loops = vec![Vec::new()];
        for token in &tokens[2..] {
            let text = bare(token)?;
            if text == "|" {
                loops.push(Vec::new());
            } else {
                loops
                    .last_mut()
                    .expect("loops always has at least one")
                    .push(parse_edge_use(token)?);
            }
        }
        let outer = Loop {
            uses: loops.remove(0),
        };
        let inner = loops.into_iter().map(|uses| Loop { uses }).collect();
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        self.model
            .apply(&ModelRecord::Geometry(
                body,
                Record::AddFace(id, Face { outer, inner }),
            ))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_curve(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(6)?;
        if tokens.len() < 17 {
            return Err(ReadErrorKind::BadField);
        }
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        let id = CurveId(parse_u64(&tokens[1])?);
        let curve = Curve {
            center: glam::DVec3::new(
                parse_f64(&tokens[2])?,
                parse_f64(&tokens[3])?,
                parse_f64(&tokens[4])?,
            ),
            normal: glam::DVec3::new(
                parse_f64(&tokens[5])?,
                parse_f64(&tokens[6])?,
                parse_f64(&tokens[7])?,
            ),
            x_axis: glam::DVec3::new(
                parse_f64(&tokens[8])?,
                parse_f64(&tokens[9])?,
                parse_f64(&tokens[10])?,
            ),
            radius: parse_f64(&tokens[11])?,
            start: parse_f64(&tokens[12])?,
            end: parse_f64(&tokens[13])?,
            vertices: tokens[14..]
                .iter()
                .map(|token| parse_u64(token).map(VertexId))
                .collect::<Result<_, _>>()?,
        };
        let geometry = self
            .model
            .body(body)
            .ok_or(rejected(ModelError::MissingBody(body)))?
            .geometry();
        if let Some(vertex) = curve
            .vertices
            .iter()
            .find(|vertex| geometry.vertex(**vertex).is_none())
        {
            return Err(rejected(ModelError::Topo(TopoError::MissingVertex(
                *vertex,
            ))));
        }
        if !crate::curve::fits(geometry, &curve) {
            return Err(ReadErrorKind::BadField);
        }
        self.model
            .apply(&ModelRecord::Geometry(body, Record::AddCurve(id, curve)))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_paint(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        expect_count(tokens, 4)?;
        let face = FaceId(parse_u64(&tokens[1])?);
        let front = parse_optional_id(&tokens[2])?.map(MaterialId);
        let back = parse_optional_id(&tokens[3])?.map(MaterialId);
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        if self
            .model
            .body(body)
            .is_none_or(|b| b.geometry().face(face).is_none())
        {
            return Err(rejected(ModelError::Topo(TopoError::MissingFace(face))));
        }
        let from = self
            .model
            .body(body)
            .expect("current body exists")
            .face_materials(face);
        self.model
            .apply(&ModelRecord::SetFaceMaterials {
                body,
                face,
                from,
                to: FaceMaterials {
                    front,
                    back,
                    ..from
                },
            })
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_texmap(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(3)?;
        expect_count(tokens, 11)?;
        let face = FaceId(parse_u64(&tokens[1])?);
        let side = match bare(&tokens[2])? {
            "front" => Side::Front,
            "back" => Side::Back,
            _ => return Err(ReadErrorKind::BadField),
        };
        let u = glam::DVec4::new(
            parse_f64(&tokens[3])?,
            parse_f64(&tokens[4])?,
            parse_f64(&tokens[5])?,
            parse_f64(&tokens[6])?,
        );
        let v = glam::DVec4::new(
            parse_f64(&tokens[7])?,
            parse_f64(&tokens[8])?,
            parse_f64(&tokens[9])?,
            parse_f64(&tokens[10])?,
        );
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        if self
            .model
            .body(body)
            .is_none_or(|b| b.geometry().face(face).is_none())
        {
            return Err(rejected(ModelError::Topo(TopoError::MissingFace(face))));
        }
        let from = self
            .model
            .body(body)
            .expect("current body exists")
            .face_materials(face);
        let map = crate::texture::TextureMap { u, v };
        let to = match side {
            Side::Front => FaceMaterials {
                front_map: Some(map),
                ..from
            },
            Side::Back => FaceMaterials {
                back_map: Some(map),
                ..from
            },
        };
        self.model
            .apply(&ModelRecord::SetFaceMaterials {
                body,
                face,
                from,
                to,
            })
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_instance(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        expect_count(tokens, 21)?;
        let id = InstanceId(parse_u64(&tokens[1])?);
        let definition = DefinitionId(parse_u64(&tokens[2])?);
        let material = parse_optional_id(&tokens[3])?.map(MaterialId);
        let mut cols = [0.0f64; 16];
        for (index, value) in cols.iter_mut().enumerate() {
            *value = parse_f64(&tokens[4 + index])?;
        }
        let name = quoted(&tokens[20])?.to_string();
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        let instance = Instance {
            definition,
            transform: DMat4::from_cols_array(&cols),
            name,
            material,
        };
        self.model
            .apply(&ModelRecord::AddInstance(body, id, instance))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_guide(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(2)?;
        if tokens.len() < 3 {
            return Err(ReadErrorKind::BadField);
        }
        let id = GuideId(parse_u64(&tokens[1])?);
        let kind = bare(&tokens[2])?;
        let guide = match kind {
            "line" => {
                expect_count(tokens, 9)?;
                Guide::Line {
                    point: glam::DVec3::new(
                        parse_f64(&tokens[3])?,
                        parse_f64(&tokens[4])?,
                        parse_f64(&tokens[5])?,
                    ),
                    dir: glam::DVec3::new(
                        parse_f64(&tokens[6])?,
                        parse_f64(&tokens[7])?,
                        parse_f64(&tokens[8])?,
                    ),
                }
            }
            "point" => {
                expect_count(tokens, 6)?;
                Guide::Point(glam::DVec3::new(
                    parse_f64(&tokens[3])?,
                    parse_f64(&tokens[4])?,
                    parse_f64(&tokens[5])?,
                ))
            }
            _ => return Err(ReadErrorKind::BadField),
        };
        let body = self.current.ok_or(ReadErrorKind::NoBody)?;
        self.model
            .apply(&ModelRecord::AddGuide(body, id, guide))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_tag(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(7)?;
        expect_count(tokens, 4)?;
        let id = TagId(parse_u64(&tokens[1])?);
        let visible = parse_flag(&tokens[2])?;
        let name = quoted(&tokens[3])?.to_string();
        self.model
            .apply(&ModelRecord::Tag(TagRecord::AddTag(
                id,
                Tag { name, visible },
            )))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_tagged(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(7)?;
        expect_count(tokens, 3)?;
        let instance = InstanceId(parse_u64(&tokens[1])?);
        let tag = TagId(parse_u64(&tokens[2])?);
        if self.model.instance_tag(instance).is_some() {
            return Err(ReadErrorKind::BadField);
        }
        self.model
            .apply(&ModelRecord::Tag(TagRecord::SetInstanceTag {
                instance,
                from: None,
                to: Some(tag),
            }))
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_geolocation(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(4)?;
        self.settings_once("geolocation")?;
        expect_count(tokens, 5)?;
        let geolocation = Geolocation {
            latitude: parse_f64(&tokens[1])?,
            longitude: parse_f64(&tokens[2])?,
            north_angle: parse_f64(&tokens[3])?,
            utc_offset: parse_f64(&tokens[4])?,
        };
        let from = self.model.geolocation();
        self.model
            .apply(&ModelRecord::SetGeolocation {
                from,
                to: geolocation,
            })
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_units(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(5)?;
        self.settings_once("units")?;
        let format = match tokens.get(1).map(bare).transpose()? {
            Some("decimal") => {
                expect_count(tokens, 4)?;
                let unit = match bare(&tokens[2])? {
                    "mm" => Unit::Millimeter,
                    "cm" => Unit::Centimeter,
                    "m" => Unit::Meter,
                    "in" => Unit::Inch,
                    "ft" => Unit::Foot,
                    _ => return Err(ReadErrorKind::BadField),
                };
                let decimals = parse_u64(&tokens[3])?;
                let decimals =
                    u8::try_from(decimals).map_err(|_| rejected(ModelError::BadSettings))?;
                LengthFormat::Decimal { unit, decimals }
            }
            Some("architectural") => {
                expect_count(tokens, 3)?;
                let denominator = parse_u64(&tokens[2])?;
                let denominator =
                    u8::try_from(denominator).map_err(|_| rejected(ModelError::BadSettings))?;
                LengthFormat::Architectural { denominator }
            }
            Some(_) => return Err(ReadErrorKind::BadField),
            None => return Err(ReadErrorKind::BadField),
        };
        let from = self.model.length_format();
        self.model
            .apply(&ModelRecord::SetLengthFormat { from, to: format })
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_background(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(8)?;
        self.settings_once("background")?;
        expect_count(tokens, 12)?;
        let background = Background {
            color: [
                parse_f32(&tokens[1])?,
                parse_f32(&tokens[2])?,
                parse_f32(&tokens[3])?,
            ],
            sky: parse_flag(&tokens[4])?,
            sky_color: [
                parse_f32(&tokens[5])?,
                parse_f32(&tokens[6])?,
                parse_f32(&tokens[7])?,
            ],
            ground: parse_flag(&tokens[8])?,
            ground_color: [
                parse_f32(&tokens[9])?,
                parse_f32(&tokens[10])?,
                parse_f32(&tokens[11])?,
            ],
        };
        let from = self.model.background();
        self.model
            .apply(&ModelRecord::SetBackground {
                from,
                to: background,
            })
            .map_err(rejected)?;
        Ok(false)
    }

    fn read_sun(&mut self, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
        self.check_version(4)?;
        self.settings_once("sun")?;
        expect_count(tokens, 11)?;
        let time = LocalTime {
            year: parse_i32(&tokens[1])?,
            month: parse_u32(&tokens[2])?,
            day: parse_u32(&tokens[3])?,
            hour: parse_u32(&tokens[4])?,
            minute: parse_u32(&tokens[5])?,
        };
        let settings = ShadowSettings {
            time,
            shadows: parse_flag(&tokens[6])?,
            sun_shading: parse_flag(&tokens[7])?,
            light: parse_f64(&tokens[8])?,
            dark: parse_f64(&tokens[9])?,
            on_ground: parse_flag(&tokens[10])?,
        };
        let from = self.model.shadow_settings();
        self.model
            .apply(&ModelRecord::SetShadows { from, to: settings })
            .map_err(rejected)?;
        Ok(false)
    }
}

fn apply_line(state: &mut Reader, tokens: &[Token]) -> Result<bool, ReadErrorKind> {
    let name = match tokens.first() {
        Some(Token::Bare(name)) => name.as_str(),
        _ => return Err(ReadErrorKind::UnknownRecord),
    };
    match name {
        "end" => state.read_end(tokens),
        "material" => state.read_material(tokens),
        "stock" => state.read_stock(tokens),
        "source" => state.read_source(tokens),
        "attr" => state.read_attr(tokens),
        "finish" => state.read_finish(tokens),
        "stockitem" => state.read_stockitem(tokens),
        "stockprofile" => state.read_stockprofile(tokens),
        "madefrom" => state.read_madefrom(tokens),
        "board" | "panel" => state.read_board(tokens),
        "definition" => state.read_definition(tokens),
        "body" => state.read_body(tokens),
        "vertex" => state.read_vertex(tokens),
        "edge" => state.read_edge(tokens),
        "face" => state.read_face(tokens),
        "curve" => state.read_curve(tokens),
        "paint" => state.read_paint(tokens),
        "texmap" => state.read_texmap(tokens),
        "instance" => state.read_instance(tokens),
        "guide" => state.read_guide(tokens),
        "tag" => state.read_tag(tokens),
        "tagged" => state.read_tagged(tokens),
        "geolocation" => state.read_geolocation(tokens),
        "units" => state.read_units(tokens),
        "background" => state.read_background(tokens),
        "sun" => state.read_sun(tokens),
        _ => Err(ReadErrorKind::UnknownRecord),
    }
}

fn is_blank(line: &str) -> bool {
    line.chars().all(|c| c == ' ' || c == '\t')
}

fn is_ignored(line: &str) -> bool {
    let rest = line.trim_start_matches([' ', '\t']);
    rest.is_empty() || rest.starts_with('#')
}

fn v10_library_blob(path: &str) -> Option<TextureBlob> {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    if parts.len() < 4 {
        return None;
    }
    let at = parts.len() - 4;
    if parts[at] != "library" || parts[at + 1] != "files" || parts[at + 2] != "textures" {
        return None;
    }
    let file = parts[at + 3];
    let (sha256, extension) = file.rsplit_once('.')?;
    if !matches!(extension, "png" | "jpg" | "jpeg") {
        return None;
    }
    let blob = TextureBlob::new(sha256, file);
    blob.is_good().then_some(blob)
}

fn convert_v10_library_textures(model: &mut Model) {
    let updates: Vec<_> = model
        .materials()
        .filter_map(|(id, material)| {
            model.source(SourceTarget::Material(id))?;
            let texture = material.texture.as_ref()?;
            if texture.blob.is_some() {
                return None;
            }
            let blob = v10_library_blob(&texture.path)?;
            let mut to = material.clone();
            to.texture.as_mut().unwrap().blob = Some(blob);
            Some((id, material.clone(), to))
        })
        .collect();
    for (id, from, to) in updates {
        let _ = model.apply(&ModelRecord::SetMaterial { id, from, to });
    }
}

/// Read a model from file text.
pub fn from_text(text: &str) -> Result<Model, ReadError> {
    let mut lines = text.lines().enumerate();
    let Some((_, header)) = lines.next() else {
        return Err(ReadError {
            line: 1,
            kind: ReadErrorKind::NotAModelFile,
        });
    };

    let header_tokens: Vec<&str> = header.split_whitespace().collect();
    if header_tokens.len() != 2 || !matches!(header_tokens[0], "drydock-model" | "modeler-model") {
        return Err(ReadError {
            line: 1,
            kind: ReadErrorKind::NotAModelFile,
        });
    }
    let version = header_tokens[1].parse::<u32>().map_err(|_| ReadError {
        line: 1,
        kind: ReadErrorKind::NotAModelFile,
    })?;
    if !(1..=FORMAT_VERSION).contains(&version) {
        return Err(ReadError {
            line: 1,
            kind: ReadErrorKind::UnsupportedVersion(version),
        });
    }

    let mut reader = Reader {
        model: Model::new(),
        version,
        current: None,
        seen: BTreeSet::new(),
        settings_seen: BTreeSet::new(),
        stock_seen: BTreeSet::new(),
    };
    let mut ended = false;

    for (index, line) in lines {
        let line_number = index + 1;
        if ended {
            if !is_blank(line) {
                return Err(ReadError {
                    line: line_number,
                    kind: ReadErrorKind::TrailingData,
                });
            }
            continue;
        }
        if is_ignored(line) {
            continue;
        }
        let tokens = tokenize(line).map_err(|kind| ReadError {
            line: line_number,
            kind,
        })?;
        if apply_line(&mut reader, &tokens).map_err(|kind| ReadError {
            line: line_number,
            kind,
        })? {
            ended = true;
        }
    }

    if !ended {
        return Err(ReadError {
            line: text.lines().count(),
            kind: ReadErrorKind::MissingEnd,
        });
    }

    if version == 10 {
        convert_v10_library_textures(&mut reader.model);
    }

    Ok(reader.model)
}

fn io_error(error: std::io::Error) -> FileError {
    FileError::Io {
        kind: error.kind(),
        message: error.to_string(),
    }
}

/// Write the model to `path` without ever leaving a partial file under that name.
pub fn save(model: &Model, path: &Path) -> Result<(), FileError> {
    let text = to_text(model).map_err(FileError::Write)?;

    let Some(file_name) = path.file_name() else {
        return Err(FileError::Io {
            kind: std::io::ErrorKind::InvalidInput,
            message: "path has no file name".to_string(),
        });
    };
    let mut temp_name = file_name.to_os_string();
    temp_name.push(".tmp");
    let temp = path.with_file_name(temp_name);

    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temp);
        return Err(io_error(error));
    }

    if let Err(error) = std::fs::rename(&temp, path) {
        let _ = std::fs::remove_file(&temp);
        return Err(io_error(error));
    }

    #[cfg(unix)]
    if let Some(parent) = path.parent()
        && let Ok(directory) = File::open(parent)
    {
        let _ = directory.sync_all();
    }

    Ok(())
}

/// Read a model file.
pub fn load(path: &Path) -> Result<Model, FileError> {
    let bytes = std::fs::read(path).map_err(io_error)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| FileError::NotUtf8)?;
    from_text(text).map_err(FileError::Read)
}
