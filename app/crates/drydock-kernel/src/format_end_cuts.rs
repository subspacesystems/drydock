// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The native model file with board end cuts (`docs/specs/m14-end-cuts.md`). The base module
//! reads and writes the four board angles as square; this reads and writes them.

#[path = "format.rs"]
#[allow(dead_code)]
mod base;

pub use base::{FORMAT_VERSION, FileError, ReadError, ReadErrorKind, WriteError};

use std::fs::File;
use std::io::Write;
use std::path::Path;

use crate::board::{EndCut, PartParams};
use crate::model::{DefinitionId, Model, ModelRecord};
use crate::stock_items::StockRecord;

/// The four angles of one `board` record at the line that held them.
struct Cut {
    line: usize,
    definition: u64,
    ends: [EndCut; 2],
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

fn parse_f64(token: &Token) -> Result<f64, ReadErrorKind> {
    let Token::Bare(text) = token else {
        return Err(ReadErrorKind::BadField);
    };
    let value = text.parse::<f64>().map_err(|_| ReadErrorKind::BadField)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(ReadErrorKind::BadField)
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
            c => out.push(c),
        }
    }
    out.push('"');
}

fn render(token: &Token, out: &mut String) {
    match token {
        Token::Bare(text) => out.push_str(text),
        Token::Quoted(text) => push_quoted(out, text),
    }
}

fn is_ignored(line: &str) -> bool {
    let rest = line.trim_start_matches([' ', '\t']);
    rest.is_empty() || rest.starts_with('#')
}

/// Remove the four angles from each ten-token `board` record (checking them) so the base
/// reader takes the six-token form; remember them to set on the model afterwards.
fn rewrite(text: &str) -> Result<(String, Vec<Cut>), ReadError> {
    let mut out = String::with_capacity(text.len());
    let mut cuts = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        if index == 0 || is_ignored(line) {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let tokens = tokenize(line).map_err(|kind| ReadError {
            line: line_number,
            kind,
        })?;
        let is_board = matches!(tokens.first(), Some(Token::Bare(name)) if name == "board");
        if is_board && tokens.len() == 10 {
            let angle = |token: &Token| {
                parse_f64(token).map_err(|kind| ReadError {
                    line: line_number,
                    kind,
                })
            };
            let ends = [
                EndCut::new(angle(&tokens[6])?, angle(&tokens[7])?),
                EndCut::new(angle(&tokens[8])?, angle(&tokens[9])?),
            ];
            let definition = match &tokens[1] {
                Token::Bare(text) => text.parse::<u64>().map_err(|_| ReadError {
                    line: line_number,
                    kind: ReadErrorKind::BadField,
                })?,
                Token::Quoted(_) => {
                    return Err(ReadError {
                        line: line_number,
                        kind: ReadErrorKind::BadField,
                    });
                }
            };
            for (position, token) in tokens.iter().take(6).enumerate() {
                if position > 0 {
                    out.push(' ');
                }
                render(token, &mut out);
            }
            out.push('\n');
            cuts.push(Cut {
                line: line_number,
                definition,
                ends,
            });
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    Ok((out, cuts))
}

/// Write the model to text, with a cut board's four angles after its planed value.
pub fn to_text(model: &Model) -> Result<String, WriteError> {
    let text = base::to_text(model)?;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        out.push_str(line);
        if let Some(rest) = line.strip_prefix("board ")
            && let Some(id) = rest.split_whitespace().next()
            && let Ok(id) = id.parse::<u64>()
            && let Some(PartParams::Board(board)) = model.board_params(DefinitionId(id))
            && (!board.ends[0].is_square() || !board.ends[1].is_square())
        {
            for cut in &board.ends {
                if !cut.miter.is_finite() || !cut.bevel.is_finite() {
                    return Err(WriteError::NonFinite);
                }
            }
            out.push_str(&format!(
                " {} {} {} {}",
                board.ends[0].miter, board.ends[0].bevel, board.ends[1].miter, board.ends[1].bevel
            ));
        }
        out.push('\n');
    }
    Ok(out)
}

/// Read a model from text, with the four angles of a cut board's record.
pub fn from_text(text: &str) -> Result<Model, ReadError> {
    let (rewritten, cuts) = rewrite(text)?;
    let mut model = base::from_text(&rewritten)?;
    for cut in cuts {
        let definition = DefinitionId(cut.definition);
        let Some(PartParams::Board(mut board)) = model.board_params(definition).cloned() else {
            return Err(ReadError {
                line: cut.line,
                kind: ReadErrorKind::BadField,
            });
        };
        let from = PartParams::Board(board.clone());
        board.ends = cut.ends;
        let to = PartParams::Board(board);
        model
            .apply(&ModelRecord::Stock(StockRecord::SetBoard {
                definition,
                from: Some(from),
                to: Some(to),
            }))
            .map_err(|error| ReadError {
                line: cut.line,
                kind: ReadErrorKind::Rejected(error),
            })?;
    }
    Ok(model)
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
