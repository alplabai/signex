//! The optional `removed_rings` cell of the `vias` and `pads` rows (#3499):
//! the copper layers whose ring Remove Unused Pad Shapes took off, as layer
//! tokens joined by `;` (`Inner1Copper;Inner2Copper`). The column is
//! written only when some item has a ring removed and an empty cell is
//! none, so a board without one re-saves unchanged; such a board needs
//! `snxpcb/1.21`. A free pad keeps the same text in its `removed_rings`
//! key. A malformed cell ([`removed_rings_fault`]) is a load error: read as
//! no list it would put back copper the user removed. A copper token outside
//! the item's span or the board's stack is stale: it loads and saves as it
//! is and takes no effect.

use super::FormatError;
use super::UnknownColumns;
use super::pcb_rows::row_field_error;
use super::units::NonFiniteField;
use crate::pcb::PcbBoard;
use crate::pcb_pad_rings::removed_rings_fault;

pub(in crate::format) const REMOVED_RINGS_COLUMN: &str = "removed_rings";

/// The cell of `rings`; `None` for no removed ring. A list the reader would
/// refuse is not written, so the board can always reopen.
pub(in crate::format) fn removed_rings_cell(
    rings: &[String],
) -> Result<Option<String>, NonFiniteField> {
    if rings.is_empty() {
        return Ok(None);
    }
    if removed_rings_fault(rings).is_some() {
        return Err(NonFiniteField(REMOVED_RINGS_COLUMN));
    }
    Ok(Some(rings.join(";")))
}

/// A cell as removed rings; an empty or absent cell is none. Any other cell
/// must name distinct copper layer tokens, or the load fails naming the row.
pub(in crate::format) fn read_removed_rings(
    cell: Option<&str>,
    block: &str,
    row: usize,
) -> Result<Vec<String>, FormatError> {
    let Some(text) = cell.filter(|text| !text.is_empty()) else {
        return Ok(Vec::new());
    };
    let rings: Vec<String> = text.split(';').map(str::to_string).collect();
    match removed_rings_fault(&rings) {
        None => Ok(rings),
        Some(fault) => Err(row_field_error(
            block,
            row,
            REMOVED_RINGS_COLUMN,
            text,
            &format!("{fault}: removed rings are distinct copper layers, joined by ;"),
        )),
    }
}

/// Refuse a save, before anything is written, while a via, footprint pad or
/// free pad holds a list the reader would refuse, naming the row, the item
/// and the token: written, the board could not reopen.
pub(in crate::format) fn check_removed_rings(board: &PcbBoard) -> Result<(), FormatError> {
    let refuse = |block: &str, row: usize, item: String, rings: &[String]| {
        removed_rings_fault(rings).map(|fault| FormatError::UnwritableField {
            block: block.to_string(),
            row,
            field: REMOVED_RINGS_COLUMN.to_string(),
            value: rings.join(";"),
            why: format!("{item}: {fault}"),
        })
    };
    for (row, via) in board.vias.iter().enumerate() {
        let item = format!("via {}", via.uuid);
        if let Some(error) = refuse("vias", row, item, &via.removed_rings) {
            return Err(error);
        }
    }
    let pads = (board.footprints.iter()).flat_map(|fp| fp.pads.iter().map(move |pad| (fp, pad)));
    for (row, (fp, pad)) in pads.enumerate() {
        let item = format!("pad {} of {}", pad.number, fp.reference);
        if let Some(error) = refuse("pads", row, item, &pad.removed_rings) {
            return Err(error);
        }
    }
    for (row, pad) in board.free.pads.iter().enumerate() {
        let item = format!("free pad {}", pad.uuid);
        if let Some(error) = refuse("free.pads", row, item, &pad.removed_rings) {
            return Err(error);
        }
    }
    Ok(())
}

pub(in crate::format) fn with_removed_rings_cell(
    mut columns: UnknownColumns,
    rings: &[String],
) -> Result<UnknownColumns, NonFiniteField> {
    if let Some(cell) = removed_rings_cell(rings)? {
        columns.set(REMOVED_RINGS_COLUMN, cell);
    }
    Ok(columns)
}

pub(in crate::format) fn take_removed_rings_cell(
    columns: &mut UnknownColumns,
    block: &str,
    row: usize,
) -> Result<Vec<String>, FormatError> {
    let cell = columns.take(REMOVED_RINGS_COLUMN);
    read_removed_rings(cell.as_deref(), block, row)
}
