//! The generic pin,net table (`.csv`, `.tsv`, `.txt`).
//!
//! The first non-empty row is the header and needs a pin column and a net
//! column; titles match in any case with the spaces around them ignored,
//! other columns are ignored.
//!
//! - Pin column, first in file order: `pin number`, `ball` and `package pin`
//!   key by the symbol pin's number ([`PinKey::Number`]), `pin name` by its
//!   name ([`PinKey::Name`]), a bare `pin` by the number and then the name
//!   ([`PinKey::Either`]).
//! - Net column, first in file order: `net`, `signal`, `net name`, `label`.
//! - The separator is a comma; when the header row has no comma, a tab, or
//!   else a semicolon. Fields follow RFC 4180: a quoted field keeps its
//!   separators, line breaks and doubled quotes; a byte-order mark and a
//!   carriage return before a line break are dropped.
//!
//! A row with an empty pin or net cell is skipped
//! ([`SkipReason::EmptyPinOrNet`]); a missing column, a file that is not
//! UTF-8 and one pin given two nets refuse the file.
//!
//! The Parameter CSV reader (`parameter_csv::records`) is comma-only and
//! reports no line numbers, and this format needs both a chosen separator
//! and the line of every row, so this module has its own small reader.

use super::{
    PinAssignment, PinFile, PinFileError, PinFormat, PinKey, SkipReason, SkippedLine, finish, text,
};

/// The accepted titles of the pin column.
pub const PIN_COLUMNS: [&str; 5] = ["pin", "pin number", "pin name", "ball", "package pin"];
/// The accepted titles of the net column.
pub const NET_COLUMNS: [&str; 4] = ["net", "signal", "net name", "label"];

#[derive(Clone, Copy)]
enum PinColumn {
    Number,
    Name,
    Either,
}

pub(super) fn parse(bytes: &[u8]) -> Result<PinFile, PinFileError> {
    let text = text(bytes)?;
    let mut records = records(text, separator(text)).into_iter();
    let (_, titles) = records.next().ok_or(PinFileError::Empty)?;
    let titles: Vec<String> = titles
        .iter()
        .map(|t| t.trim().to_ascii_lowercase())
        .collect();
    let pin_at = titles
        .iter()
        .enumerate()
        .find_map(|(at, t)| pin_column(t).map(|kind| (at, kind)));
    let net_at = titles
        .iter()
        .position(|t| NET_COLUMNS.contains(&t.as_str()));
    let (pin_at, kind) = pin_at.ok_or(PinFileError::NoPinColumn)?;
    let net_at = net_at.ok_or(PinFileError::NoNetColumn)?;
    let mut assignments = Vec::new();
    let mut skipped = Vec::new();
    for (line, cells) in records {
        let cell = |at: usize| cells.get(at).map_or("", |c| c.trim());
        let (pin, net) = (cell(pin_at), cell(net_at));
        if pin.is_empty() || net.is_empty() {
            skipped.push(SkippedLine {
                line,
                why: SkipReason::EmptyPinOrNet,
            });
            continue;
        }
        let pin = pin.to_string();
        let key = match kind {
            PinColumn::Number => PinKey::Number(pin),
            PinColumn::Name => PinKey::Name(pin),
            PinColumn::Either => PinKey::Either(pin),
        };
        assignments.push(PinAssignment {
            key,
            net: net.to_string(),
            line,
        });
    }
    finish(PinFormat::Csv, assignments, skipped)
}

fn pin_column(title: &str) -> Option<PinColumn> {
    match title {
        "pin number" | "ball" | "package pin" => Some(PinColumn::Number),
        "pin name" => Some(PinColumn::Name),
        "pin" => Some(PinColumn::Either),
        _ => None,
    }
}

/// A comma, unless the first non-empty line has none: then a tab, then a
/// semicolon.
fn separator(text: &str) -> char {
    let header = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    if header.contains(',') {
        ','
    } else if header.contains('\t') {
        '\t'
    } else if header.contains(';') {
        ';'
    } else {
        ','
    }
}

/// The records of `text` with the 1-based line each starts on; an empty line
/// is no record.
fn records(text: &str, sep: char) -> Vec<(usize, Vec<String>)> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut line = 1;
    let mut start: Option<usize> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                '\n' => {
                    line += 1;
                    field.push(c);
                }
                _ => field.push(c),
            }
            continue;
        }
        if c == '\n' {
            if let Some(first) = start.take() {
                row.push(std::mem::take(&mut field));
                rows.push((first, std::mem::take(&mut row)));
            }
            line += 1;
            continue;
        }
        if c == '\r' {
            continue;
        }
        start.get_or_insert(line);
        if c == '"' {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field));
        } else {
            field.push(c);
        }
    }
    if let Some(first) = start {
        row.push(field);
        rows.push((first, row));
    }
    rows
}
