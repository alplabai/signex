//! The boxes of a part's shown parameter texts (#4070), so a click selects
//! one on its own as it selects the designator or value: each boxed on the
//! words the canvas draws (`drawn_value::drawn_field_text`), at the text's
//! own point, size, font and turn.

use super::*;

/// One box per parameter text of `symbol` that draws, keyed by the text's
/// own id (`SelectedKind::SymbolParamField`).
pub(super) fn parameter_bounds<'s>(
    snapshot: &'s SchematicRenderSnapshot,
    symbol: &'s Symbol,
    widths: WireWidths<'s>,
) -> impl Iterator<Item = ItemBound> + 's {
    let document_family = snapshot.font_family.as_deref();
    symbol.field_texts.iter().filter_map(move |field| {
        let words = drawn_value::drawn_field_text(
            &snapshot.symbols,
            symbol,
            field,
            widths.special_strings,
            widths.designator_standard,
            widths.variant_values,
        )?;
        // No stored width: a parameter text has no slot in the sheet's
        // width tables, so it is measured live.
        let bbox = text_prop_aabb_with(
            None,
            TextField::SymbolValue,
            &words,
            &field.text,
            symbol,
            document_family,
        );
        Some(ItemBound {
            item: SelectedItem::new(field.uuid, SelectedKind::SymbolParamField),
            bbox,
            anchor: field.text.position,
        })
    })
}
