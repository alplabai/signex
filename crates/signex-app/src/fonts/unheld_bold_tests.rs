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
            weight: 500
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
