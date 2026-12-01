//! The optional `drill_slot` cell of the `pads` rows (#3128): a slotted
//! drill's exact length in whole nm and its axis turn in degrees, as
//! `<length>;<rotation>` (`2000000;90`). The column is written only when
//! some pad has a slot, so a board with none re-saves unchanged; such a
//! board needs `snxpcb/1.16` (see `docs/FORMAT_VERSIONS.md`). A free pad
//! keeps the same text in its `drill_slot` key.

use super::FormatError;
use super::UnknownColumns;
use super::pcb_rows::row_field_error;
use super::tsv::format_f64;
use super::units::{NonFiniteField, mm_to_nm, nm_to_mm};
use crate::pcb::DrillDef;
use crate::pcb_drill_slot::DrillSlot;

pub(in crate::format) const DRILL_SLOT_COLUMN: &str = "drill_slot";

/// The cell of `drill`'s slot; `None` without one. A slot the reader would
/// refuse is not written, so the board can always reopen.
pub(in crate::format) fn drill_slot_cell(
    drill: Option<&DrillDef>,
) -> Result<Option<String>, NonFiniteField> {
    let Some((slot, width)) = drill.and_then(|d| d.slot.map(|s| (s, d.diameter))) else {
        return Ok(None);
    };
    if slot.fault(width).is_some() {
        return Err(NonFiniteField(DRILL_SLOT_COLUMN));
    }
    Ok(Some(format!(
        "{};{}",
        mm_to_nm(slot.length, DRILL_SLOT_COLUMN)?,
        format_f64(slot.rotation, DRILL_SLOT_COLUMN)?
    )))
}

fn read(text: &str, width: f64) -> Option<DrillSlot> {
    let (length, rotation) = text.split_once(';')?;
    let slot = DrillSlot {
        length: nm_to_mm(length.trim().parse::<i64>().ok()?),
        rotation: rotation.trim().parse::<f64>().ok()?,
    };
    slot.fault(width).is_none().then_some(slot)
}

/// A cell as the slot of a drill `width` mm wide; an empty or absent cell
/// is no slot. A cell that does not read, a slot on a pad with no drill and
/// a slot shorter than its drill are load errors naming it.
pub(in crate::format) fn read_drill_slot(
    cell: Option<&str>,
    width: Option<f64>,
    block: &str,
    row: usize,
) -> Result<Option<DrillSlot>, FormatError> {
    match (cell, width) {
        (None | Some(""), _) => Ok(None),
        (Some(text), width) => width
            .and_then(|width| read(text, width))
            .map(Some)
            .ok_or_else(|| {
                row_field_error(
                    block,
                    row,
                    DRILL_SLOT_COLUMN,
                    text,
                    "a drill slot must be <length>;<rotation>, the length in whole nm at \
                     least the drill's width and the rotation in degrees, on a drilled pad",
                )
            }),
    }
}

/// Write the cell of `drill`'s slot into a row's foreign columns.
pub(in crate::format) fn with_drill_slot_cell(
    mut columns: UnknownColumns,
    drill: Option<&DrillDef>,
) -> Result<UnknownColumns, NonFiniteField> {
    if let Some(cell) = drill_slot_cell(drill)? {
        columns.set(DRILL_SLOT_COLUMN, cell);
    }
    Ok(columns)
}

/// Take the cell out of a row's foreign columns.
pub(in crate::format) fn take_drill_slot_cell(
    columns: &mut UnknownColumns,
    width: Option<f64>,
    block: &str,
    row: usize,
) -> Result<Option<DrillSlot>, FormatError> {
    read_drill_slot(
        columns.take(DRILL_SLOT_COLUMN).as_deref(),
        width,
        block,
        row,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drill(slot: Option<DrillSlot>) -> DrillDef {
        DrillDef {
            diameter: 0.8,
            shape: "oval".into(),
            slot,
        }
    }

    #[test]
    fn a_slot_writes_and_reads_back_exactly() {
        let slot = DrillSlot {
            length: 2.4,
            rotation: 22.5,
        };
        let cell = drill_slot_cell(Some(&drill(Some(slot)))).unwrap();
        assert_eq!(cell.as_deref(), Some("2400000;22.5"));
        let back = read_drill_slot(cell.as_deref(), Some(0.8), "pads", 0).unwrap();
        assert_eq!(back, Some(slot));
    }

    #[test]
    fn no_slot_writes_no_cell_and_an_empty_cell_reads_as_none() {
        assert_eq!(drill_slot_cell(Some(&drill(None))).unwrap(), None);
        assert_eq!(drill_slot_cell(None).unwrap(), None);
        assert_eq!(read_drill_slot(None, Some(0.8), "pads", 0).unwrap(), None);
        assert_eq!(read_drill_slot(Some(""), None, "pads", 0).unwrap(), None);
    }

    #[test]
    fn a_cell_that_cannot_be_cut_is_a_load_error_and_never_written() {
        for (cell, width) in [
            ("2400000;0", None),
            ("500000;0", Some(0.8)),
            ("2400000", Some(0.8)),
            ("x;0", Some(0.8)),
            ("2400000;inf", Some(0.8)),
        ] {
            assert!(
                read_drill_slot(Some(cell), width, "pads", 3).is_err(),
                "{cell} on {width:?}"
            );
        }
        let short = drill(Some(DrillSlot {
            length: 0.5,
            rotation: 0.0,
        }));
        assert_eq!(
            drill_slot_cell(Some(&short)),
            Err(NonFiniteField(DRILL_SLOT_COLUMN))
        );
    }
}
