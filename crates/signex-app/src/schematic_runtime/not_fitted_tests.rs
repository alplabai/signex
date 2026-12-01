//! #1294 — a not-fitted part on the canvas: greyed, under a cross over its
//! body, in the same rule the PDF and SVG export draw with.

use std::collections::HashSet;

use iced::Rectangle;
use signex_types::schematic::{
    FillType, Graphic, LibGraphic, LibSymbol, NotFittedStyle, Point, SchematicSheet,
};
use signex_types::theme::{ThemeId, canvas_colors};

use super::*;

/// One part whose body is a 10 x 4 mm rectangle with no pins.
fn body_sheet() -> (SchematicSheet, uuid::Uuid) {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:Body" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 4.0),
            width: 0.0,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    let id = uuid::Uuid::now_v7();
    let mut sheet = SchematicSheet::default();
    sheet.symbols.push(Symbol {
        uuid: id,
        lib_id: lib.id.clone(),
        reference: "U1".into(),
        position: Point::new(20.0, 20.0),
        ..Symbol::default()
    });
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    (sheet, id)
}

fn drawn(sheet: &SchematicSheet, not_fitted: Option<&HashSet<uuid::Uuid>>) -> RendererSnapshot {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    build_renderer_snapshot(
        sheet,
        &transform,
        &canvas_colors(ThemeId::GraphiteLight),
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
        None,
        SceneOverrides {
            not_fitted,
            ..SceneOverrides::default()
        },
    )
}

/// The stroke colour of the body outline.
fn outline(snap: &RendererSnapshot) -> [f32; 4] {
    snap.polygons
        .iter()
        .find_map(|p| p.stroke_color)
        .expect("the body outline")
}

#[test]
fn a_not_fitted_part_draws_greyed_under_a_cross_and_others_as_before() {
    let (sheet, id) = body_sheet();
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let ink = to_rgba(to_iced(&colors.body));

    let plain = drawn(&sheet, Some(&HashSet::new()));
    assert_eq!(outline(&plain), ink);
    assert!(plain.wires.is_empty(), "no pins, no cross");

    let crossed = drawn(&sheet, Some(&HashSet::from([id])));
    let grey = to_rgba(symbol::not_fitted_ink(
        to_iced(&colors.body),
        to_iced(&colors.paper),
    ));
    assert_eq!(outline(&crossed), grey);
    let lib = &sheet.lib_symbols["L:Body"];
    let [a, b] = signex_types::schematic::not_fitted_cross(lib, &sheet.symbols[0]).expect("a body");
    // The cross is in the theme's error ink, not greyed (decision of
    // 2026-11-25).
    let error = to_rgba(to_iced(&colors.erc_error));
    assert_ne!(error, ink, "fixture: the error ink is not the body ink");
    let strokes: Vec<([f32; 2], [f32; 2])> = crossed
        .wires
        .iter()
        .inspect(|w| assert_eq!(w.explicit_color, Some(error), "the cross is the error ink"))
        .map(|w| (w.p0, w.p1))
        .collect();
    let point = |p: Point| [p.x as f32, p.y as f32];
    assert_eq!(
        strokes,
        vec![(point(a.0), point(a.1)), (point(b.0), point(b.1))]
    );
}

#[test]
fn no_set_draws_every_part_as_fitted() {
    let (sheet, _) = body_sheet();
    let snap = drawn(&sheet, None);
    assert!(snap.wires.is_empty());
}

/// [`drawn`] with U1 not fitted, drawn in `style`.
fn drawn_as(sheet: &SchematicSheet, id: uuid::Uuid, style: NotFittedStyle) -> RendererSnapshot {
    let set = HashSet::from([id]);
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    build_renderer_snapshot(
        sheet,
        &transform,
        &canvas_colors(ThemeId::GraphiteLight),
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
        None,
        SceneOverrides {
            not_fitted: Some(&set),
            not_fitted_style: style,
            ..SceneOverrides::default()
        },
    )
}

fn texts_of(snap: &RendererSnapshot) -> Vec<&str> {
    snap.reference_value_texts
        .iter()
        .chain(&snap.parameter_texts)
        .map(|t| t.content.as_str())
        .collect()
}

/// #3393: each of the seven styles draws what its card in Variant Manager
/// ▸ Settings... shows, on the canvas.
#[test]
fn each_not_fitted_style_draws_its_look_on_the_canvas() {
    let (sheet, id) = body_sheet();
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let ink = to_rgba(to_iced(&colors.body));
    let grey = to_rgba(symbol::not_fitted_ink(
        to_iced(&colors.body),
        to_iced(&colors.paper),
    ));
    let error = to_rgba(to_iced(&colors.erc_error));

    // The default draws as before: greyed under a cross.
    let default = drawn_as(&sheet, id, NotFittedStyle::default());
    assert_eq!(outline(&default), grey);
    assert_eq!(default.wires.len(), 2);

    let hidden = drawn_as(&sheet, id, NotFittedStyle::Hidden);
    assert!(hidden.polygons.is_empty() && hidden.wires.is_empty());
    assert!(
        !texts_of(&hidden).contains(&"U1"),
        "not even its designator"
    );

    let greyed = drawn_as(&sheet, id, NotFittedStyle::Greyed);
    assert_eq!(outline(&greyed), grey);
    assert!(greyed.wires.is_empty(), "no cross");

    let cross = drawn_as(&sheet, id, NotFittedStyle::Cross);
    assert_eq!(outline(&cross), ink, "drawn as fitted");
    assert_eq!(cross.wires.len(), 2);
    assert!(cross.wires.iter().all(|w| w.explicit_color == Some(error)));

    let boxed = drawn_as(&sheet, id, NotFittedStyle::Outline);
    assert!(
        boxed.polygons.iter().all(|p| p.stroke_color.is_none()),
        "no body"
    );
    assert_eq!(boxed.wires.len(), 4, "the dashed box's four edges");
    for wire in &boxed.wires {
        assert_eq!(wire.explicit_color, Some(grey));
        assert_eq!(
            boxed.wire_line_styles.get(&wire.id),
            Some(&NetLineStyle::Dashed)
        );
    }
    assert!(texts_of(&boxed).contains(&"U1"), "the designator stays");

    for (style, badge) in [(NotFittedStyle::Marked, "NF"), (NotFittedStyle::Delta, "Δ")] {
        let marked = drawn_as(&sheet, id, style);
        assert_eq!(outline(&marked), ink, "{style:?}: drawn as fitted");
        assert!(marked.wires.is_empty(), "{style:?}: no cross");
        let mark = marked
            .parameter_texts
            .iter()
            .find(|t| t.content == badge)
            .unwrap_or_else(|| panic!("{style:?}: the {badge} badge"));
        // Above and right of the body's top right corner, U1 at (20, 20)
        // with a 10 x 4 mm body.
        assert_eq!(mark.position, [30.0, 16.0], "{style:?}");
    }
    let nf = drawn_as(&sheet, id, NotFittedStyle::Marked);
    let mark = nf
        .parameter_texts
        .iter()
        .find(|t| t.content == "NF")
        .unwrap();
    assert_eq!(mark.color, error, "the NF mark is the error ink");
}
