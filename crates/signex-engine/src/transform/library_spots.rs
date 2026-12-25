//! A new part's designator and value at the spots its library symbol stores
//! (#4157).

use signex_types::schematic::{
    FieldAnchors, HAlign, LibSymbol, Point, Symbol, SymbolTransform, TextProp, VAlign,
};

use super::autoplace::place_fields_for_new_symbol;

/// Place the fields of `symbol`, a part about to be placed from `lib`: the
/// designator and value whose spot `spots` holds go there, transformed with
/// the part's rotation and mirror as its body is; every other field is
/// autoplaced exactly as [`place_fields_for_new_symbol`] does, stacked as if
/// the spotted fields were not there. A part with a spotted field is marked
/// user placed, so later turns and mirrors carry its texts with the body
/// instead of autoplacing them (the dragged-text rule, #4070). Nothing about
/// the spots is kept on the part. A part already marked user placed keeps
/// its texts, as the autoplacer leaves them.
pub fn place_fields_at_library_spots(symbol: &mut Symbol, lib: &LibSymbol, spots: FieldAnchors) {
    if symbol.fields_user_placed {
        return;
    }
    let reference = finite(spots.reference).and_then(|at| Some((at, symbol.ref_text.take()?)));
    let value = finite(spots.value).and_then(|at| Some((at, symbol.val_text.take()?)));
    place_fields_for_new_symbol(symbol, lib);
    if reference.is_none() && value.is_none() {
        return;
    }
    let transform = SymbolTransform::from_symbol(symbol);
    if let Some((at, text)) = reference {
        symbol.ref_text = Some(at_spot(text, at, &transform));
    }
    if let Some((at, text)) = value {
        symbol.val_text = Some(at_spot(text, at, &transform));
    }
    symbol.fields_autoplaced = false;
    symbol.fields_user_placed = true;
}

/// A spot that is not a finite point is no spot.
fn finite(spot: Option<Point>) -> Option<Point> {
    spot.filter(|p| p.x.is_finite() && p.y.is_finite())
}

/// `text` with its top-left corner on `local`, read along the part
/// (`field_effective_style` turns it with the body when drawn).
fn at_spot(mut text: TextProp, local: Point, transform: &SymbolTransform) -> TextProp {
    text.position = transform.apply(local);
    text.rotation = 0.0;
    text.justify_h = HAlign::Left;
    text.justify_v = VAlign::Top;
    text
}
