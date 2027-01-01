//! #4157: a part whose library symbol stores its designator and value spots
//! starts with both there and marked user placed, so it turns and mirrors
//! them with its body; only a field with no spot is autoplaced, and nothing
//! about the spots is written to the sheet.

use signex_engine::{
    Command, Engine, MirrorAxis, PlacementPayload, SelectionTransform,
    place_fields_at_library_spots, place_fields_for_new_symbol,
};
use signex_types::format::SnxSchematic;
use signex_types::object_id::SequentialIds;
use signex_types::schematic::{
    FieldAnchors, FillType, Graphic, HAlign, LibGraphic, LibSymbol, Point, SCHEMATIC_TEXT_MM,
    SchematicSheet, SelectedItem, SelectedKind, Symbol, SymbolTransform, TextProp, VAlign,
};
use uuid::Uuid;

const REF_SPOT: Point = Point { x: -5.08, y: 5.08 };
const VALUE_SPOT: Point = Point { x: 0.0, y: 5.08 };

/// A 10.16 x 5.08 mm box around the origin, y-up symbol space.
fn body() -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "Test:Reg" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-5.08, -2.54),
            end: Point::new(5.08, 2.54),
            width: 0.0,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    lib
}

fn field() -> TextProp {
    TextProp {
        position: Point::new(0.0, 0.0),
        rotation: 0.0,
        font_size: SCHEMATIC_TEXT_MM,
        justify_h: HAlign::Center,
        justify_v: VAlign::default(),
        hidden: false,
        font_family: None,
        style: Default::default(),
    }
}

fn part() -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(0x4157),
        lib_id: "Test:Reg".into(),
        reference: "U3".into(),
        value: "REG".into(),
        unit: 1,
        ref_text: Some(field()),
        val_text: Some(field()),
        fields_autoplaced: true,
        ..Default::default()
    }
}

fn both() -> FieldAnchors {
    FieldAnchors {
        reference: Some(REF_SPOT),
        value: Some(VALUE_SPOT),
    }
}

/// `part()` with its fields placed as a library placement places them.
fn placed(spots: FieldAnchors) -> Symbol {
    let mut symbol = part();
    place_fields_at_library_spots(&mut symbol, &body(), spots);
    symbol
}

