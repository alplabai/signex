//! #4070: a part's shown parameter texts draw on the canvas with the words,
//! point and size the export prints; hidden ones draw nothing.

use iced::Rectangle;
use signex_types::schematic::{HAlign, Point, SchematicSheet, Symbol, TextProp, VAlign};
use signex_types::theme::{ThemeId, canvas_colors};

use super::{SceneOverrides, ScreenTransform, build_renderer_snapshot};

fn sheet(hidden: bool) -> SchematicSheet {
    let mut symbol = Symbol {
        uuid: uuid::Uuid::now_v7(),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(20.0, 20.0),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    let mut text = symbol.new_field_text("Tolerance", uuid::Uuid::from_u128(1));
    text.show_name = true;
    text.text = TextProp {
        position: Point::new(22.0, 30.0),
        rotation: 0.0,
        font_size: 2.0,
        font_family: None,
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        hidden,
    };
    symbol.field_texts.push(text);
    let mut sheet = SchematicSheet::default();
    sheet.symbols.push(symbol);
    sheet
}

fn drawn(sheet: &SchematicSheet) -> Vec<(String, [f32; 2], f32)> {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let snap = build_renderer_snapshot(
        sheet,
        &transform,
        &canvas_colors(ThemeId::GraphiteLight),
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
        None,
        SceneOverrides::default(),
    );
    snap.reference_value_texts
        .iter()
        .map(|t| (t.content.clone(), t.position, t.size_mm))
        .collect()
}

#[test]
fn a_shown_parameter_draws_at_its_own_point_and_size() {
    let texts = drawn(&sheet(false));
    let tolerance = texts
        .iter()
        .find(|(content, ..)| content == "Tolerance: 1%")
        .unwrap_or_else(|| panic!("not drawn: {texts:?}"));
    assert_eq!(tolerance.1, [22.0, 30.0]);
    assert_eq!(tolerance.2, 2.0);
}

#[test]
fn a_hidden_parameter_draws_nothing() {
    let texts = drawn(&sheet(true));
    assert!(
        texts.iter().all(|(c, ..)| !c.contains("Tolerance")),
        "{texts:?}"
    );
}
