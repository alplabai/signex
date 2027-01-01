//! #4070: a part's shown parameter text has a layout box, measured as the
//! value's is (the same words, face, anchor and turn give the same box) and
//! at its own size; a hidden one, one on a power port and a sheet with no
//! parameter texts give none.

use signex_erc::LayoutText;
use signex_types::schematic::{HAlign, Point, SchematicSheet, Symbol, TextProp, VAlign};
use uuid::Uuid;

use super::sheet_layout;

const TEXT_ID: Uuid = Uuid::from_u128(0x4070_0101);

fn prop(at: Point, font_size: f64, hidden: bool) -> TextProp {
    TextProp {
        position: at,
        rotation: 0.0,
        font_size,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden,
    }
}

/// R1 whose value and `Tolerance` are both `1%`; its value is drawn at
/// (100, 90), its Tolerance text at `at` in `font_size`.
fn sheet_with(at: Point, font_size: f64, hidden: bool) -> (SchematicSheet, Symbol) {
    let mut sym = Symbol {
        uuid: Uuid::from_u128(0x4070_0100),
        lib_id: "T:Nowhere".into(),
        reference: "R1".into(),
        value: "1%".into(),
        position: Point::new(100.0, 80.0),
        val_text: Some(prop(Point::new(100.0, 90.0), 1.27, false)),
        ..Symbol::default()
    };
    sym.fields.insert("Tolerance".into(), "1%".into());
    let mut text = sym.new_field_text("Tolerance", TEXT_ID);
    text.text = prop(at, font_size, hidden);
    sym.field_texts.push(text);
    let sheet = SchematicSheet {
        paper_size: "A4".into(),
        symbols: vec![sym.clone()],
        ..SchematicSheet::default()
    };
    (sheet, sym)
}

#[test]
fn a_parameter_text_is_measured_as_the_value_is() {
    // Where the value is and at the size it is measured at.
    let (sheet, sym) = sheet_with(Point::new(100.0, 90.0), 1.27, false);
    let layout = sheet_layout(&sheet, None);
    let value = layout.text_boxes[&(sym.uuid, LayoutText::Value)];
    let parameter = layout.text_boxes[&(sym.uuid, LayoutText::Parameter(TEXT_ID))];
    assert_eq!(parameter, value);
}

#[test]
fn a_parameter_text_is_measured_at_its_own_size() {
    let (small, sym) = sheet_with(Point::new(100.0, 70.0), 1.27, false);
    let (large, _) = sheet_with(Point::new(100.0, 70.0), 2.54, false);
    let key = (sym.uuid, LayoutText::Parameter(TEXT_ID));
    let small = sheet_layout(&small, None).text_boxes[&key];
    let large = sheet_layout(&large, None).text_boxes[&key];
    let width = |b: &signex_types::schematic::Aabb| b.max_x - b.min_x;
    let height = |b: &signex_types::schematic::Aabb| b.max_y - b.min_y;
    assert!((width(&large) - 2.0 * width(&small)).abs() < 1e-6);
    assert!((height(&large) - 2.0 * height(&small)).abs() < 1e-6);
    assert!(
        (small.min_x - 100.0).abs() < 1e-9,
        "a left-justified text starts at its point: {small:?}"
    );
}

#[test]
fn a_hidden_or_power_port_parameter_text_has_no_box() {
    let key = |sym: &Symbol| (sym.uuid, LayoutText::Parameter(TEXT_ID));
    let (hidden, sym) = sheet_with(Point::new(100.0, 70.0), 1.27, true);
    assert!(
        !sheet_layout(&hidden, None)
            .text_boxes
            .contains_key(&key(&sym))
    );
    let (mut power, sym) = sheet_with(Point::new(100.0, 70.0), 1.27, false);
    power.symbols[0].is_power = true;
    assert!(
        !sheet_layout(&power, None)
            .text_boxes
            .contains_key(&key(&sym))
    );
}

#[test]
fn a_sheet_without_parameter_texts_has_no_parameter_boxes() {
    let (mut sheet, sym) = sheet_with(Point::new(100.0, 70.0), 1.27, false);
    sheet.symbols[0].field_texts.clear();
    let layout = sheet_layout(&sheet, None);
    assert!(
        layout
            .text_boxes
            .keys()
            .all(|(_, which)| !matches!(which, LayoutText::Parameter(_))),
        "{:?}",
        layout.text_boxes
    );
    assert!(
        layout
            .text_boxes
            .contains_key(&(sym.uuid, LayoutText::Value))
    );
}
