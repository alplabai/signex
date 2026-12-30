//! A pin that lists several pads (#4424): the netlist makes one terminal per
//! pad, and the board sync puts the pin's net on every listed pad, through a
//! pin map too.

use super::*;
use crate::parts::DesignPart;
use signex_types::part::PinPadMap;

/// `U1`: pin 1 on IN, pin `2, 4` (a regulator's tab and ground) on GND.
fn regulator_sheet() -> SchematicSheet {
    let mut sheet = empty_sheet();
    add_resistor_lib(&mut sheet);
    let mut lib: LibSymbol = sheet.lib_symbols.remove("R").expect("the R body");
    lib.id = "U".to_string();
    lib.pins = vec![lib_pin("1", 0.0), lib_pin("2, 4", 10.0)];
    sheet.lib_symbols.insert("U".to_string(), lib);
    sheet.symbols.push(Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "U".to_string(),
        reference: "U1".to_string(),
        position: pt(0.0, 0.0),
        ..Default::default()
    });
    sheet.wires.push(wire(pt(-5.0, 0.0), pt(0.0, 0.0)));
    sheet.wires.push(wire(pt(10.0, 0.0), pt(15.0, 0.0)));
    sheet
        .labels
        .push(label("IN", pt(-5.0, 0.0), LabelType::Net));
    sheet
        .labels
        .push(label("GND", pt(15.0, 0.0), LabelType::Net));
    sheet
}

fn pins_on(netlist: &Netlist, name: &str) -> Vec<String> {
    let net = netlist.nets.iter().find(|n| n.name == name).expect("net");
    net.terminals
        .iter()
        .map(|t| format!("{}.{}", t.reference, t.pin))
        .collect()
}

#[test]
fn the_netlist_has_one_terminal_per_listed_pad() {
    let netlist = build_netlist(&regulator_sheet());
    assert_eq!(pins_on(&netlist, "IN"), ["U1.1"]);
    assert_eq!(pins_on(&netlist, "GND"), ["U1.2", "U1.4"]);
}

/// The "did this edit change a net" picture holds the pin once, by its first
/// pad, as a moved pin is known; the incremental derivation agrees.
#[test]
fn the_net_signatures_hold_a_listed_pin_once() {
    let sheet = regulator_sheet();
    let nets = crate::net_signatures(&sheet);
    let gnd = nets.iter().find(|n| n.name == "GND").expect("GND");
    let pins: Vec<&str> = gnd.terminals.iter().map(|(_, p)| p.as_str()).collect();
    assert_eq!(pins, ["2"]);
    let derived = crate::NetBase::new(&sheet).derive_at(&sheet, &[]).0;
    assert_eq!(derived, nets);
}

#[test]
fn every_listed_pad_gets_the_pin_net_on_the_board() {
    let netlist = build_netlist(&regulator_sheet());
    let mut pcb = board(vec![footprint("U1", &["1", "2", "4"])]);
    link_footprints(&mut pcb, &netlist);
    let assignment = assign_pad_nets(&netlist, &pcb, &SymbolPadKey::for_board(&pcb));
    assert!(assignment.issues.is_empty(), "{:?}", assignment.issues);
    assignment.edit.apply(&mut pcb);
    assert_eq!(pad_net(&pcb, "U1", "1").unwrap().name, "IN");
    assert_eq!(pad_net(&pcb, "U1", "2").unwrap().name, "GND");
    assert_eq!(pad_net(&pcb, "U1", "4").unwrap().name, "GND");
}

/// A part's pin map is read per listed pad: pad 4 of the list moves to the
/// footprint's tab pad `T`, pad 2 stays 1:1.
#[test]
fn a_pin_map_moves_each_listed_pad_on_its_own() {
    let netlist = build_netlist(&regulator_sheet());
    let mut pcb = board(vec![footprint("U1", &["1", "2", "T"])]);
    link_footprints(&mut pcb, &netlist);
    let units = pcb.footprints[0]
        .schematic_link
        .as_ref()
        .map(|l| l.units.clone())
        .unwrap();
    let part = DesignPart {
        sheet: InstancePath::root(),
        designator: "U1".into(),
        units,
        needs_annotation: false,
    };
    let key =
        SymbolPadKey::for_board(&pcb).with_pin_maps([(&part, PinPadMap::from_pairs([("4", "T")]))]);
    let assignment = assign_pad_nets(&netlist, &pcb, &key);
    assert!(assignment.issues.is_empty(), "{:?}", assignment.issues);
    assignment.edit.apply(&mut pcb);
    assert_eq!(pad_net(&pcb, "U1", "2").unwrap().name, "GND");
    assert_eq!(pad_net(&pcb, "U1", "T").unwrap().name, "GND");
}
