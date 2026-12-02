//! The optional `mask_expansion` cell of the `pads` rows (#3228): a pad's
//! own solder mask and paste expansion as `<solder>;<paste>`, each a length
//! in whole nm (`50000`), a percentage of the pad (`-40%`), or empty to
//! follow the board's rule (`;-40%`). Written only for a pad that sets one;
//! such a board writes `snxpcb/1.17` (`docs/FORMAT_VERSIONS.md`,
//! "mask_expansion").

use super::FormatError;
use super::UnknownColumns;
use super::pcb_rows::row_field_error;
use super::units::{NonFiniteField, mm_to_nm, nm_to_mm};
use crate::pcb_pad_mask::{MaskValue, PadMask};

pub(in crate::format) const MASK_COLUMN: &str = "mask_expansion";

/// One value as the file spells it; a value the reader would refuse is not
/// written.
pub(in crate::format) fn value_text(
    value: MaskValue,
    field: &'static str,
) -> Result<String, NonFiniteField> {
    if !value.is_valid() {
        return Err(NonFiniteField(field));
    }
    match value {
        MaskValue::Length { mm } => Ok(mm_to_nm(mm, field)?.to_string()),
        MaskValue::Percent { pct } => Ok(format!("{pct}%")),
    }
}

/// One value as the file spells it; `None` when it does not read or
/// cannot be stored.
pub(in crate::format) fn read_value(text: &str) -> Option<MaskValue> {
    let text = text.trim();
    let value = match text.strip_suffix('%') {
        Some(pct) => MaskValue::Percent {
            pct: pct.trim().parse::<f64>().ok()?,
        },
        None => MaskValue::Length {
            mm: nm_to_mm(text.parse::<i64>().ok()?),
        },
    };
    value.is_valid().then_some(value)
}

/// The cell of `mask`; `None` when both follow the rule.
fn mask_cell(mask: &PadMask) -> Result<Option<String>, NonFiniteField> {
    if mask.is_rule() {
        return Ok(None);
    }
    let part = |v: Option<MaskValue>| -> Result<String, NonFiniteField> {
        v.map(|v| value_text(v, MASK_COLUMN))
            .transpose()
            .map(Option::unwrap_or_default)
    };
    Ok(Some(format!(
        "{};{}",
        part(mask.solder)?,
        part(mask.paste)?
    )))
}

fn read(text: &str) -> Option<PadMask> {
    let (solder, paste) = text.split_once(';')?;
    let part = |p: &str| -> Option<Option<MaskValue>> {
        if p.trim().is_empty() {
            Some(None)
        } else {
            read_value(p).map(Some)
        }
    };
    Some(PadMask {
        solder: part(solder)?,
        paste: part(paste)?,
    })
}

/// A cell as a pad's values; an empty or absent cell follows the rule. A
/// cell that does not read is a load error naming it.
pub(in crate::format) fn read_mask(
    cell: Option<&str>,
    block: &str,
    row: usize,
) -> Result<PadMask, FormatError> {
    match cell {
        None | Some("") => Ok(PadMask::RULE),
        Some(text) => read(text).ok_or_else(|| {
            row_field_error(
                block,
                row,
                MASK_COLUMN,
                text,
                "a pad's mask expansion must be <solder>;<paste>, each a length in whole nm, \
                 a percentage from -100% to 100%, or empty to follow the rule",
            )
        }),
    }
}

/// Write the cell of `mask` into a row's foreign columns.
pub(in crate::format) fn with_mask_cell(
    mut columns: UnknownColumns,
    mask: &PadMask,
) -> Result<UnknownColumns, NonFiniteField> {
    if let Some(cell) = mask_cell(mask)? {
        columns.set(MASK_COLUMN, cell);
    }
    Ok(columns)
}

/// Take the cell out of a row's foreign columns.
pub(in crate::format) fn take_mask_cell(
    columns: &mut UnknownColumns,
    block: &str,
    row: usize,
) -> Result<PadMask, FormatError> {
    read_mask(columns.take(MASK_COLUMN).as_deref(), block, row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_pad_writes_no_cell_and_values_round_trip() {
        let none = with_mask_cell(UnknownColumns::default(), &PadMask::RULE).unwrap();
        assert!(none.is_empty());
        let mask = PadMask {
            solder: Some(MaskValue::Length { mm: 0.05 }),
            paste: Some(MaskValue::Percent { pct: -40.0 }),
        };
        let mut cells = with_mask_cell(UnknownColumns::default(), &mask).unwrap();
        assert_eq!(cells.get(MASK_COLUMN), Some("50000;-40%"));
        assert_eq!(take_mask_cell(&mut cells, "pads", 0).unwrap(), mask);
        assert!(cells.is_empty());
        let paste_only = PadMask {
            solder: None,
            paste: Some(MaskValue::Length { mm: -0.025 }),
        };
        let cells = with_mask_cell(UnknownColumns::default(), &paste_only).unwrap();
        assert_eq!(cells.get(MASK_COLUMN), Some(";-25000"));
    }

    #[test]
    fn a_cell_that_does_not_read_is_a_load_error() {
        for bad in ["50000", "x;", ";150%", "1.5;", ";nan%"] {
            assert!(read_mask(Some(bad), "pads", 3).is_err(), "{bad}");
        }
        assert_eq!(read_mask(Some(";"), "pads", 0).unwrap(), PadMask::RULE);
    }

    #[test]
    fn a_value_that_cannot_be_stored_refuses_the_save() {
        let mask = PadMask {
            solder: Some(MaskValue::Percent { pct: 250.0 }),
            paste: None,
        };
        assert!(with_mask_cell(UnknownColumns::default(), &mask).is_err());
    }
}
