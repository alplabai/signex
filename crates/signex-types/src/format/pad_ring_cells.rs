//! The optional `removed_rings` cell of the `vias` and `pads` rows (#3499):
//! the copper layers whose ring Remove Unused Pad Shapes took off, as layer
//! tokens joined by `;` (`Inner1Copper;Inner2Copper`). The column is
//! written only when some item has a ring removed and an empty cell is
//! none, so a board without one re-saves unchanged; such a board needs
//! `snxpcb/1.21`. A free pad keeps the same text in its `removed_rings`
//! key. A cell [`removed_rings_fault`] refuses is a load error: read as no
//! list it would put back copper the user removed.

use super::FormatError;
use super::UnknownColumns;
use super::pcb_rows::row_field_error;
use super::units::NonFiniteField;
use crate::pcb_pad_rings::{RingSpan, removed_rings_fault};

pub(in crate::format) const REMOVED_RINGS_COLUMN: &str = "removed_rings";

/// The cell of `rings` on an item of `span`; `None` for no removed ring. A
/// list the reader would refuse is not written, so the board can always
/// reopen.
pub(in crate::format) fn removed_rings_cell(
    rings: &[String],
    span: RingSpan,
) -> Result<Option<String>, NonFiniteField> {
    if rings.is_empty() {
        return Ok(None);
    }
    if removed_rings_fault(rings, span).is_some() {
        return Err(NonFiniteField(REMOVED_RINGS_COLUMN));
    }
    Ok(Some(rings.join(";")))
}

/// A cell as the removed rings of an item of `span`; an empty or absent
/// cell is none. Any other cell must name distinct copper layers inside the
/// span, or the load fails naming the row.
pub(in crate::format) fn read_removed_rings(
    cell: Option<&str>,
    span: RingSpan,
    block: &str,
    row: usize,
) -> Result<Vec<String>, FormatError> {
    let Some(text) = cell.filter(|text| !text.is_empty()) else {
        return Ok(Vec::new());
    };
    let rings: Vec<String> = text.split(';').map(str::to_string).collect();
    match removed_rings_fault(&rings, span) {
        None => Ok(rings),
        Some(fault) => Err(row_field_error(
            block,
            row,
            REMOVED_RINGS_COLUMN,
            text,
            &format!(
                "{fault}: removed rings are distinct copper layers the item spans, joined by ;"
            ),
        )),
    }
}

pub(in crate::format) fn with_removed_rings_cell(
    mut columns: UnknownColumns,
    rings: &[String],
    span: RingSpan,
) -> Result<UnknownColumns, NonFiniteField> {
    if let Some(cell) = removed_rings_cell(rings, span)? {
        columns.set(REMOVED_RINGS_COLUMN, cell);
    }
    Ok(columns)
}

pub(in crate::format) fn take_removed_rings_cell(
    columns: &mut UnknownColumns,
    span: RingSpan,
    block: &str,
    row: usize,
) -> Result<Vec<String>, FormatError> {
    let cell = columns.take(REMOVED_RINGS_COLUMN);
    read_removed_rings(cell.as_deref(), span, block, row)
}
