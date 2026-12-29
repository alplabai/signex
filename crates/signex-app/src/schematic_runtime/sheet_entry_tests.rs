//! #4073: on the canvas a plain sheet entry is a tab with its name, from the
//! shape the export prints too, not a faint dot; a harness-typed entry keeps
//! its own drawing.

use super::*;
use signex_types::schematic::{ChildSheet, SchematicSheet, SheetPin, sheet_entry_shape};

const PLAIN: u128 = 2;
const TYPED: u128 = 3;

fn pin(n: u128, name: &str, y: f64) -> SheetPin {
    SheetPin {
        uuid: uuid::Uuid::from_u128(n),
        name: name.into(),
        direction: "input".into(),
        position: Point::new(20.0, y),
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    }
}

fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    sheet.child_sheets.push(ChildSheet {
        uuid: uuid::Uuid::from_u128(1),
        name: "Child".into(),
        filename: "child.snxsch".into(),
        position: Point::new(20.0, 20.0),
        size: (40.0, 30.0),
        stroke_width: 0.0,
        fill: Default::default(),
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![pin(PLAIN, "RESET", 30.0), pin(TYPED, "BUS", 40.0)],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    sheet
        .harness
        .entry_types
        .insert(uuid::Uuid::from_u128(TYPED), "SPI_BUS".into());
    sheet
}

/// The size, bold and italic a text is drawn with.
fn drawn(sheet: &SchematicSheet, content: &str) -> (f32, bool, bool) {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 1.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
    let snap =
        build_renderer_snapshot(sheet, &transform, &colors, bounds, None, Default::default());
    let text = snap
        .parameter_texts
        .iter()
        .find(|t| t.content == content)
        .expect("drawn");
    (text.size_mm, text.bold, text.italic)
}

/// #4400: the name and an entry are drawn in their own size and cut; unset
/// ones as before.
#[test]
fn a_sheet_name_and_entry_are_drawn_in_their_font() {
    let plain = sheet();
    let entry_mm = signex_types::schematic::SCHEMATIC_TEXT_MM as f32;
    assert_eq!(drawn(&plain, "Child"), (1.05, false, false));
    assert_eq!(drawn(&plain, "RESET"), (entry_mm, false, false));

    let mut styled = sheet();
    let child = &mut styled.child_sheets[0];
    child.name_font.size = Some(2.0);
    child.name_font.style.bold = true;
    child.pins[0].font.size = Some(3.0);
    child.pins[0].font.style.italic = true;
    assert_eq!(drawn(&styled, "Child"), (2.0, true, false));
    assert_eq!(drawn(&styled, "RESET"), (3.0, false, true));
}

#[test]
fn a_plain_sheet_entry_is_drawn_as_its_tab_and_name() {
    let sheet = sheet();
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 1.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
    let snap = build_renderer_snapshot(
        &sheet,
        &transform,
        &colors,
        bounds,
        None,
        Default::default(),
    );
    let name = snap
        .parameter_texts
        .iter()
        .find(|t| t.content == "RESET")
        .expect("the entry's name is drawn");
    let shape = sheet_entry_shape(&sheet.child_sheets[0], &pin(PLAIN, "RESET", 30.0));
    assert_eq!(
        name.position,
        [shape.name_at.x as f32, shape.name_at.y as f32]
    );
    let tab: Vec<[f32; 2]> = shape
        .outline
        .iter()
        .map(|p| [p.x as f32, p.y as f32])
        .collect();
    assert!(
        snap.polygons.iter().any(|p| p.vertices == tab),
        "the tab is the shared shape"
    );
    assert!(
        !snap.junctions.iter().any(|j| j.center == [20.0, 30.0]),
        "no dot for the plain entry"
    );
    assert!(
        snap.junctions.iter().any(|j| j.center == [20.0, 40.0]),
        "the typed entry keeps its dot under the harness tab"
    );
    assert!(
        !snap.parameter_texts.iter().any(|t| t.content == "BUS"),
        "a typed entry is drawn by the harness"
    );
}
