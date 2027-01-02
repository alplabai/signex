//! Rubber-band moves of a pin that lists several pads (`1, 3`, #4424): the
//! guard knows the pin once, so it moves as a one-pad pin does.

use crate::rubber_band_tests::{
    add_label, add_resistor, add_wire, lib_pin, lib_symbol, mv, net_shape, place, symbol_item,
};
use crate::test_support::test_sheet;
use crate::{Engine, EngineNotice};
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

/// A two-pin part whose left pin (offset -5) is `left`, its right pin `9`.
fn add_part(sheet: &mut SchematicSheet, reference: &str, left: &str, at: Point) -> Uuid {
    let id = format!("P{left}");
    sheet
        .lib_symbols
        .entry(id.clone())
        .or_insert_with(|| lib_symbol(&id, vec![lib_pin(left, -5.0), lib_pin("9", 5.0)]));
    place(sheet, reference, &id, at)
}

/// The nets holding the moved part's left pin, by the other pins on them.
fn nets_of(engine: &Engine, part: Uuid) -> Vec<Vec<(Uuid, String)>> {
    (net_shape(engine.document()).into_iter())
        .map(|(_, pins)| pins)
        .filter(|pins| pins.iter().any(|(s, p)| *s == part && p != "9"))
        .map(|pins| pins.into_iter().filter(|(s, _)| *s != part).collect())
        .collect()
}

/// The left pin wired to R2.2; its wire cannot follow a move of +15 in y
/// without crossing R5's net, so it is left plain and bare.
fn left_bare(left: &str) -> (Engine, Uuid) {
    let mut sheet = test_sheet();
    let part = add_part(&mut sheet, "U1", left, Point::new(50.0, 50.0)); // 45/55
    add_resistor(&mut sheet, "R2", Point::new(25.0, 50.0)); // 20/30
    add_resistor(&mut sheet, "R5", Point::new(50.0, 90.0)); // 45/55 @ y90
    add_wire(&mut sheet, (30.0, 50.0), (45.0, 50.0));
    add_wire(&mut sheet, (45.0, 60.0), (45.0, 90.0));
    let mut engine = Engine::new(sheet).expect("engine");
    mv(&mut engine, vec![symbol_item(part)], 0.0, 15.0, true);
    (engine, part)
}

fn bare_pins(engine: &mut Engine) -> Vec<String> {
    (engine.take_notices().into_iter())
        .filter_map(|notice| match notice {
            EngineNotice::PinsLeftBare { pins } => Some(pins),
            _ => None,
        })
        .flatten()
        .map(|pin| pin.pin)
        .collect()
}

#[test]
fn a_pad_list_pin_moved_off_its_net_is_left_bare_as_a_one_pad_pin_is() {
    let (mut one, _) = left_bare("1");
    let (mut list, part) = left_bare("1, 3");
    let warned = list.take_warnings();
    assert_eq!(warned.len(), one.take_warnings().len(), "{warned:?}");
    assert_eq!(bare_pins(&mut one), ["U1 pin 1"]);
    assert_eq!(bare_pins(&mut list), ["U1 pin 1, 3"]);
    // Both pads leave R2's net together and land on no net.
    assert!(
        nets_of(&list, part).iter().all(Vec::is_empty),
        "{:?}",
        nets_of(&list, part)
    );
    assert_eq!(list.document().wires.len(), one.document().wires.len());
}

#[test]
fn a_pad_list_pin_follows_its_wire_with_both_pads() {
    let mut sheet = test_sheet();
    let part = add_part(&mut sheet, "U1", "2, 4", Point::new(50.0, 50.0));
    let r2 = add_resistor(&mut sheet, "R2", Point::new(25.0, 50.0));
    add_wire(&mut sheet, (30.0, 50.0), (45.0, 50.0));
    add_label(&mut sheet, "GND", (35.0, 50.0));
    let before = net_shape(&sheet);
    let mut engine = Engine::new(sheet).expect("engine");
    mv(&mut engine, vec![symbol_item(part)], 0.0, 10.0, true);
    assert!(engine.take_warnings().is_empty());
    assert!(engine.take_notices().is_empty());
    assert_eq!(net_shape(engine.document()), before);
    let gnd = nets_of(&engine, part);
    assert_eq!(gnd, [vec![(r2, "2".to_string())]]);
}
