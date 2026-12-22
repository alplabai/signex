//! A dragged harness connector or harness wire is in the moving layer and is
//! drawn there by its own drawing code (#4142): a connector alone, a wire
//! alone, and a connector moved with its wire. The frame comes from the real
//! drag path (the ghost and its walk) and equals the full split's.

use signex_types::schematic::{
    HarnessConnector, HarnessEntry, HarnessWire, Point, SCHEMATIC_HARNESS_STROKE_MM,
    SchematicSheet, SelectedItem, SelectedKind,
};
use signex_types::theme::{ThemeId, canvas_colors};
use uuid::Uuid;

use super::super::drag_preview::GhostState;
use super::{DragFrame, moved_item_ids, split_ghost};
use crate::schematic_runtime::{ScreenTransform, build_renderer_snapshot};
use signex_renderer::schematic::SchematicSnapshot as Primitives;

const CONNECTOR: u128 = 1;
const ENTRY: u128 = 2;
const WIRE: u128 = 3;

/// A connector with one entry and a harness wire leaving its tip.
fn sheet() -> SchematicSheet {
    let connector = HarnessConnector {
        uuid: Uuid::from_u128(CONNECTOR),
        harness_type: "SPI_BUS".into(),
        position: Point::new(20.32, 20.32),
        width: 10.16,
        entry_pitch: 2.54,
        rotation: 0.0,
        entries: vec![HarnessEntry {
            uuid: Uuid::from_u128(ENTRY),
            name: "SCK".into(),
        }],
        locked: false,
    };
    let tip = connector.tip_point();
    let mut sheet = SchematicSheet::default();
    sheet.harness.wires.push(HarnessWire {
        uuid: Uuid::from_u128(WIRE),
        start: tip,
        end: Point::new(tip.x + 20.32, tip.y),
        locked: false,
    });
    sheet.harness.connectors.push(connector);
    sheet
}

/// The frame a drag of `selection` by 5.08 mm right draws, through the
/// ghost the canvas builds; checked against the full split.
fn drag_frame(sheet: &SchematicSheet, selection: &[SelectedItem]) -> DragFrame {
    let (dx, dy) = (5.08, 0.0);
    let mut ghost = GhostState::default();
    let moved = ghost.refresh_with(sheet, 1, selection, dx, dy);
    let frame = ghost
        .ready_frame(1, selection, dx, dy)
        .expect("a ready frame");
    let full = split_ghost(sheet, &moved, &moved_item_ids(sheet, selection));
    let json = |s: &SchematicSheet| serde_json::to_value(s).expect("sheet serialises");
    assert_eq!(
        json(&frame.moving),
        json(&full.moving),
        "the walk is the split"
    );
    frame
}

fn drawn(sheet: &SchematicSheet) -> Primitives {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = iced::Rectangle::new(
        iced::Point::new(-10_000.0, -10_000.0),
        iced::Size::new(20_000.0, 20_000.0),
    );
    let colors = canvas_colors(ThemeId::GraphiteLight);
    build_renderer_snapshot(sheet, &transform, &colors, bounds, None, Default::default())
}

/// The connector is in the moving layer, drawn with its body (and tip), its
/// entry tab, its entry name and its type name.
fn assert_connector_drawn(frame: &DragFrame) {
    let moving = &frame.moving;
    let ids: Vec<Uuid> = moving.harness.connectors.iter().map(|c| c.uuid).collect();
    assert_eq!(ids, [Uuid::from_u128(CONNECTOR)], "the connector moves");
    let p = drawn(moving);
    let polygons = p.polygons.len();
    assert!(polygons >= 2, "body and entry tab: {polygons}");
    let texts: Vec<&str> = p.labels.iter().map(|t| t.content.as_str()).collect();
    assert!(texts.contains(&"SCK"), "the entry name: {texts:?}");
    assert!(texts.contains(&"SPI_BUS"), "the type name: {texts:?}");
}

/// The harness wire is in the moving layer, drawn as a harness-weight path.
fn assert_wire_drawn(frame: &DragFrame) {
    let moving = &frame.moving;
    let ids: Vec<Uuid> = moving.harness.wires.iter().map(|w| w.uuid).collect();
    assert_eq!(ids, [Uuid::from_u128(WIRE)], "the harness wire moves");
    let p = drawn(moving);
    let harness_weight = SCHEMATIC_HARNESS_STROKE_MM as f32;
    let weights: Vec<f32> = p.wires.iter().map(|w| w.width_mm).collect();
    assert!(
        weights.iter().any(|w| (w - harness_weight).abs() < 1e-6),
        "the harness wire's path: {weights:?}"
    );
}

fn item(n: u128, kind: SelectedKind) -> SelectedItem {
    SelectedItem::new(Uuid::from_u128(n), kind)
}

#[test]
fn a_dragged_harness_connector_is_drawn_in_the_moving_layer() {
    let sheet = sheet();
    let frame = drag_frame(&sheet, &[item(CONNECTOR, SelectedKind::HarnessConnector)]);
    assert_connector_drawn(&frame);
    assert!(frame.skip.contains(&Uuid::from_u128(CONNECTOR)));
}

#[test]
fn a_dragged_harness_wire_is_drawn_in_the_moving_layer() {
    let sheet = sheet();
    let frame = drag_frame(&sheet, &[item(WIRE, SelectedKind::HarnessWire)]);
    assert_wire_drawn(&frame);
    assert!(frame.skip.contains(&Uuid::from_u128(WIRE)));
}

#[test]
fn a_harness_connector_dragged_with_its_wire_draws_both_in_the_moving_layer() {
    let sheet = sheet();
    let selection = [
        item(CONNECTOR, SelectedKind::HarnessConnector),
        item(WIRE, SelectedKind::HarnessWire),
    ];
    let frame = drag_frame(&sheet, &selection);
    assert_connector_drawn(&frame);
    assert_wire_drawn(&frame);
}
