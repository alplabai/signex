//! #4157 — a part placed from a library symbol that stores its designator and
//! value spots starts with both there, through the real place-from-library
//! path, marked user placed; a turned or mirrored ghost turns them with the
//! body, and one undo takes the sheet back byte for byte.

use signex_app::app::{EditMsg, Message};
use signex_library::primitive::Symbol;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{HAlign, Point, SymbolTransform, VAlign};

use crate::library_place_symbol::{
    PLACE_AT, app_with_library, arm, click, doc, fixture, fixture_with_symbol, place,
    two_unit_symbol,
};

const REF_SPOT: [f64; 2] = [-2.54, 12.7];
const VALUE_SPOT: [f64; 2] = [2.54, 12.7];

fn symbol_with_spots() -> Symbol {
    let mut s = two_unit_symbol();
    s.designator_pos = Some(REF_SPOT);
    s.comment_pos = Some(VALUE_SPOT);
    s
}

fn sheet_text(app: &signex_app::app::Signex) -> String {
    SnxSchematic::new(doc(app).clone())
        .write_string()
        .expect("write")
}

/// Both fields of the placed part sit at the stored spots, as its body is
/// placed, read left to right in the symbol's frame.
fn assert_at_spots(symbol: &signex_types::schematic::Symbol) {
    let transform = SymbolTransform::from_symbol(symbol);
    for (name, text, [x, y]) in [
        ("designator", &symbol.ref_text, REF_SPOT),
        ("value", &symbol.val_text, VALUE_SPOT),
    ] {
        let text = text.as_ref().expect(name);
        let want = transform.apply(Point::new(x, y));
        assert!(
            (text.position.x - want.x).abs() < 1e-9 && (text.position.y - want.y).abs() < 1e-9,
            "{name} at {:?}, want {want:?}",
            text.position
        );
        assert_eq!(
            (text.justify_h, text.justify_v),
            (HAlign::Left, VAlign::Top)
        );
    }
}

#[test]
fn a_placed_part_starts_with_its_fields_at_the_library_spots() {
    let f = fixture_with_symbol("lib", symbol_with_spots());
    let mut app = app_with_library(&f);
    let before = sheet_text(&app);
    place(&mut app, &f);

    let placed = doc(&app).symbols[0].clone();
    assert_at_spots(&placed);
    // The texts are user placed, as a dragged text is; no spot is stored.
    assert!(placed.fields_user_placed);
    assert!(!placed.fields_autoplaced);
    assert!(!sheet_text(&app).contains("field_anchors"));

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(sheet_text(&app), before, "undo restores the sheet");
}

#[test]
fn a_turned_and_mirrored_ghost_carries_the_spots_with_the_body() {
    let f = fixture_with_symbol("lib", symbol_with_spots());
    let mut app = app_with_library(&f);
    arm(&mut app, &f);
    let _ = app.update(Message::Edit(EditMsg::RotateSelectedCounterclockwise));
    let _ = app.update(Message::Edit(EditMsg::MirrorSelectedY));
    click(&mut app, PLACE_AT);

    let placed = doc(&app).symbols[0].clone();
    assert_eq!(placed.rotation, 90.0);
    assert!(placed.mirror_y);
    assert_at_spots(&placed);
}

/// Negative: a symbol that stores no spot places its fields as before,
/// autoplaced and centred.
#[test]
fn a_symbol_without_spots_still_autoplaces_its_fields() {
    let f = fixture();
    let mut app = app_with_library(&f);
    place(&mut app, &f);

    let placed = doc(&app).symbols[0].clone();
    assert!(!placed.fields_user_placed);
    let body = doc(&app).body_of(&placed).expect("body").clone();
    let mut again = placed.clone();
    signex_engine::place_fields_for_new_symbol(&mut again, &body);
    for (now, autoplaced) in [
        (&placed.ref_text, &again.ref_text),
        (&placed.val_text, &again.val_text),
    ] {
        let (now, autoplaced) = (
            now.as_ref().expect("field"),
            autoplaced.as_ref().expect("field"),
        );
        // The autoplacer never anchors a text by its top-left corner.
        assert_ne!((now.justify_h, now.justify_v), (HAlign::Left, VAlign::Top));
        assert_eq!(
            (now.justify_h, now.justify_v),
            (autoplaced.justify_h, autoplaced.justify_v)
        );
        assert!((now.position.x - autoplaced.position.x).abs() < 1e-9);
        assert!((now.position.y - autoplaced.position.y).abs() < 1e-9);
    }
}
