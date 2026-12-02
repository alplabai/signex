//! #3217: the dim of a cross-probe from the notebook is the PCB "dim
//! others" amount; AutoFocus and the net highlight keep the fixed dim.

use std::collections::HashSet;

use iced::Rectangle;
use signex_types::schematic::{
    FillType, Graphic, LibGraphic, LibSymbol, Point, SchematicSheet, Wire,
};
use signex_types::theme::{ThemeId, canvas_colors};

use super::*;

/// Two parts with a 10 x 4 mm body and one wire; the first part's id.
fn sheet() -> (SchematicSheet, uuid::Uuid) {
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
    let probed = uuid::Uuid::from_u128(1);
    let mut sheet = SchematicSheet::default();
    for (id, reference, x) in [(probed, "R7", 20.0), (uuid::Uuid::from_u128(2), "R8", 60.0)] {
        sheet.symbols.push(Symbol {
            uuid: id,
            lib_id: lib.id.clone(),
            reference: reference.into(),
            position: Point::new(x, 20.0),
            ..Symbol::default()
        });
    }
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.wires.push(Wire {
        uuid: uuid::Uuid::from_u128(3),
        start: Point::new(0.0, 40.0),
        end: Point::new(80.0, 40.0),
        ..Wire::default()
    });
    (sheet, probed)
}

fn drawn(sheet: &SchematicSheet, focus: Option<&FocusSet>) -> RendererSnapshot {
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
        focus,
        SceneOverrides::default(),
    )
}

/// The alpha of each body outline, in part order, and of the wire.
fn alphas(snap: &RendererSnapshot) -> (Vec<f32>, f32) {
    let outlines = snap
        .polygons
        .iter()
        .filter_map(|p| p.stroke_color.map(|c| c[3]))
        .collect();
    let wire = snap.wires[0].explicit_color.expect("the wire's ink")[3];
    (outlines, wire)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn a_cross_probe_dims_the_rest_by_the_pcb_amount_and_keeps_the_part_bright() {
    let (sheet, probed) = sheet();
    let (full_outlines, full_wire) = alphas(&drawn(&sheet, None));
    let body = full_outlines[0];
    assert!(close(full_outlines[1], body));
    for (percent, factor) in [(30u8, 0.7f32), (80, 0.2)] {
        let focus = FocusSet::new(HashSet::from([probed])).dimmed_by_percent(percent);
        let (outlines, wire) = alphas(&drawn(&sheet, Some(&focus)));
        assert_eq!(outlines.len(), 2, "two body outlines at {percent} %");
        assert!(close(outlines[0], body), "R7 undimmed at {percent} %");
        assert!(
            close(outlines[1], body * factor),
            "R8 at {percent} %: {} vs {}",
            outlines[1],
            body * factor
        );
        assert!(close(wire, full_wire * factor), "the wire at {percent} %");
    }
}

#[test]
fn autofocus_and_the_net_highlight_keep_the_fixed_dim() {
    let (sheet, probed) = sheet();
    let (full_outlines, _) = alphas(&drawn(&sheet, None));
    let (outlines, _) = alphas(&drawn(
        &sheet,
        Some(&FocusSet::new(HashSet::from([probed]))),
    ));
    assert!(close(outlines[0], full_outlines[0]));
    assert!(close(outlines[1], full_outlines[1] * FOCUS_DIM_ALPHA));
}
