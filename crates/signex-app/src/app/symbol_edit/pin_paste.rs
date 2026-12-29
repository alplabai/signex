//! Pin rows pasted as text (mockup row 122b): how a datasheet's columns are
//! read, what a paste would do, and the paste itself. The Pin table's Paste
//! rows box and `edit_symbol_pins` read and apply with the same functions.

use signex_library::{PinDirection, PinOrientation, Symbol, SymbolPin};

use super::PartView;
use super::pins::{DEFAULT_PIN_LENGTH_MM, add_table_pin};

/// How Apply paste uses the pasted rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PasteMode {
    /// A row whose number a pin has updates that pin; the rest are added.
    #[default]
    UpdateByNumber,
    /// Every row is added as a new pin.
    Append,
    /// The rows replace every pin.
    ReplaceAll,
}

impl PasteMode {
    pub const ALL: [PasteMode; 3] = [Self::UpdateByNumber, Self::Append, Self::ReplaceAll];
}

/// What one pasted column is read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteField {
    Number,
    Name,
    Electrical,
    Part,
    Length,
    Description,
    Ignore,
}

impl PasteField {
    pub const ALL: [PasteField; 7] = [
        Self::Number,
        Self::Name,
        Self::Electrical,
        Self::Part,
        Self::Length,
        Self::Description,
        Self::Ignore,
    ];
}

/// The map of the first columns before the user changes it: number, name,
/// type word and description, the order of a datasheet pin table.
pub(crate) const DEFAULT_COLUMNS: [PasteField; 4] = [
    PasteField::Number,
    PasteField::Name,
    PasteField::Electrical,
    PasteField::Description,
];

/// The map always offers at least this many columns.
const MIN_COLUMNS: usize = DEFAULT_COLUMNS.len();

/// One pasted row: what each mapped column gave.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PastedRow {
    pub number: Option<String>,
    pub name: Option<String>,
    pub electrical: Option<PinDirection>,
    pub part: Option<u8>,
    pub length: Option<f64>,
    pub description: Option<String>,
}

/// What column `index` is read as under the map `columns`: a column past
/// its end is read by its default, and past the defaults it is ignored.
pub(crate) fn field_at(columns: &[PasteField], index: usize) -> PasteField {
    columns
        .get(index)
        .or_else(|| DEFAULT_COLUMNS.get(index))
        .copied()
        .unwrap_or(PasteField::Ignore)
}

/// How many length cells of `text`, read through `columns`, were left out
/// because they hold a comma (#2182). Other unreadable cells are not
/// counted.
pub(crate) fn comma_lengths(text: &str, columns: &[PasteField]) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            split_columns(line)
                .into_iter()
                .enumerate()
                .filter(|&(i, cell)| {
                    field_at(columns, i) == PasteField::Length
                        && signex_types::measure::is_comma_decimal(cell)
                })
                .count()
        })
        .sum()
}

/// The rows of `text` read through the column map `columns`, as Apply
/// paste reads the Paste rows box.
pub(crate) fn read_mapped(text: &str, columns: &[PasteField]) -> Vec<PastedRow> {
    let fields: Vec<PasteField> = (0..column_count(text))
        .map(|i| field_at(columns, i))
        .collect();
    read_rows(text, &fields)
}

/// `line` split into columns: on a tab, or on a run of two or more spaces.
fn split_columns(line: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    for tabbed in line.split('\t') {
        let mut rest = tabbed;
        while let Some(at) = rest.find("  ") {
            cells.push(rest[..at].trim());
            rest = rest[at..].trim_start_matches(' ');
        }
        cells.push(rest.trim());
    }
    cells
}

/// The columns the map offers for `text`: its widest line, at least
/// [`MIN_COLUMNS`].
pub(crate) fn column_count(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| split_columns(l).len())
        .max()
        .unwrap_or(0)
        .max(MIN_COLUMNS)
}

/// The electrical type of a datasheet type word: I input, O output, I/O
/// bidirectional, P, PWR or a dash power input, OC open collector, a type
/// name as itself, anything else passive.
fn type_of_word(word: &str) -> PinDirection {
    let word = word.trim().to_ascii_uppercase();
    match word.as_str() {
        "I" | "IN" => PinDirection::Input,
        "O" | "OUT" => PinDirection::Output,
        "I/O" | "IO" | "B" => PinDirection::Bidirectional,
        "P" | "PWR" | "POWER" | "\u{2014}" | "\u{2013}" | "-" => PinDirection::PowerInput,
        "OC" => PinDirection::OpenDrainLow,
        _ => PinDirection::ALL
            .into_iter()
            .find(|d| d.label().to_ascii_uppercase() == word)
            .unwrap_or(PinDirection::Passive),
    }
}

