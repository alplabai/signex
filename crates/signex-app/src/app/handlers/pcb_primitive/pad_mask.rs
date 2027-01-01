//! The Pad panel's solder mask and paste Source and Expansion (#3228): a
//! Source pick or a typed Expansion of selected pads, turned into the
//! pad edits of `signex_engine::pcb::primitive_edit`. Manual starts at the
//! value the rule gives the pad; Rule drops the pad's own value.

use pcb_geom::ItemRef;
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};

use super::PrimitiveEdit;
use crate::app::Signex;
use crate::app::core::typed_mm::length_with_unit_mm;
use crate::panels::pcb_primitive_properties::{PrimitiveField, PrimitiveTarget, parse_number};

/// The pad mask `field` names, if it is one of the Pad panel's.
pub(super) fn mask_kind(field: PrimitiveField) -> Option<MaskKind> {
    match field {
        PrimitiveField::PasteMask => Some(MaskKind::Paste),
        PrimitiveField::SolderMask => Some(MaskKind::Solder),
        _ => None,
    }
}

/// Whether `target` is pads, placed or free.
pub(super) fn is_pad_target(target: &PrimitiveTarget) -> bool {
    matches!(
        target.items.first(),
        Some(ItemRef::Pad { .. } | ItemRef::FreePad(_))
    )
}

/// An Expansion typed as `text`: `-40%` a percentage, a length with its
/// unit (`0.05mm`, `2mil`) a length, a bare number in `unit_of`'s unit.
pub(super) fn typed_value(text: &str, unit_of: MaskValue) -> Option<MaskValue> {
    let text = text.trim();
    if let Some(pct) = text.strip_suffix('%') {
        return parse_number(pct).map(|pct| MaskValue::Percent { pct });
    }
    if let Some(mm) = length_with_unit_mm(text) {
        return Some(MaskValue::Length { mm });
    }
    let number = parse_number(text)?;
    Some(match unit_of {
        MaskValue::Percent { .. } => MaskValue::Percent { pct: number },
        MaskValue::Length { .. } => MaskValue::Length { mm: number },
    })
}

impl Signex {
    /// The edit `text` typed into the pad mask `kind` of `target` makes: a
    /// bare number is read in the unit the field shows, the first pad's
    /// current value's (a percentage for paste when there is none). `None`
    /// when it is no number.
    pub(super) fn typed_pad_mask(
        &self,
        target: &PrimitiveTarget,
        kind: MaskKind,
        text: &str,
    ) -> Option<PrimitiveEdit> {
        typed_pad_mask(self, target, kind, text)
    }
}

fn typed_pad_mask(
    app: &Signex,
    target: &PrimitiveTarget,
    kind: MaskKind,
    text: &str,
) -> Option<PrimitiveEdit> {
    let fallback = match kind {
        MaskKind::Paste => MaskValue::Percent { pct: 0.0 },
        MaskKind::Solder => MaskValue::ZERO,
    };
    let unit_of = app
        .document_state
        .pcb_board(&target.board)
        .and_then(|board| {
            let pad = match target.items.first()? {
                ItemRef::Pad { footprint, pad } => board
                    .footprints
                    .iter()
                    .find(|f| f.uuid == *footprint)?
                    .pads
                    .iter()
                    .find(|p| p.uuid == *pad)?,
                ItemRef::FreePad(id) => board.free.pads.iter().find(|p| p.uuid == *id)?,
                _ => return None,
            };
            Some(board.pad_mask_value(pad, kind))
        })
        .filter(|v| *v != MaskValue::ZERO)
        .unwrap_or(fallback);
    typed_value(text, unit_of).map(|value| PrimitiveEdit::PadMask(kind, Some(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_expansion_takes_its_suffix_or_the_shown_unit() {
        let pct = MaskValue::Percent { pct: -40.0 };
        let mm = MaskValue::Length { mm: 0.05 };
        assert_eq!(
            typed_value("-20", pct),
            Some(MaskValue::Percent { pct: -20.0 })
        );
        assert_eq!(typed_value("0.1", mm), Some(MaskValue::Length { mm: 0.1 }));
        assert_eq!(
            typed_value("-10 %", mm),
            Some(MaskValue::Percent { pct: -10.0 })
        );
        assert_eq!(
            typed_value("0.02mm", pct),
            Some(MaskValue::Length { mm: 0.02 })
        );
        assert_eq!(
            typed_value("2mil", pct),
            Some(MaskValue::Length { mm: 0.0508 })
        );
        assert_eq!(typed_value("wide", mm), None);
        assert_eq!(typed_value("widemm", mm), None);
    }
}
