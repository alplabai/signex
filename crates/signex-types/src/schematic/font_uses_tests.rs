//! #3455, mockup row 205: the texts a sheet draws in each family.

use uuid::Uuid;

use super::{
    FontUses, Graphic, HAlign, Label, LabelType, LibGraphic, LibSymbol, Point, SchematicSheet,
    Symbol, SymbolFieldText, TextNote, TextProp, VAlign,
};

fn label(n: u128, family: Option<&str>) -> Label {
    Label {
        uuid: Uuid::from_u128(n),
        text: "NET".into(),
        position: Point { x: 1.0, y: 2.0 },
        rotation: 0.0,
        label_type: LabelType::Net,
        shape: String::new(),
        font_size: 1.27,
        font_family: family.map(str::to_string),
        style: Default::default(),
        justify: HAlign::Left,
        justify_v: VAlign::Bottom,
        unknown_columns: Default::default(),
        locked: false,
    }
}

fn prop(family: Option<&str>) -> TextProp {
    TextProp {
        position: Point { x: 5.0, y: 6.0 },
        rotation: 0.0,
        font_size: 1.27,
        font_family: family.map(str::to_string),
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden: false,
    }
}

fn note(family: Option<&str>) -> TextNote {
    TextNote {
        uuid: Uuid::from_u128(9),
        text: "note".into(),
        position: Point { x: 3.0, y: 4.0 },
        rotation: 0.0,
        font_size: 1.27,
        font_family: family.map(str::to_string),
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

/// A text names its family, or takes the sheet's default; without either it
/// counts for no family. Families match without case or outer spaces.
#[test]
fn each_text_counts_for_the_family_it_is_drawn_in() {
    let mut sheet = SchematicSheet {
        font_family: Some("Libertinus Sans".into()),
        labels: vec![label(1, None), label(2, Some("carrier sans "))],
        text_notes: vec![note(Some("Carrier Sans"))],
        symbols: vec![Symbol {
            uuid: Uuid::from_u128(3),
            ref_text: Some(prop(None)),
            val_text: Some(prop(Some("Carrier Sans"))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut uses = FontUses::default();
    uses.add_sheet(&sheet);
    assert_eq!(uses.texts_in("Libertinus Sans"), 2, "the label and R1");
    assert_eq!(uses.texts_in("CARRIER SANS"), 3);
    assert_eq!(uses.texts_in("Inter"), 0);

    sheet.font_family = None;
    let mut bare = FontUses::default();
    bare.add_sheet(&sheet);
    assert_eq!(bare.texts_in("Libertinus Sans"), 0, "no default, no use");
    assert_eq!(bare.texts_in("Carrier Sans"), 3);

    uses.add_sheet(&sheet);
    assert_eq!(uses.texts_in("Carrier Sans"), 6, "sheets add up");
}

/// A body text naming a family counts once per part that draws it; one
/// naming none does not, and neither does a body no part places.
#[test]
fn a_body_text_naming_a_family_counts_for_each_placed_part() {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "lib:note" })).expect("lib symbol");
    lib.graphics = [Some("Ghost Grotesk"), None]
        .into_iter()
        .map(|family| LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Text {
                text: "VREF".into(),
                position: Point { x: 0.0, y: 0.0 },
                rotation: 0.0,
                font_size: 1.27,
                bold: false,
                italic: false,
                font_family: family.map(str::to_string),
                justify_h: HAlign::Left,
                justify_v: VAlign::Bottom,
            },
            authored_fill: None,
        })
        .collect();
    let mut sheet = SchematicSheet {
        font_family: Some("Libertinus Sans".into()),
        ..Default::default()
    };
    sheet.lib_symbols.insert("lib:note".into(), lib);
    let mut unplaced = FontUses::default();
    unplaced.add_sheet(&sheet);
    assert_eq!(unplaced.texts_in("Ghost Grotesk"), 0);

    sheet.symbols = [3, 4]
        .map(|n| Symbol {
            uuid: Uuid::from_u128(n),
            lib_id: "lib:note".into(),
            unit: 1,
            ..Default::default()
        })
        .to_vec();
    let mut uses = FontUses::default();
    uses.add_sheet(&sheet);
    assert_eq!(uses.texts_in("Ghost Grotesk"), 2);
    assert_eq!(uses.texts_in("Libertinus Sans"), 0);
}

/// A shown parameter text counts for its family; a hidden one, or one of a
/// parameter the part no longer has, is not drawn and counts for none.
#[test]
fn a_shown_parameter_text_counts_for_its_family() {
    let mut symbol = Symbol {
        uuid: Uuid::from_u128(3),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    symbol.fields.insert("Power".into(), "0.1W".into());
    let text = |n: u128, name: &str, hidden: bool| SymbolFieldText {
        uuid: Uuid::from_u128(n),
        name: name.into(),
        show_name: false,
        text: TextProp {
            hidden,
            ..prop(Some("Ghost Grotesk"))
        },
    };
    symbol.field_texts = vec![
        text(4, "Tolerance", false),
        text(5, "Power", true),
        text(6, "Gone", false),
    ];
    let sheet = SchematicSheet {
        symbols: vec![symbol],
        ..Default::default()
    };
    let mut uses = FontUses::default();
    uses.add_sheet(&sheet);
    assert_eq!(uses.texts_in("Ghost Grotesk"), 1);
}