/// A pasted name with the datasheet's dashes as the minus sign: every en
/// dash, and a leading hyphen (`-INA`, `V–`).
fn typographic_minus(name: &str) -> String {
    let name = name.replace('\u{2013}', "\u{2212}");
    match name.strip_prefix('-') {
        Some(rest) => format!("\u{2212}{rest}"),
        None => name,
    }
}

/// The rows of `text`, one per non-empty line, column `i` read as
/// `fields[i]`.
fn read_rows(text: &str, fields: &[PasteField]) -> Vec<PastedRow> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut row = PastedRow::default();
            for (cell, field) in split_columns(line).into_iter().zip(fields) {
                read_cell(&mut row, *field, cell);
            }
            row
        })
        .collect()
}

fn read_cell(row: &mut PastedRow, field: PasteField, cell: &str) {
    match field {
        PasteField::Number => row.number = Some(cell.to_string()),
        PasteField::Name => row.name = Some(typographic_minus(cell)),
        PasteField::Electrical => row.electrical = Some(type_of_word(cell)),
        PasteField::Part => row.part = cell.parse().ok(),
        PasteField::Length => row.length = parse_mm(cell),
        PasteField::Description => row.description = Some(cell.to_string()),
        PasteField::Ignore => {}
    }
}

/// A typed length in mm; `None` when it is not a finite number. `.` is the
/// only decimal separator: a comma is refused (#2182).
pub fn parse_mm(text: &str) -> Option<f64> {
    signex_types::measure::parse_engineering_number(text).ok()
}

/// What Apply paste would do: rows read, pins updated, pins added, and the
/// pins replaced (Replace all only).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PastePreview {
    pub rows: usize,
    pub updated: usize,
    pub added: usize,
    pub replaced: usize,
}

/// The preview of pasting `rows` in `mode` over pins numbered `numbers`.
pub fn paste_preview(rows: &[PastedRow], mode: PasteMode, numbers: &[&str]) -> PastePreview {
    let updated = match mode {
        PasteMode::UpdateByNumber => rows
            .iter()
            .filter(|r| {
                r.number
                    .as_deref()
                    .is_some_and(|n| !n.is_empty() && numbers.contains(&n))
            })
            .count(),
        PasteMode::Append | PasteMode::ReplaceAll => 0,
    };
    PastePreview {
        rows: rows.len(),
        updated,
        added: rows.len() - updated,
        replaced: if mode == PasteMode::ReplaceAll {
            numbers.len()
        } else {
            0
        },
    }
}

/// Apply pasted `rows` in `mode`. A new pin takes the row's fields over
/// the table's defaults (passive, part 1, pointing left) and goes one row
/// below the lowest pin. `length_ok` checks a pasted length; a refused one
/// keeps the pin's length.
pub fn apply_paste(
    sym: &mut Symbol,
    rows: &[PastedRow],
    mode: PasteMode,
    view: PartView,
    length_ok: impl Fn(f64) -> bool,
) -> bool {
    if rows.is_empty() {
        return false;
    }
    if mode == PasteMode::ReplaceAll {
        sym.pins.clear();
    }
    for row in rows {
        let existing = match (mode, row.number.as_deref()) {
            (PasteMode::UpdateByNumber, Some(n)) if !n.is_empty() => {
                sym.pins.iter().position(|p| p.number == n)
            }
            _ => None,
        };
        let idx = existing.unwrap_or_else(|| new_pasted_pin(sym, view));
        if let Some(pin) = sym.pins.get_mut(idx) {
            write_row(pin, row, &length_ok);
        }
    }
    true
}

fn new_pasted_pin(sym: &mut Symbol, view: PartView) -> usize {
    let idx = add_table_pin(sym, view);
    if let Some(pin) = sym.pins.get_mut(idx) {
        pin.name.clear();
        pin.electrical = PinDirection::Passive;
        pin.part_number = 1;
        pin.orientation = PinOrientation::Left;
        pin.length = DEFAULT_PIN_LENGTH_MM;
    }
    idx
}

fn write_row(pin: &mut SymbolPin, row: &PastedRow, length_ok: &impl Fn(f64) -> bool) {
    if let Some(number) = &row.number {
        pin.number.clone_from(number);
    }
    if let Some(name) = &row.name {
        pin.name.clone_from(name);
    }
    if let Some(electrical) = row.electrical {
        pin.electrical = electrical;
    }
    if let Some(part) = row.part {
        pin.part_number = part;
    }
    if let Some(length) = row.length.filter(|l| length_ok(*l)) {
        pin.length = length;
    }
    if let Some(description) = &row.description {
        pin.description.clone_from(description);
    }
}

#[cfg(test)]
#[path = "pin_paste_tests.rs"]
mod tests;
