//! #3765 erc-2: one rule run builds the sheet's merged connectivity once, and
//! a rule that anchors new points does not change the nets the next one reads.

use super::*;
use crate::context::{ErcChildSheet, ErcSheetPin, LABEL_MERGES};

fn output_pin(at: Point) -> ErcSheetPin {
    ErcSheetPin {
        uuid: Uuid::now_v7(),
        name: "OUT".into(),
        position: at,
        direction: "output".into(),
        connected: false,
    }
}

fn sheet(name: &str, pins: Vec<ErcSheetPin>) -> ErcChildSheet {
    ErcChildSheet {
        uuid: Uuid::now_v7(),
        name: name.into(),
        filename: "child.snxsch".into(),
        position: pt(0.0, 0.0),
        pins,
    }
}

#[test]
fn a_sheet_run_merges_the_labels_once() {
    let mut c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(0.0, 20.0), pt(10.0, 20.0)),
        ],
        vec![],
        vec![
            net_label("SDA", pt(0.0, 0.0)),
            global_label("I2C_SDA", pt(10.0, 0.0)),
            power_label("VCC", pt(0.0, 20.0)),
        ],
        vec![power_port("+3V3", pt(10.0, 20.0))],
    );
    c.child_sheets = vec![
        sheet("A", vec![output_pin(pt(0.0, 0.0))]),
        sheet("B", vec![output_pin(pt(10.0, 0.0))]),
    ];
    let before = LABEL_MERGES.with(|n| n.get());
    let _ = crate::engine::run_all(&c);
    let builds = LABEL_MERGES.with(|n| n.get()) - before;
    assert_eq!(builds, 1, "one run built the sheet's nets {builds} times");
}

#[test]
fn anchoring_a_sheet_pin_leaves_the_shared_nets_as_they_were() {
    // A `VCC` port taps nothing at (10, 0), inside wire A, and joins wire B
    // by name through the other `VCC` port, so wire A and wire B are two
    // nets. An output sheet pin at (10, 0) anchors to wire A, which joins
    // them in the rule's own copy only.
    let mut c = ctx(
        vec![
            wire(pt(0.0, 0.0), pt(20.0, 0.0)),
            wire(pt(0.0, 30.0), pt(10.0, 30.0)),
        ],
        vec![],
        vec![],
        vec![
            power_port_with_tip("VCC", pt(10.0, -5.0), pt(10.0, 0.0)),
            power_port_with_tip("VCC", pt(0.0, 35.0), pt(0.0, 30.0)),
        ],
    );
    c.child_sheets = vec![
        sheet("A", vec![output_pin(pt(10.0, 0.0))]),
        sheet("B", vec![output_pin(pt(50.0, 50.0))]),
    ];
    let mut nets = SheetNets::new(&c);
    let apart = |nets: &mut SheetNets| {
        let full = nets.full();
        full.root_of(&pt(0.0, 0.0)) != full.root_of(&pt(0.0, 30.0))
    };
    assert!(apart(&mut nets), "wires A and B start as two nets");
    sheet_pin_direction_conflict_with(&c, &nets, &mut Vec::new());
    assert!(
        apart(&mut nets),
        "the rule's anchoring leaked into the shared nets"
    );
}
