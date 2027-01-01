//! #4403 review: bold text in a family with no bold face is said once.

use super::*;
use signex_types::schematic::{Label, LabelType, Point, TextStyle};

const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};

/// Roboto is bundled, so it resolves on every machine.
fn sheet(style: TextStyle) -> SchematicSheet {
    let label = |text: &str| Label {
        font_family: Some("Roboto".into()),
        style,
        ..Label::new(text, Point::new(10.0, 10.0), LabelType::Net)
    };
    SchematicSheet {
        labels: vec![label("SDA"), label("SCL")],
        ..Default::default()
    }
}

#[test]
fn a_bold_text_in_a_family_without_bold_is_named_once_with_its_weight() {
    let found = unheld_bold(&sheet(BOLD), |_, _| Some(500));
    assert_eq!(
        found,
        vec![UnheldBold {
            family: "Roboto".into(),
            weight: 500,
            italic: false,
        }]
    );
}

/// #4403 review: a bold italic text in a family whose upright bold is there
/// but whose bold italic is not is named as lacking the bold italic face.
#[test]
fn a_bold_italic_text_with_only_an_upright_bold_names_the_italic_face() {
    let bold_italic = TextStyle {
        bold: true,
        italic: true,
    };
    let found = unheld_bold(&sheet(bold_italic), |_, italic| {
        Some(if italic { 400 } else { 700 })
    });
    assert_eq!(
        found,
        vec![UnheldBold {
            family: "Roboto".into(),
            weight: 400,
            italic: true,
        }]
    );
}

#[test]
fn a_family_with_bold_or_no_face_or_no_bold_text_is_not_named() {
    assert!(unheld_bold(&sheet(BOLD), |_, _| Some(700)).is_empty());
    assert!(unheld_bold(&sheet(BOLD), |_, _| Some(600)).is_empty());
    assert!(unheld_bold(&sheet(BOLD), |_, _| None).is_empty());
    assert!(unheld_bold(&sheet(TextStyle::default()), |_, _| Some(400)).is_empty());
}

/// #4403 review: a sheet symbol's name, file name and entries (#4400) are
/// bold texts too; each alone names its family.
#[test]
fn a_bold_sheet_symbol_text_names_its_family() {
    use signex_types::schematic::{ChildSheet, SheetPin, SheetTextFont};

    let font = SheetTextFont {
        family: Some("Roboto".into()),
        size: None,
        style: BOLD,
    };
    let child = || -> ChildSheet {
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::nil(), "name": "Power", "filename": "power.snxsch",
            "position": {"x": 0.0, "y": 0.0}, "size": [20.0, 10.0]
        }))
        .expect("child sheet")
    };
    let pin = || -> SheetPin {
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::nil(), "name": "VIN", "position": {"x": 0.0, "y": 2.54}
        }))
        .expect("sheet entry")
    };
    let mut by_name = child();
    by_name.name_font = font.clone();
    let mut by_file = child();
    by_file.filename_font = font.clone();
    let mut by_entry = child();
    by_entry.pins.push(SheetPin {
        font: font.clone(),
        ..pin()
    });
    for one in [by_name, by_file, by_entry] {
        let sheet = SchematicSheet {
            child_sheets: vec![one],
            ..Default::default()
        };
        let found = unheld_bold(&sheet, |_, _| Some(500));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].family, "Roboto");
    }
    let plain = SchematicSheet {
        child_sheets: vec![child()],
        ..Default::default()
    };
    assert!(unheld_bold(&plain, |_, _| Some(500)).is_empty());
}

#[test]
fn the_reporter_says_a_family_once_per_scope() {
    let mut reporter = crate::fonts::document_report::MissingFontReporter::default();
    let held = |_: &str, _: bool| Some(500);
    let sheet = sheet(BOLD);
    assert_eq!(reporter.claim_unheld_bold("p", &sheet, held).len(), 1);
    assert!(reporter.claim_unheld_bold("p", &sheet, held).is_empty());
    assert_eq!(reporter.claim_unheld_bold("q", &sheet, held).len(), 1);
    reporter.forget("p");
    assert_eq!(reporter.claim_unheld_bold("p", &sheet, held).len(), 1);
}

/// #4435: a bold text in a part's library body is a bold text too.
#[test]
fn a_bold_body_text_in_a_family_without_bold_is_named() {
    use signex_types::schematic::{Graphic, HAlign, LibGraphic, LibSymbol, Symbol, VAlign};
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:Ref" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Text {
            text: "VREF".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: 1.27,
            bold: true,
            italic: false,
            font_family: Some("Roboto".into()),
            justify_h: HAlign::Left,
            justify_v: VAlign::Bottom,
        },
        authored_fill: None,
    });
    let mut sheet = SchematicSheet {
        symbols: vec![Symbol {
            lib_id: lib.id.clone(),
            ..Symbol::default()
        }],
        ..Default::default()
    };
    sheet.lib_symbols.insert(lib.id.clone(), lib);

    let found = unheld_bold(&sheet, |_, _| Some(500));
    assert_eq!(
        found,
        vec![UnheldBold {
            family: "Roboto".into(),
            weight: 500,
            italic: false,
        }]
    );
}
