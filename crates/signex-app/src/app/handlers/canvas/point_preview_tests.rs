//! A one-point tool's ghost is the object its click places (#4142): for
//! each kind the preview at the cursor equals what the click there adds to
//! the sheet, ids aside; where the click places nothing there is no ghost.

use signex_types::schematic::{
    ChildSheet, FillType, HarnessConnector, HarnessEntry, Junction, Point, SchematicSheet,
    SheetPin, Wire,
};

use super::drag_every_kind_tests::app_with_sheet;
use super::placement_tests::{click, doc, grid, shape_of};
use crate::app::{Message, Signex, Tool, ToolMessage};

fn id(n: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128(n)
}

fn pick(app: &mut Signex, tool: Tool) {
    let _ = app.update(Message::Tool(ToolMessage::SelectTool(tool)));
}

fn preview(app: &Signex, tool: Tool, cursor: Point) -> Option<SchematicSheet> {
    app.interaction_state
        .active_canvas()
        .point_tool_preview(tool, cursor)
}

/// The items of `after` that `before` does not hold as they are, in the
/// lists a one-point tool adds to; an edited connector or symbol counts. A
/// junction the wire-junction autoplacer mints after the click (`minted`) is
/// the engine's answer to the new geometry, not what the tool places, so it
/// is left out; a junction the Junction tool places is not minted and stays.
fn added_by_click(before: &SchematicSheet, after: &SchematicSheet) -> SchematicSheet {
    let after = &SchematicSheet {
        junctions: after
            .junctions
            .iter()
            .filter(|j| !j.minted)
            .cloned()
            .collect(),
        ..after.clone()
    };
    fn added<T: Clone + PartialEq>(before: &[T], after: &[T]) -> Vec<T> {
        after
            .iter()
            .filter(|x| !before.contains(x))
            .cloned()
            .collect()
    }
    let mut out = SchematicSheet {
        junctions: added(&before.junctions, &after.junctions),
        no_connects: added(&before.no_connects, &after.no_connects),
        no_erc_directives: added(&before.no_erc_directives, &after.no_erc_directives),
        directives: added(&before.directives, &after.directives),
        child_sheets: added(&before.child_sheets, &after.child_sheets),
        ..Default::default()
    };
    out.harness.connectors = added(&before.harness.connectors, &after.harness.connectors);
    out
}

/// Pick `tool` on `sheet`, read its preview at `cursor`, click there, and
/// assert the preview is what the click added.
fn assert_preview_is_placed(sheet: SchematicSheet, tool: Tool, cursor: Point) {
    let mut app = app_with_sheet(sheet);
    pick(&mut app, tool);
    let previewed = preview(&app, tool, cursor).expect("the tool shows what it places");
    let before = doc(&app).clone();
    click(&mut app, (cursor.x, cursor.y));
    let placed = added_by_click(&before, doc(&app));
    assert_ne!(
        shape_of(&placed),
        shape_of(&SchematicSheet::default()),
        "{tool:?}: the click places something"
    );
    assert_eq!(shape_of(&previewed), shape_of(&placed), "{tool:?}");
}

fn wire_sheet() -> SchematicSheet {
    let mut s = SchematicSheet::default();
    s.wires.push(Wire {
        uuid: id(1),
        start: grid(10.0, 20.0),
        end: grid(30.0, 20.0),
        ..Default::default()
    });
    s
}

fn connector_sheet() -> SchematicSheet {
    let mut s = SchematicSheet::default();
    s.harness.connectors.push(HarnessConnector {
        uuid: id(1),
        harness_type: "SPI_BUS".into(),
        position: grid(40.0, 40.0),
        width: 10.16,
        entry_pitch: 2.54,
        rotation: 0.0,
        entries: vec![HarnessEntry {
            uuid: id(2),
            name: "SCK".into(),
        }],
        locked: false,
    });
    s
}

fn symbol_sheet() -> SchematicSheet {
    let corner = grid(30.0, 30.0);
    let mut s = SchematicSheet::default();
    s.child_sheets.push(ChildSheet {
        uuid: id(1),
        name: "Child".into(),
        filename: "child.snxsch".into(),
        position: corner,
        size: (25.4, 25.4),
        stroke_width: 0.12,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![SheetPin {
            uuid: id(2),
            name: "P1".into(),
            direction: "input".into(),
            position: Point::new(corner.x, corner.y + 12.7),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: Default::default(),
        }],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    s
}

#[test]
fn a_junction_ghost_is_the_junction_the_click_places() {
    assert_preview_is_placed(SchematicSheet::default(), Tool::Junction, grid(12.0, 12.0));
}

#[test]
fn a_no_connect_ghost_is_the_flag_the_click_places() {
    assert_preview_is_placed(SchematicSheet::default(), Tool::NoConnect, grid(12.0, 14.0));
}

#[test]
fn a_no_erc_ghost_is_the_directive_the_click_places() {
    let at = grid(14.0, 12.0);
    assert_preview_is_placed(SchematicSheet::default(), Tool::NoErcDirective, at);
}

#[test]
fn a_diff_pair_ghost_is_the_directive_the_click_places() {
    assert_preview_is_placed(SchematicSheet::default(), Tool::DiffPair, grid(15.0, 15.0));
}

#[test]
fn a_net_parameters_ghost_on_a_wire_is_the_flag_the_click_places() {
    assert_preview_is_placed(wire_sheet(), Tool::NetParameters, grid(20.0, 20.0));
}

#[test]
fn a_harness_entry_ghost_is_the_connector_the_click_leaves() {
    assert_preview_is_placed(connector_sheet(), Tool::HarnessEntry, grid(40.0, 42.0));
}

#[test]
fn a_sheet_entry_ghost_is_the_symbol_the_click_leaves() {
    assert_preview_is_placed(symbol_sheet(), Tool::SheetEntry, grid(50.0, 35.0));
}

#[test]
fn where_the_click_places_nothing_there_is_no_ghost() {
    let mut on_junction = SchematicSheet::default();
    on_junction.junctions.push(Junction {
        uuid: id(1),
        position: grid(12.0, 12.0),
        diameter: 0.0,
        minted: false,
        unknown: Default::default(),
        unknown_columns: Default::default(),
    });
    let far = grid(5.0, 5.0);
    let cases = [
        (on_junction, Tool::Junction, grid(12.0, 12.0)),
        (wire_sheet(), Tool::NetParameters, far),
        (connector_sheet(), Tool::HarnessEntry, far),
        (symbol_sheet(), Tool::SheetEntry, far),
        (SchematicSheet::default(), Tool::Wire, far),
    ];
    for (sheet, tool, cursor) in cases {
        let mut app = app_with_sheet(sheet);
        pick(&mut app, tool);
        assert!(
            preview(&app, tool, cursor).is_none(),
            "{tool:?} at {cursor:?}"
        );
    }
}
