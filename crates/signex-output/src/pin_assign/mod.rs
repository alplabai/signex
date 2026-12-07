//! Pin-assignment files (#1303): a file that names, for each pin of an MCU or
//! FPGA, the net the pin carries, read into one shape and planned against the
//! placed parts of a project.
//!
//! Three formats, picked by the file extension ([`parse`]):
//!
//! - `.ioc`: the MCU configurator's `Key=Value` text (`ioc.rs`);
//! - `.xdc`: the FPGA constraint script's `PACKAGE_PIN` lines (`xdc.rs`);
//! - `.csv`, `.tsv`, `.txt`: a generic table with a pin column and a net
//!   column (`csv.rs`).
//!
//! Every reader is pure: bytes in, a [`PinFile`] or a typed [`PinFileError`]
//! out, nothing read from disk. A line that names no usable net is listed in
//! [`PinFile::skipped`]; a line that cannot be read, or two lines that give
//! one pin two nets, refuse the whole file, so nothing is guessed. [`plan()`]
//! then lays the assignments over the placed symbols of one part.

mod csv;
mod ioc;
mod plan;
mod xdc;

#[cfg(test)]
mod csv_tests;
#[cfg(test)]
mod ioc_tests;
#[cfg(test)]
mod parse_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod xdc_tests;

use std::collections::HashMap;

pub use csv::{NET_COLUMNS, PIN_COLUMNS};
pub use plan::{PinPlan, PinPlanError, PinPlanRow, PinRowState, plan, suggest_part};

/// How an assignment names its pin, and so which pin field it matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinKey {
    /// A port pin name (`PA5`): matches the symbol pin's name.
    Name(String),
    /// A package pin or ball (`A12`): matches the symbol pin's number, in any
    /// case.
    Number(String),
    /// A CSV `pin` column: the number is tried first, then the name.
    Either(String),
}

impl PinKey {
    /// The pin as the file wrote it.
    pub fn text(&self) -> &str {
        match self {
            Self::Name(s) | Self::Number(s) | Self::Either(s) => s,
        }
    }

    /// What two lines must share to name the same pin: a number is read in
    /// any case, a name exactly.
    fn identity(&self) -> String {
        match self {
            Self::Name(s) => s.clone(),
            Self::Number(s) | Self::Either(s) => s.to_ascii_lowercase(),
        }
    }
}

/// One pin and the net it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinAssignment {
    pub key: PinKey,
    pub net: String,
    /// The 1-based line of the file the assignment was read from (the first
    /// line of a logical line that continues over several).
    pub line: usize,
}

/// The file formats [`parse`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinFormat {
    Ioc,
    Xdc,
    Csv,
}

/// Why a line gave no assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The pin is set up but carries no net name (a generic GPIO signal with
    /// no label).
    NoName,
    /// A table row with an empty pin or an empty net cell.
    EmptyPinOrNet,
}

/// A line that held a pin but gave no assignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedLine {
    pub line: usize,
    pub why: SkipReason,
}

/// A pin-assignment file as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinFile {
    pub format: PinFormat,
    /// In file order, one per pin.
    pub assignments: Vec<PinAssignment>,
    pub skipped: Vec<SkippedLine>,
}

/// Why a file could not be read. Every variant carries the data a message
/// needs, so the app can show it in its own words.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PinFileError {
    #[error("the file is not valid UTF-8 text")]
    NotUtf8,
    #[error("the file has no pin column (accepted names: {})", PIN_COLUMNS.join(", "))]
    NoPinColumn,
    #[error("the file has no net column (accepted names: {})", NET_COLUMNS.join(", "))]
    NoNetColumn,
    #[error("the file holds no pin assignments")]
    Empty,
    #[error(
        "pin {pin} is given two nets: {first_net} on line {first_line} and {net} on line {line}"
    )]
    DuplicatePin {
        pin: String,
        first_line: usize,
        line: usize,
        first_net: String,
        net: String,
    },
    /// A line that names a pin but is not readable as such.
    #[error("line {line}: {expected}")]
    BadLine { line: usize, expected: &'static str },
    /// The file name has no extension this reader knows.
    #[error("{name} is not a supported pin file (use .ioc, .xdc, .csv, .tsv or .txt)")]
    UnsupportedFile { name: String },
}

/// Read `bytes` as the format `name_hint` ends in (`.ioc`, `.xdc`, `.csv`,
/// `.tsv` or `.txt`, in any case); a directory part of the hint is ignored.
pub fn parse(name_hint: &str, bytes: &[u8]) -> Result<PinFile, PinFileError> {
    let name = name_hint.rsplit(['/', '\\']).next().unwrap_or(name_hint);
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "ioc" => ioc::parse(bytes),
        "xdc" => xdc::parse(bytes),
        "csv" | "tsv" | "txt" => csv::parse(bytes),
        _ => Err(PinFileError::UnsupportedFile {
            name: name_hint.to_string(),
        }),
    }
}

/// `bytes` as text, without a leading byte-order mark.
fn text(bytes: &[u8]) -> Result<&str, PinFileError> {
    std::str::from_utf8(bytes)
        .map(|t| t.trim_start_matches('\u{feff}'))
        .map_err(|_| PinFileError::NotUtf8)
}

/// Close a reader: a pin given twice with one net keeps its first line, a pin
/// given two nets refuses the file, and a file with nothing in it is
/// [`PinFileError::Empty`].
fn finish(
    format: PinFormat,
    assignments: Vec<PinAssignment>,
    skipped: Vec<SkippedLine>,
) -> Result<PinFile, PinFileError> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut kept: Vec<PinAssignment> = Vec::with_capacity(assignments.len());
    for assignment in assignments {
        match seen.get(&assignment.key.identity()) {
            Some(&at) => {
                let first = &kept[at];
                if first.net != assignment.net {
                    return Err(PinFileError::DuplicatePin {
                        pin: assignment.key.text().to_string(),
                        first_line: first.line,
                        line: assignment.line,
                        first_net: first.net.clone(),
                        net: assignment.net,
                    });
                }
            }
            None => {
                seen.insert(assignment.key.identity(), kept.len());
                kept.push(assignment);
            }
        }
    }
    if kept.is_empty() && skipped.is_empty() {
        return Err(PinFileError::Empty);
    }
    Ok(PinFile {
        format,
        assignments: kept,
        skipped,
    })
}
