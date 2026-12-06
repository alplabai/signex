//! The `.snxbom` file (#2793): a snapshot of BOM Studio kept for later, the
//! lines, the offers and the picks (mockup row 113, "Save as .snxbom").
//! JSON with the token `snxbom/1`. A snapshot is not where edits live: an
//! edit goes to the schematic parameters, and a reopened snapshot is
//! read-only data. See `docs/BOM_SNAPSHOT.md`.
//!
//! This module is the format only: [`encode`] and [`decode`] are pure, with
//! no clock and no IO. The time a snapshot was taken is passed in. A save
//! writes `encode(..)` through [`crate::atomic_io::atomic_write`]; an open
//! reads the file and calls [`decode`].
//!
//! Keys this build does not know are kept at the top level, in each line
//! and in each offer, and written back, so a snapshot read and written again
//! keeps them. A newer token or none is refused, never guessed at.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::format_version::{FormatVersion, FormatVersionError, MissingToken, NewerMinor};
use crate::project::UnknownJson;

/// The snapshot's format token.
pub const SNXBOM_FORMAT_V1: &str = "snxbom/1";

/// The file extension, without the dot.
pub const SNXBOM_EXTENSION: &str = "snxbom";

/// `snxbom` version policy: a newer token or none is refused, so a snapshot
/// this build cannot represent is never rewritten.
pub const SNXBOM_VERSION: FormatVersion = FormatVersion {
    current: SNXBOM_FORMAT_V1,
    readable: &[SNXBOM_FORMAT_V1],
    newer_minor: NewerMinor::Refused,
    missing: MissingToken::Refused,
};

/// The project a snapshot was taken from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotProject {
    pub name: String,
    /// The project file, relative to the snapshot's folder where it can be
    /// (forward slashes), else as given.
    pub path: String,
}

/// The state chip above the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotFilter {
    #[default]
    All,
    Issues,
    NoPrice,
    Dnp,
}

/// Whether the table shows the chosen supplier or every supplier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotMode {
    #[default]
    Chosen,
    Compare,
}

/// The column layout, sort, filter and mode of the table. Column ids are
/// the table's own (`designators`, `mpn`, `supplier:Mouser`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotLayout {
    /// Every column, in order.
    pub columns: Vec<String>,
    /// The columns that are shown, a subset of `columns`.
    pub visible: Vec<String>,
    pub sort_column: String,
    pub sort_descending: bool,
    pub filter: SnapshotFilter,
    /// The search box.
    pub text: String,
    pub mode: SnapshotMode,
}

/// One approved MPN of a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovedMpn {
    pub mpn: String,
    /// The preferred one; at most one per line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preferred: bool,
}

/// How a line's offer is picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum SnapshotPickRule {
    PreferredFirst,
    CheapestInStock,
    Fixed { mpn: String, distributor: String },
}

/// The offer a line was priced from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotOffer {
    pub distributor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_pn: Option<String>,
    /// Millionths of the currency unit (`1234` is 0.001234), so the price
    /// reads back exactly.
    pub unit_price_micros: u64,
    /// The price break the unit price is at: the quantity it starts from.
    pub break_qty: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock: Option<u32>,
    /// How old the quote was, as the table says it ("2 h").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age: Option<String>,
    /// Keys a newer build wrote.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// What is wrong with a line, as the Status column says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotIssue {
    NoMpn,
    NoFootprint,
    NoPrice,
    ShortStock,
}

/// One purchase line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotLine {
    /// The line's key: what a per-line overage is stored under.
    pub id: String,
    pub value: String,
    pub footprint: String,
    pub designators: Vec<String>,
    /// Fitted parts per board.
    pub per_board: u32,
    /// The line's own overage, replacing the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overage_basis_points: Option<u32>,
    /// The approved MPNs, in order.
    pub approved: Vec<ApprovedMpn>,
    pub pick: SnapshotPickRule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offer: Option<SnapshotOffer>,
    pub issues: Vec<SnapshotIssue>,
    /// Keys a newer build wrote.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// A BOM Studio snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub project: SnapshotProject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// Boards in the build; at least one.
    pub build_qty: u32,
    /// The project's overage, in hundredths of a percent (`200` is 2 %).
    pub overage_basis_points: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// When the snapshot was taken (RFC 3339 text), given by the caller.
    pub taken_at: String,
    /// When the price cache was last filled, if it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_cache_at: Option<String>,
    pub layout: SnapshotLayout,
    pub lines: Vec<SnapshotLine>,
    /// Keys a newer build wrote.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// Why a snapshot could not be read.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SnapshotError {
    #[error(transparent)]
    Version(#[from] FormatVersionError),
    #[error("the BOM snapshot is not valid JSON: {0}")]
    Parse(String),
    #[error("the BOM snapshot lacks the required field `{field}`")]
    MissingField { field: String },
    #[error("the BOM snapshot is not valid: {0}")]
    Invalid(String),
}

#[derive(Serialize)]
struct FileOut<'a> {
    format: &'static str,
    #[serde(flatten)]
    snapshot: &'a Snapshot,
}

/// The token alone, read before the rest so a newer snapshot is refused
/// for its token, not for a field this build does not know.
#[derive(Deserialize)]
struct TokenIn {
    format: Option<String>,
}

#[derive(Deserialize)]
struct FileIn {
    #[serde(rename = "format")]
    _format: String,
    #[serde(flatten)]
    snapshot: Snapshot,
}

/// The snapshot as `.snxbom` text: indented JSON ending in a newline. One
/// way only, so text this wrote, read and written again is byte-identical.
pub fn encode(snapshot: &Snapshot) -> String {
    let file = FileOut {
        format: SNXBOM_FORMAT_V1,
        snapshot,
    };
    // Plain strings, integers and enums: serialising them cannot fail.
    let mut text = serde_json::to_string_pretty(&file).unwrap_or_default();
    text.push('\n');
    text
}

/// Read `.snxbom` text. A newer token or none is refused, a missing
/// required field is [`SnapshotError::MissingField`], and keys this build
/// does not know are kept.
pub fn decode(text: &str) -> Result<Snapshot, SnapshotError> {
    let token: TokenIn =
        serde_json::from_str(text).map_err(|e| SnapshotError::Parse(e.to_string()))?;
    SNXBOM_VERSION.read(token.format.as_deref())?;
    let file: FileIn = serde_json::from_str(text).map_err(read_error)?;
    check(&file.snapshot)?;
    Ok(file.snapshot)
}

/// Name the field serde reports missing; any other failure is `Invalid`.
fn read_error(error: serde_json::Error) -> SnapshotError {
    let message = error.to_string();
    let field = message
        .strip_prefix("missing field `")
        .and_then(|rest| rest.split('`').next());
    match field {
        Some(field) => SnapshotError::MissingField {
            field: field.to_string(),
        },
        None => SnapshotError::Invalid(message),
    }
}

fn check(snapshot: &Snapshot) -> Result<(), SnapshotError> {
    if snapshot.build_qty == 0 {
        return Err(SnapshotError::Invalid(
            "`build_qty` must be at least 1".into(),
        ));
    }
    let mut ids = BTreeSet::new();
    for line in &snapshot.lines {
        if !ids.insert(line.id.as_str()) {
            return Err(SnapshotError::Invalid(format!(
                "line id `{}` appears twice",
                line.id
            )));
        }
        if line.approved.iter().filter(|a| a.preferred).count() > 1 {
            return Err(SnapshotError::Invalid(format!(
                "line `{}` has more than one preferred MPN",
                line.id
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "bom_snapshot_tests.rs"]
mod tests;
