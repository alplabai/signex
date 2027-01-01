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
        style: Default::default(),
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

/// The active variant's own value for a shown parameter is drawn in place of
/// the sheet's, keyed by the text's id (#4070).
#[test]
fn a_variant_parameter_value_is_drawn() {
    let sheet = sheet(false);
    let values = signex_output::DrawnValueMap::from([(uuid::Uuid::from_u128(1), "5%".into())]);
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let snap = build_renderer_snapshot(
        &sheet,
        &transform,
        &canvas_colors(ThemeId::GraphiteLight),
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
        None,
        SceneOverrides {
            variant_values: Some(&values),
            ..SceneOverrides::default()
        },
    );
    let texts: Vec<&str> = (snap.reference_value_texts.iter())
        .map(|t| t.content.as_str())
        .collect();
    assert!(texts.contains(&"Tolerance: 5%"), "{texts:?}");
    assert!(!texts.contains(&"Tolerance: 1%"), "{texts:?}");
}

#[test]
fn a_hidden_parameter_draws_nothing() {
    let texts = drawn(&sheet(true));
    assert!(
        texts.iter().all(|(c, ..)| !c.contains("Tolerance")),
        "{texts:?}"
    );
}

/// A click on a shown parameter text selects that text on its own, by its
/// own id (#4070); a hidden one is never hit, and its box is where the text
/// is drawn.
#[test]
fn a_click_on_a_parameter_text_selects_it_alone() {
    use signex_types::schematic::{SelectedItem, SelectedKind};
    let item = SelectedItem::new(uuid::Uuid::from_u128(1), SelectedKind::SymbolParamField);
    let designators = super::Designators::new();
    // Left/top justified at (22, 30), 2 mm high: just inside its first glyph.
    let hit = super::hit_test::hit_test(&sheet(false), &designators, 22.5, 31.0);
    assert_eq!(hit, Some(item));
    let hidden = super::hit_test::hit_test(&sheet(true), &designators, 22.5, 31.0);
    assert_ne!(hidden, Some(item));
    let widths = super::WireWidths::default();
    let shown = sheet(false);
    let boxes = super::item_boxes::ItemBoxes::new(&shown, &designators, widths).boxes(&[item]);
    let bbox = boxes[0].expect("the text is boxed");
    assert!(bbox.contains(22.5, 31.0) && bbox.min_x >= 21.0, "{bbox:?}");
}