/// A part on the cursor, its fields placed as a library placement places them.
fn payload(spots: FieldAnchors) -> PlacementPayload {
    let lib = body();
    let mut fragment = SchematicSheet::default();
    fragment.symbols.push(placed(spots));
    fragment.lib_symbols.insert(lib.id.clone(), lib);
    PlacementPayload::new(fragment)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

/// Both fields sit at the spots the symbol stores, as the body is placed.
fn assert_at_spots(symbol: &Symbol) {
    let transform = SymbolTransform::from_symbol(symbol);
    for (name, text, spot) in [
        ("designator", &symbol.ref_text, REF_SPOT),
        ("value", &symbol.val_text, VALUE_SPOT),
    ] {
        let text = text.as_ref().expect(name);
        let want = transform.apply(spot);
        assert!(
            close(text.position, want),
            "{name} at {:?}, want {want:?}",
            text.position
        );
        assert_eq!(
            (text.justify_h, text.justify_v),
            (HAlign::Left, VAlign::Top)
        );
        assert_eq!(text.rotation, 0.0, "{name} turns with the part");
    }
}

#[test]
fn a_symbol_with_stored_spots_places_both_fields_there() {
    let symbol = placed(both());
    assert_at_spots(&symbol);
    // At the origin, unturned: the spot with its y flipped to the sheet.
    let reference = symbol.ref_text.as_ref().expect("designator").position;
    assert!(close(reference, Point::new(-5.08, -5.08)), "{reference:?}");
    let value = symbol.val_text.as_ref().expect("value").position;
    assert!(close(value, Point::new(0.0, -5.08)), "{value:?}");
    // Marked user placed, so a turn or mirror carries the texts along.
    assert!(symbol.fields_user_placed);
    assert!(!symbol.fields_autoplaced);
}

/// Negative: with no stored spot both fields autoplace exactly as before,
/// centred under the body, one line each, and the part is not user placed.
#[test]
fn a_symbol_without_stored_spots_still_autoplaces() {
    let symbol = placed(FieldAnchors::default());
    let mut before = part();
    place_fields_for_new_symbol(&mut before, &body());
    assert_eq!(symbol, before, "the same part as the autoplacer makes");
    assert!(!symbol.fields_user_placed);
    assert!(symbol.fields_autoplaced);
    let reference = symbol.ref_text.expect("designator");
    let value = symbol.val_text.expect("value");
    for text in [&reference, &value] {
        assert_eq!(
            (text.justify_h, text.justify_v),
            (HAlign::Center, VAlign::Top)
        );
        assert_eq!(text.position.x, 0.0);
        assert!(
            text.position.y > 2.54,
            "under the body: {:?}",
            text.position
        );
    }
    assert!(
        value.position.y > reference.position.y,
        "value on its own line"
    );
}

/// A field without a spot autoplaces alone; the one with a spot keeps it.
#[test]
fn only_the_field_without_a_spot_autoplaces() {
    let symbol = placed(FieldAnchors {
        reference: Some(REF_SPOT),
        value: None,
    });
    let reference = symbol.ref_text.expect("designator").position;
    assert!(close(reference, Point::new(-5.08, -5.08)), "{reference:?}");
    let mut plain = part();
    plain.val_text = None;
    place_fields_for_new_symbol(&mut plain, &body());
    let value = symbol.val_text.expect("value");
    let alone = plain.ref_text.expect("designator");
    assert_eq!(value.position, alone.position, "stacks as a lone field");
    assert_eq!(value.justify_h, HAlign::Center);
}

/// A spot that is not a finite point is no spot.
#[test]
fn a_non_finite_spot_autoplaces() {
    let symbol = placed(FieldAnchors {
        reference: Some(Point::new(f64::NAN, 1.0)),
        value: None,
    });
    assert_eq!(symbol, placed(FieldAnchors::default()));
}

#[test]
fn a_turned_placement_turns_the_spots_with_the_body() {
    for turned in [
        payload(both()).rotate(false).expect("turn"),
        payload(both()).rotate(true).expect("turn"),
        payload(both()).with_rotation(180.0).expect("turn"),
        payload(both()).with_rotation(270.0).expect("turn"),
    ] {
        let symbol = turned.lone_symbol().expect("part");
        assert_ne!(symbol.rotation, 0.0);
        assert_eq!(symbol.position, Point::new(0.0, 0.0), "turns in place");
        assert_at_spots(symbol);
    }
    let quarter = payload(both()).rotate(false).expect("turn");
    let reference = quarter.lone_symbol().expect("part").ref_text.clone();
    let at = reference.expect("designator").position;
    assert!(close(at, Point::new(-5.08, 5.08)), "{at:?}");
}

#[test]
fn a_mirrored_placement_mirrors_the_spots_with_the_body() {
    for axis in [MirrorAxis::Horizontal, MirrorAxis::Vertical] {
        let mirrored = payload(both()).mirror(axis).expect("mirror");
        let symbol = mirrored.lone_symbol().expect("part");
        assert!(symbol.mirror_x || symbol.mirror_y);
        assert_at_spots(symbol);
    }
    let flipped = payload(both())
        .mirror(MirrorAxis::Horizontal)
        .expect("mirror");
    let reference = flipped.lone_symbol().expect("part").ref_text.clone();
    let at = reference.expect("designator").position;
    assert!(close(at, Point::new(5.08, -5.08)), "{at:?}");
    // Turned after the mirror, the texts still follow the body.
    let both_ways = flipped.rotate(false).expect("turn");
    assert_at_spots(both_ways.lone_symbol().expect("part"));
}

/// A part whose fields the user placed keeps them, spot or not.
#[test]
fn user_placed_fields_ignore_the_spots() {
    let mut symbol = part();
    symbol.fields_user_placed = true;
    place_fields_at_library_spots(&mut symbol, &body(), both());
    assert_eq!(symbol.ref_text, Some(field()));
    assert_eq!(symbol.val_text, Some(field()));
}

fn empty_engine() -> Engine {
    Engine::new(SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    })
    .expect("engine")
}

fn text_of(engine: &Engine) -> String {
    SnxSchematic::new(engine.document().clone())
        .write_string()
        .expect("write")
}

fn engine_with(spots: FieldAnchors) -> Engine {
    let mut engine = empty_engine();
    let commands = payload(spots)
        .rotate(false)
        .expect("turn")
        .place_commands(Point::new(25.4, 25.4), &mut SequentialIds::default())
        .expect("commands");
    engine.execute_batch(commands).expect("place");
    engine
}

fn format_token(text: &str) -> &str {
    text.lines()
        .find(|line| line.contains("snxsch/"))
        .expect("format token")
}

/// One undo takes the placement back to the sheet as it was, byte for byte.
/// The spots are not written: the sheet carries the same format token as one
/// whose part has no spot, and a saved and reloaded part keeps its texts
/// through a later turn on the sheet.
#[test]
fn undo_of_the_placement_restores_the_sheet_byte_for_byte() {
    let before = text_of(&empty_engine());
    let mut engine = engine_with(both());
    let placed = engine.document().symbols[0].clone();
    assert_at_spots(&placed);

    let saved = text_of(&engine);
    let plain = text_of(&engine_with(FieldAnchors::default()));
    assert_eq!(format_token(&saved), format_token(&plain));
    assert!(!saved.contains("field_anchors"), "no spot is stored");
    let reloaded = SnxSchematic::parse(&saved).expect("parse").sheet;
    assert_eq!(reloaded.symbols[0].ref_text, placed.ref_text);
    assert_eq!(reloaded.symbols[0].val_text, placed.val_text);
    assert!(reloaded.symbols[0].fields_user_placed);

    engine
        .execute(Command::TransformSelection {
            items: vec![SelectedItem::new(placed.uuid, SelectedKind::Symbol)],
            centre: placed.position,
            transform: SelectionTransform::RotateCounterclockwise,
            keep_wires: false,
        })
        .expect("turn on the sheet");
    assert_at_spots(&engine.document().symbols[0]);

    engine.undo().expect("undo the turn");
    engine.undo().expect("undo the placement");
    assert_eq!(text_of(&engine), before);
}
