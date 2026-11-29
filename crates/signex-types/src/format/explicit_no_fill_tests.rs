//! A placed body's explicit No fill (#2511) writes `snxsch/1.7`; its fill
//! colour (#2512) rides without a token; a sheet with neither keeps its
//! bytes and its lower token.

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{AuthoredFill, FillType, Graphic, LibGraphic, LibSymbol, Point, Symbol};

fn body(fill: FillType, authored_fill: Option<AuthoredFill>) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:box"}"#).unwrap();
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-2.0, -2.0),
            end: Point::new(2.0, 2.0),
            width: 0.25,
            fill,
        },
        authored_fill,
    });
    lib
}

fn save_with(lib: LibSymbol) -> String {
    let mut sheet = empty_sheet();
    let lib_id = lib.id.clone();
    let body_ref = sheet.embed_body(lib).unwrap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(1),
        lib_id,
        body_ref,
        ..Default::default()
    });
    SnxSchematic::new(sheet).write_string().unwrap()
}

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

#[test]
fn an_explicit_no_fill_writes_1_7_and_round_trips() {
    let text = save_with(body(FillType::None, Some(AuthoredFill::NoFill)));
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_EXPLICIT_NO_FILL),
        "{text}"
    );
    let back = SnxSchematic::parse(&text).unwrap();
    assert!(!back.is_from_newer_minor());
    let graphic = &back.sheet.lib_symbols.values().next().unwrap().graphics[0];
    assert!(graphic.is_explicitly_unfilled());
    assert_eq!(back.write_string().unwrap(), text, "byte for byte");
}

/// A sheet with both a curve drawing (`snxsch/1.5`, #1267) and a body
/// marked No fill writes the higher token, 1.7, which carries both.
#[test]
fn a_curve_sheet_with_a_no_fill_body_writes_1_7() {
    use crate::schematic::{CurveShape, SchCurve, SchDrawing};
    let mut sheet = empty_sheet();
    let lib = body(FillType::None, Some(AuthoredFill::NoFill));
    let lib_id = lib.id.clone();
    let body_ref = sheet.embed_body(lib).unwrap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(1),
        lib_id,
        body_ref,
        ..Default::default()
    });
    sheet.drawings.push(SchDrawing::Curve(SchCurve::new(
        uuid::Uuid::from_u128(2),
        CurveShape::Ellipse {
            center: Point::new(25.4, 25.4),
            radius_x: 7.62,
            radius_y: 5.08,
        },
        0.25,
    )));
    let text = SnxSchematic::new(sheet).write_string().unwrap();
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_EXPLICIT_NO_FILL),
        "{text}"
    );
    let back = SnxSchematic::parse(&text).unwrap();
    assert!(!back.is_from_newer_minor());
    assert_eq!(back.sheet.drawings.len(), 1, "the curve is kept");
    assert_eq!(back.write_string().unwrap(), text, "byte for byte");

    // Without the No fill body the same curve writes 1.5.
    let mut curve_only = back.sheet.clone();
    curve_only.symbols.clear();
    curve_only.lib_symbols.clear();
    let text = SnxSchematic::new(curve_only).write_string().unwrap();
    assert!(starts_with_token(&text, SNXSCH_FORMAT_CURVES), "{text}");
}

#[test]
fn a_fill_colour_round_trips_without_a_new_token() {
    let rgba = [10, 20, 30, 255];
    let text = save_with(body(FillType::Background, Some(AuthoredFill::Color(rgba))));
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    let back = SnxSchematic::parse(&text).unwrap();
    let graphic = &back.sheet.lib_symbols.values().next().unwrap().graphics[0];
    assert_eq!(graphic.fill_color(), Some(rgba));
    assert_eq!(back.write_string().unwrap(), text, "byte for byte");
}

#[test]
fn a_body_without_an_authored_fill_writes_no_key_and_the_low_token() {
    let text = save_with(body(FillType::None, None));
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    assert!(!text.contains("authored_fill"), "{text}");
}

/// A build that reads up to 1.6 would fill the shape with the body fill, so
/// it must see 1.7 as a newer minor and refuse to save it.
#[test]
fn a_build_before_1_7_opens_an_explicit_no_fill_read_only() {
    let before = FormatVersion {
        current: SNXSCH_FORMAT_BUS_STYLE,
        readable: &[
            "snxsch/1",
            SNXSCH_FORMAT_V1,
            SNXSCH_FORMAT_NO_ERC_RULES,
            SNXSCH_FORMAT_REFINEMENT,
            SNXSCH_FORMAT_BUS_STYLE,
        ],
        ..SNXSCH_VERSION
    };
    assert!(before.is_newer_minor(SNXSCH_FORMAT_EXPLICIT_NO_FILL));
    assert!(before.refuse_save(SNXSCH_FORMAT_EXPLICIT_NO_FILL).is_err());
}
