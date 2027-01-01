//! #3665: a part's rotation and mirror and a field's rotation reach the
//! layout rules end to end. Each sheet is measured as Run ERC measures it and
//! the rules run on that layout; each overlap below exists only because the
//! transform is applied, so dropping one changes the findings.

use signex_erc::{ErcContext, RuleKind, Violation, engine};
use signex_types::schematic::{
    FillType, Graphic, HAlign, Label, LabelType, LibGraphic, LibSymbol, Point, SchematicSheet,
    Symbol, TextProp, VAlign,
};
use uuid::Uuid;

use super::sheet_layout;
use crate::template::Template;

/// A library body, the rectangle x -5..5, y -2..4 (Y up): its sheet box is
/// x 95..105, y 76..82 about (100, 80) unturned, and x 98..104, y 75..85
/// turned 90° and mirrored left to right (x 96..102 turned only).
fn box_lib() -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "T:Box" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-5.0, -2.0),
            end: Point::new(5.0, 4.0),
            width: 0.25,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    lib
}

fn part(n: u128, reference: &str, at: Point) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(n),
        lib_id: "T:Box".into(),
        reference: reference.into(),
        value: "10k".into(),
        position: at,
        ..Symbol::default()
    }
}

/// `R1` at (100, 80), turned and mirrored as given; `R2` at (108, 80) beside
/// it, which only its mirrored box reaches; `R3` at (100, 88) below it, which
/// only its turned box reaches. `R2` shows a long value at (120, 60), turned
/// as given: upright it runs down the sheet from there (x 120..122,
/// y 60..78), flat it runs right just above it (y up to 60). A net label
/// `SDA` at (119, 65) sits where only the upright value reaches.
fn sheet(rotation: f64, mirror: bool, value_rotation: f64) -> SchematicSheet {
    let mut r1 = part(0x3665_0301, "R1", Point::new(100.0, 80.0));
    r1.rotation = rotation;
    r1.mirror_y = mirror;
    let mut r2 = part(0x3665_0302, "R2", Point::new(108.0, 80.0));
    r2.value = "100k_0603_THIN_FILM_1PCT".into();
    r2.val_text = Some(TextProp {
        position: Point::new(120.0, 60.0),
        rotation: value_rotation,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden: false,
    });
    let r3 = part(0x3665_0303, "R3", Point::new(100.0, 88.0));
    let label = Label::with_id(
        Uuid::from_u128(0x3665_0310),
        "SDA",
        Point::new(119.0, 65.0),
        LabelType::Net,
    );
    let lib = box_lib();
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    };
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols = vec![r1, r2, r3];
    sheet.labels = vec![label];
    sheet
}

/// The part and text overlap findings on `sheet` as measured, sorted.
fn overlaps(sheet: &SchematicSheet) -> Vec<String> {
    let mut ctx = ErcContext::from_snapshot(sheet);
    ctx.layout = sheet_layout(sheet, Some(&Template::standard()));
    let mut found: Vec<String> = engine::run_all(&ctx)
        .into_iter()
        .map(Violation::from)
        .filter(|v| matches!(v.rule, RuleKind::PartOverlap | RuleKind::TextOverlap))
        .map(|v| v.message)
        .collect();
    found.sort();
    found
}

#[test]
fn a_turned_mirrored_part_overlaps_what_its_drawn_body_reaches() {
    assert_eq!(
        overlaps(&sheet(90.0, true, 90.0)),
        [
            "Parts 'R1' and 'R2' overlap",
            "Parts 'R1' and 'R3' overlap",
            "Value of 'R2' overlaps label 'SDA'",
        ]
    );
}

#[test]
fn without_its_mirror_the_part_misses_the_part_beside_it() {
    assert_eq!(
        overlaps(&sheet(90.0, false, 90.0)),
        [
            "Parts 'R1' and 'R3' overlap",
            "Value of 'R2' overlaps label 'SDA'",
        ]
    );
}

#[test]
fn unturned_the_part_misses_the_part_below_it() {
    let found = overlaps(&sheet(0.0, false, 90.0));
    assert!(
        !found.contains(&"Parts 'R1' and 'R3' overlap".to_string()),
        "{found:?}"
    );
}

#[test]
fn a_flat_value_misses_the_label_its_upright_one_covers() {
    let found = overlaps(&sheet(90.0, true, 0.0));
    assert!(
        !found.contains(&"Value of 'R2' overlaps label 'SDA'".to_string()),
        "{found:?}"
    );
}
