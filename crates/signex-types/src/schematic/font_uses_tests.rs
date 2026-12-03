//! #3455, mockup row 205: the texts a sheet draws in each family.

use uuid::Uuid;

use super::{
    FontUses, HAlign, Label, LabelType, Point, SchematicSheet, Symbol, TextNote, TextProp, VAlign,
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
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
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
