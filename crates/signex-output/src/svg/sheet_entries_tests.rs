//! #4073: a plain sheet entry prints as a tab with its name; a harness-typed
//! entry on the same symbol is left to `harness` and prints once.

use std::path::PathBuf;

use signex_types::schematic::{ChildSheet, Point, SchematicSheet, SheetPin, sheet_entry_shape};
use uuid::Uuid;

use super::super::{SvgElement, SvgRenderContext};
use crate::SheetSnapshot;
use crate::pdf::PdfOptions;

const PLAIN: u128 = 2;
const TYPED: u128 = 3;

fn pin(n: u128, name: &str, y: f64) -> SheetPin {
    SheetPin {
        uuid: Uuid::from_u128(n),
        name: name.into(),
        direction: "input".into(),
        position: Point::new(241.3, y),
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    }
}

/// The issue's top sheet: `Child` at 241.3,33.02 to 271.78,66.04 with a
/// plain `RESET` input, and a `BUS` entry typed `SPI_BUS`.
fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    sheet.child_sheets.push(ChildSheet {
        uuid: Uuid::from_u128(1),
        name: "Child".into(),
        filename: "child.snxsch".into(),
        position: Point::new(241.3, 33.02),
        size: (30.48, 33.02),
        stroke_width: 0.0,
        fill: Default::default(),
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![pin(PLAIN, "RESET", 58.42), pin(TYPED, "BUS", 45.72)],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    sheet
        .harness
        .entry_types
        .insert(Uuid::from_u128(TYPED), "SPI_BUS".into());
    sheet
}

fn page(sheet: SchematicSheet) -> Vec<SvgElement> {
    let snapshot = SheetSnapshot {
        path: PathBuf::from("top.snxsch"),
        schematic: sheet,
        sheet_name: "Top".to_string(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    };
    let opts = PdfOptions::default();
    SvgRenderContext::from_sheet(&snapshot, &opts, 420.0, 297.0, 1.0, None).elements
}

fn texts(elements: &[SvgElement]) -> Vec<String> {
    elements
        .iter()
        .filter_map(|e| match e {
            SvgElement::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// The face alias and size a printed text takes.
fn face_of(elements: &[SvgElement], wanted: &str) -> (&'static str, f32) {
    elements
        .iter()
        .find_map(|e| match e {
            SvgElement::Text {
                text,
                font_alias,
                size_pt,
                ..
            } if text == wanted => Some((*font_alias, *size_pt)),
            _ => None,
        })
        .expect("printed")
}

/// #4400: a set font picks the bundled face and size of that text only; an
/// unset one keeps the face and size it always had.
#[test]
fn each_sheet_text_prints_in_its_own_font() {
    let plain = page(sheet());
    assert_eq!(face_of(&plain, "Child"), ("F1", 8.5));
    assert_eq!(face_of(&plain, "child.snxsch"), ("F1", 7.5));
    assert_eq!(face_of(&plain, "RESET").0, "F3");

    let bold = signex_types::schematic::SheetTextFont {
        style: signex_types::schematic::TextStyle {
            bold: true,
            italic: false,
        },
        ..Default::default()
    };
    let mut styled = sheet();
    let child = &mut styled.child_sheets[0];
    child.name_font = bold.clone();
    child.filename_font.family = Some("Iosevka".into());
    child.pins[0].font = bold;
    child.pins[0].font.size = Some(2.54);
    let printed = page(styled);
    assert_eq!(face_of(&printed, "Child"), ("F2", 8.5));
    assert_eq!(face_of(&printed, "child.snxsch"), ("F3", 7.5));
    let (alias, size) = face_of(&printed, "RESET");
    assert_eq!(alias, "F4");
    assert!(size > face_of(&plain, "RESET").1, "{size}");
}

#[test]
fn a_plain_entry_prints_its_name_and_a_typed_one_only_its_harness_tab() {
    let printed = texts(&page(sheet()));
    assert_eq!(
        printed.iter().filter(|t| *t == "RESET").count(),
        1,
        "{printed:?}"
    );
    assert!(
        !printed.iter().any(|t| t == "BUS"),
        "a typed entry is the harness's: {printed:?}"
    );
    assert!(printed.iter().any(|t| t == "SPI_BUS"), "{printed:?}");
}

#[test]
fn a_plain_entry_prints_its_tab_from_the_shared_shape() {
    let with = page(sheet());
    let mut bare = sheet();
    bare.child_sheets[0]
        .pins
        .retain(|p| p.uuid != Uuid::from_u128(PLAIN));
    let without = page(bare);
    let paths = |elements: &[SvgElement]| {
        elements
            .iter()
            .filter(|e| matches!(e, SvgElement::Path { .. }))
            .count()
    };
    assert_eq!(paths(&with), paths(&without) + 1, "one tab outline");
    // The extra path is the shared shape: its corners and a close.
    let shape = sheet_entry_shape(&sheet().child_sheets[0], &pin(PLAIN, "RESET", 58.42));
    let lengths = |elements: &[SvgElement]| -> Vec<usize> {
        elements
            .iter()
            .filter_map(|e| match e {
                SvgElement::Path { commands, .. } => Some(commands.len()),
                _ => None,
            })
            .collect()
    };
    let count = |elements: &[SvgElement]| {
        lengths(elements)
            .into_iter()
            .filter(|n| *n == shape.outline.len() + 1)
            .count()
    };
    assert_eq!(count(&with), count(&without) + 1);
}
