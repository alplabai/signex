//! The `[board_options.mask_expansion]` table of a `.snxpcb` (#3228): the
//! board's pad solder mask and paste expansion rule
//! (`signex_types::pcb_pad_mask`). Each key is spelled as in the pad
//! column: a length in whole nm (`solder = "50000"`) or a percentage of the
//! pad (`paste = "-40%"`); a key left out is no expansion. Written only when
//! the rule is not none; such a board writes `snxpcb/1.17`.

use serde::{Deserialize, Serialize};

use super::FormatError;
use super::pad_mask_cells::{read_value, value_text};
use crate::pcb_pad_mask::{MaskExpansionRule, MaskValue};

const TABLE: &str = "board_options.mask_expansion";

/// `[board_options.mask_expansion]` as stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::format) struct MaskExpansionRaw {
    #[serde(skip_serializing_if = "Option::is_none")]
    solder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paste: Option<String>,
}

fn refused(field: &str, text: &str) -> FormatError {
    FormatError::TsvFieldParse {
        block: TABLE.to_string(),
        row: 0,
        field: field.to_string(),
        message: format!("`{text}` is not a length in whole nm or a percentage from -100% to 100%"),
    }
}

/// The rule of the file; none when it has no table.
pub(in crate::format) fn read(
    raw: Option<MaskExpansionRaw>,
) -> Result<MaskExpansionRule, FormatError> {
    let Some(raw) = raw else {
        return Ok(MaskExpansionRule::default());
    };
    let value = |text: Option<String>, field: &str| match text {
        None => Ok(MaskValue::ZERO),
        Some(text) => read_value(&text).ok_or_else(|| refused(field, &text)),
    };
    Ok(MaskExpansionRule {
        solder: value(raw.solder, "solder")?,
        paste: value(raw.paste, "paste")?,
    })
}

/// The table to write; `None` for no rule. A value that cannot be stored
/// refuses the save.
pub(in crate::format) fn write(
    rule: &MaskExpansionRule,
) -> Result<Option<MaskExpansionRaw>, FormatError> {
    if rule.is_default() {
        return Ok(None);
    }
    let text = |value: MaskValue, field: &'static str| {
        if value == MaskValue::ZERO {
            return Ok(None);
        }
        value_text(value, field)
            .map(Some)
            .map_err(|e| FormatError::NonFiniteField {
                block: TABLE.to_string(),
                row: 0,
                field: e.0.to_string(),
            })
    };
    Ok(Some(MaskExpansionRaw {
        solder: text(rule.solder, "solder")?,
        paste: text(rule.paste, "paste")?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_round_trips_and_none_writes_no_table() {
        assert!(write(&MaskExpansionRule::default()).unwrap().is_none());
        let rule = MaskExpansionRule {
            solder: MaskValue::Length { mm: 0.05 },
            paste: MaskValue::Percent { pct: -40.0 },
        };
        let raw = write(&rule).unwrap().expect("a table");
        assert_eq!(raw.solder.as_deref(), Some("50000"));
        assert_eq!(raw.paste.as_deref(), Some("-40%"));
        assert_eq!(read(Some(raw)).unwrap(), rule);
        let bad = MaskExpansionRaw {
            solder: Some("wide".to_string()),
            paste: None,
        };
        assert!(read(Some(bad)).is_err());
    }
}
