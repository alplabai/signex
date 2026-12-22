//! #4074: the nets one edit joined, split or renamed, on the #4046 sheet
//! (R1, R2, R3 with their pins 1 wired together, R1.2 on an unnamed stub,
//! R2.2 and R3.2 on stubs labelled GND, each stub from x = 25 to x = 35).

use signex_types::schematic::{Junction, Point, SchematicSheet, Wire};
use uuid::Uuid;

use super::*;
use crate::join_cases::label_port_join::{
    LABEL_R2_2, LABEL_R3_2, R1, WIRE_PIN1_B, labels_only, labels_only_r3_1_wired,
};

fn junction(sheet: &mut SchematicSheet, x: f64, y: f64) {
    sheet.junctions.push(Junction {
        uuid: Uuid::now_v7(),
        position: Point::new(x, y),
        ..Default::default()
    });
}

/// The fixture with a wire at x = 30 from y = 10 to y = 50, crossing the
/// stubs of R1.2 (y = 20) and R2.2 (y = 40); a junction ties it to R2.2's
/// GND stub only.
fn crossing() -> SchematicSheet {
    let mut sheet = labels_only();
    sheet.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(30.0, 10.0),
        end: Point::new(30.0, 50.0),
        ..Default::default()
    });
    junction(&mut sheet, 30.0, 40.0);
    sheet
}

/// The netlist's name for the net R1's pin `pin` is on.
fn name_of_r1_pin(sheet: &SchematicSheet, pin: &str) -> String {
    let netlist = build_netlist(sheet);
    let net = (netlist.nets.iter())
        .find(|net| (net.terminals.iter()).any(|t| t.symbol == R1 && t.pin == pin));
    net.expect("R1's pin is on a net").name.clone()
}

#[test]
fn a_junction_where_wires_of_two_nets_cross_joins_them() {
    let before = crossing();
    let mut after = crossing();
    junction(&mut after, 30.0, 20.0);
    let changes = sheet_net_changes(&before, &after);
    let mut from = vec![name_of_r1_pin(&before, "2"), "GND".to_string()];
    from.sort();
    assert_eq!(changes.joined.len(), 1, "{changes:?}");
    assert_eq!(changes.joined[0].into, "GND", "{changes:?}");
    let mut joined_from = changes.joined[0].from.clone();
    joined_from.sort();
    assert_eq!(joined_from, from, "{changes:?}");
    assert!(changes.split.is_empty(), "{changes:?}");
    // The other nets were only renumbered, if at all: no rename.
    assert!(changes.renamed.is_empty(), "{changes:?}");
}

#[test]
fn a_junction_on_a_wire_of_one_net_changes_no_net() {
    let before = crossing();
    let mut after = crossing();
    junction(&mut after, 30.0, 45.0);
    let changes = sheet_net_changes(&before, &after);
    assert!(changes.is_empty(), "{changes:?}");
}

#[test]
fn deleting_the_wire_that_bridged_a_net_splits_it() {
    // R3.1 keeps its own stub: both sides keep a wired pin.
    let before = labels_only_r3_1_wired();
    let mut after = labels_only_r3_1_wired();
    after.wires.retain(|w| w.uuid != WIRE_PIN1_B);
    let changes = sheet_net_changes(&before, &after);
    assert_eq!(changes.split.len(), 1, "{changes:?}");
    assert_eq!(changes.split[0].from, name_of_r1_pin(&before, "1"));
    assert_eq!(changes.split[0].into.len(), 2, "{changes:?}");
    assert!(changes.joined.is_empty(), "{changes:?}");
    assert!(changes.renamed.is_empty(), "{changes:?}");
}

#[test]
fn deleting_the_end_wire_that_leaves_a_pin_unwired_is_no_split() {
    // Rule: docs/PROVENANCE.md, "Net changes" (a pin the step left unwired counts on neither side).
    let before = labels_only();
    let mut after = labels_only();
    after.wires.retain(|w| w.uuid != WIRE_PIN1_B);
    let changes = sheet_net_changes(&before, &after);
    assert!(changes.is_empty(), "{changes:?}");
}

#[test]
fn renaming_the_labels_of_a_net_renames_it() {
    let before = labels_only();
    let mut after = labels_only();
    for label in after.labels.iter_mut() {
        if label.uuid == LABEL_R2_2 || label.uuid == LABEL_R3_2 {
            label.text = "SDA".to_string();
        }
    }
    let changes = sheet_net_changes(&before, &after);
    assert_eq!(
        changes.renamed,
        [RenamedNet {
            from: "GND".to_string(),
            to: "SDA".to_string(),
        }]
    );
    assert!(changes.joined.is_empty() && changes.split.is_empty());
}

#[test]
fn the_same_sheet_changes_no_net() {
    assert!(sheet_net_changes(&labels_only(), &labels_only()).is_empty());
}
