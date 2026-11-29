//! `pin_detach` (#2691): only what ties the pin alone comes off.

use signex_types::schematic::{LabelType, NoConnect, SchematicSheet};
use uuid::Uuid;

use super::{PinDetach, pin_detach};
use crate::fixtures::multi_channel::{add_lib, place};
use crate::fixtures::{empty_sheet, junction, label, pt, wire};

const U1: u128 = 0x1;
const U2: u128 = 0x2;

/// A one-pin part U1 whose pin tip is at (10, 10).
fn sheet() -> SchematicSheet {
    let mut s = empty_sheet();
    add_lib(&mut s, "one");
    place(&mut s, U1, "U1", "one", pt(10.0, 10.0));
    s
}

fn wire_id(s: &mut SchematicSheet, n: u128, a: (f64, f64), b: (f64, f64)) -> Uuid {
    let id = Uuid::from_u128(n);
    let mut w = wire(pt(a.0, a.1), pt(b.0, b.1));
    w.uuid = id;
    s.wires.push(w);
    id
}

fn detach(s: &SchematicSheet) -> Option<PinDetach> {
    pin_detach(s, Uuid::from_u128(U1), pt(10.0, 10.0))
}

#[test]
fn a_bare_pin_has_nothing_to_take_off() {
    assert_eq!(detach(&sheet()), Some(PinDetach::default()));
    assert!(detach(&sheet()).is_some_and(|d| d.is_empty()));
}

#[test]
fn a_label_on_the_bare_tip_comes_off() {
    let mut s = sheet();
    let mut l = label("SDA", pt(10.0, 10.0), LabelType::Net);
    l.uuid = Uuid::from_u128(0x50);
    s.labels.push(l);
    s.no_connects.push(NoConnect {
        uuid: Uuid::from_u128(0x60),
        position: pt(10.0, 10.0),
    });
    let d = detach(&s).expect("the label is the pin's alone");
    assert_eq!(d.labels, vec![Uuid::from_u128(0x50)]);
    assert_eq!(d.no_connects, vec![Uuid::from_u128(0x60)]);
    assert!(d.wires.is_empty());
}

#[test]
fn the_pins_own_run_comes_off_through_its_corners_to_the_next_connection() {
    let mut s = sheet();
    // U1 pin -> corner (20,10) -> corner (20,20) -> T at (30,20) on a wire
    // with a junction.
    let a = wire_id(&mut s, 0x10, (10.0, 10.0), (20.0, 10.0));
    let b = wire_id(&mut s, 0x11, (20.0, 10.0), (20.0, 20.0));
    let c = wire_id(&mut s, 0x12, (20.0, 20.0), (30.0, 20.0));
    wire_id(&mut s, 0x13, (30.0, 20.0), (40.0, 20.0));
    wire_id(&mut s, 0x14, (30.0, 20.0), (30.0, 30.0));
    s.junctions.push(junction(pt(30.0, 20.0)));
    let d = detach(&s).expect("the run is the pin's alone");
    assert_eq!(d.wires, vec![a, b, c]);
}

#[test]
fn a_label_on_the_runs_loose_end_comes_off_with_it() {
    let mut s = sheet();
    let a = wire_id(&mut s, 0x10, (10.0, 10.0), (20.0, 10.0));
    let mut l = label("SDA", pt(20.0, 10.0), LabelType::Net);
    l.uuid = Uuid::from_u128(0x50);
    s.labels.push(l);
    let d = detach(&s).expect("the run and its label are the pin's alone");
    assert_eq!(d.wires, vec![a]);
    assert_eq!(d.labels, vec![Uuid::from_u128(0x50)]);
}

#[test]
fn a_run_to_another_pin_stops_at_that_pin() {
    let mut s = sheet();
    place(&mut s, U2, "U2", "one", pt(30.0, 10.0));
    let a = wire_id(&mut s, 0x10, (10.0, 10.0), (30.0, 10.0));
    assert_eq!(detach(&s).map(|d| d.wires), Some(vec![a]));
}

#[test]
fn a_shared_tip_or_a_tapped_run_keeps_the_pin_tied() {
    // Two wires at the tip.
    let mut s = sheet();
    wire_id(&mut s, 0x10, (10.0, 10.0), (20.0, 10.0));
    wire_id(&mut s, 0x11, (10.0, 10.0), (10.0, 20.0));
    assert_eq!(detach(&s), None, "two wires");

    // A wire passing through the tip.
    let mut s = sheet();
    wire_id(&mut s, 0x10, (0.0, 10.0), (20.0, 10.0));
    assert_eq!(detach(&s), None, "a wire through the tip");

    // A label on the wire end at the tip names the wire's net too.
    let mut s = sheet();
    wire_id(&mut s, 0x10, (10.0, 10.0), (20.0, 10.0));
    s.labels.push(label("SDA", pt(10.0, 10.0), LabelType::Net));
    assert_eq!(detach(&s), None, "a label on the wire");

    // A label on the inside of the run.
    let mut s = sheet();
    wire_id(&mut s, 0x10, (10.0, 10.0), (30.0, 10.0));
    s.labels.push(label("SDA", pt(20.0, 10.0), LabelType::Net));
    assert_eq!(detach(&s), None, "a tap inside the run");

    // Another pin on the same tip.
    let mut s = sheet();
    place(&mut s, U2, "U2", "one", pt(10.0, 10.0));
    assert_eq!(detach(&s), None, "pin on pin");
}
