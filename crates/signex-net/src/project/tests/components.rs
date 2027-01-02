//! The netlist by component (#1274): parts with the net on each pin.
use super::*;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn key(name: &str) -> SheetKey {
    SheetKey::new(name)
}

/// One sheet under `root.sch`, indexed.
fn indexed(root: &SchematicSheet) -> NetIndex {
    let sheets: HashMap<SheetKey, SchematicSheet> =
        HashMap::from([(key("root.sch"), root.clone())]);
    let resolved = HashMap::from([(key("root.sch"), HashMap::new())]);
    let roots = [ProjectRoot {
        key: key("root.sch"),
    }];
    let graph = ProjectGraph {
        sheets: &sheets,
        resolved: &resolved,
        roots: &roots,
    };
    build_project_netlist_indexed(&graph).1
}

/// Place `reference` with `uuid`, value and footprint.
fn part(sheet: &mut SchematicSheet, reference: &str, lib_id: &str, at: Point, uuid: u128) {
    place(sheet, reference, lib_id, at);
    let s = sheet.symbols.last_mut().unwrap();
    s.uuid = id(uuid);
    s.value = format!("{reference} value");
    s.footprint = format!("{reference} footprint");
}

/// `R1` and `R2` on the `VCC` wire, `U1` in two units (pins 1 and 2) on
/// the `SIG` wire, `C1` wired to nothing, two unannotated `R?`, and a power
/// symbol on `VCC`.
fn design() -> SchematicSheet {
    let mut s = empty_sheet();
    add_lib(&mut s, "R");
    add_lib(&mut s, "U");
    let mut second = s.lib_symbols["U"].clone();
    second.id = "U2".to_string();
    second.pins = vec![lib_pin("2", pt(0.0, 0.0))];
    s.lib_symbols.insert("U2".to_string(), second);

    s.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    s.labels.push(label("VCC", pt(0.0, 0.0), LabelType::Global));
    part(&mut s, "R2", "R", pt(5.0, 0.0), 2);
    part(&mut s, "R1", "R", pt(0.0, 0.0), 1);
    place_power(&mut s, "#PWR1", "P", "VCC", pt(0.0, 0.0));
    s.symbols.last_mut().unwrap().uuid = id(9);

    s.wires.push(wire(pt(0.0, 20.0), pt(5.0, 20.0)));
    s.labels
        .push(label("SIG", pt(0.0, 20.0), LabelType::Global));
    part(&mut s, "U1", "U2", pt(5.0, 20.0), 4);
    part(&mut s, "U1", "U", pt(0.0, 20.0), 3);

    part(&mut s, "C1", "R", pt(50.0, 50.0), 5);
    part(&mut s, "R?", "R", pt(60.0, 50.0), 6);
    part(&mut s, "R?", "R", pt(70.0, 50.0), 7);
    s
}

fn pins(report: &ComponentReport) -> Vec<(&str, &str)> {
    report
        .pins
        .iter()
        .map(|p| (p.pin.as_str(), p.net_name.as_str()))
        .collect()
}

#[test]
fn every_part_is_listed_by_designator_with_the_net_on_each_pin() {
    let parts = indexed(&design()).components();
    let designators: Vec<&str> = parts.iter().map(|p| p.designator.as_str()).collect();
    assert_eq!(designators, ["C1", "R1", "R2", "R?", "R?", "U1"]);
    assert_eq!(indexed(&design()).component_count(), parts.len());

    let r1 = &parts[1];
    assert_eq!(r1.value, "R1 value");
    assert_eq!(r1.footprint, "R1 footprint");
    assert_eq!(pins(r1), [("1", "VCC")]);
    assert_eq!(pins(&parts[2]), [("1", "VCC")]);
}

#[test]
fn the_units_of_one_designator_are_one_part() {
    let parts = indexed(&design()).components();
    let u1 = parts.iter().find(|p| p.designator == "U1").expect("U1");
    assert_eq!(pins(u1), [("1", "SIG"), ("2", "SIG")]);
    assert_eq!(u1.anchor.id, id(4), "the unit placed first");
}

#[test]
fn a_pin_wired_to_nothing_is_on_no_net_and_power_symbols_are_no_parts() {
    let parts = indexed(&design()).components();
    let c1 = parts.iter().find(|p| p.designator == "C1").expect("C1");
    assert!(c1.pins.is_empty());
    let open: Vec<&str> = c1.unconnected.iter().map(|p| p.pin.as_str()).collect();
    assert_eq!(open, ["1"], "the unwired pin is listed on no net");
    assert_eq!(c1.pin_count(), 1);
    assert!(parts.iter().all(|p| p.designator != "#PWR1"));
    let unannotated: Vec<Uuid> = parts
        .iter()
        .filter(|p| p.designator == "R?")
        .map(|p| p.anchor.id)
        .collect();
    assert_eq!(unannotated, [id(6), id(7)], "one part per symbol");
}

#[test]
fn a_pin_anchor_finds_its_net_again() {
    let index = indexed(&design());
    let parts = index.components();
    let pin = &parts[1].pins[0];
    assert_eq!(pin.anchor.pin.as_deref(), Some("1"));
    assert_eq!(index.resolve(&pin.net_name, &pin.anchor), Some(pin.net));
}

/// `U1` in two units of one symbol: pin 1 on unit 1, pin 7 on unit 2 and
/// pin 8 on every unit. Unit 1 wires pin 1 to `SIG` and pin 8 to `VCC`;
/// unit 2 wires nothing.
fn two_units_sharing_a_pin() -> SchematicSheet {
    let mut s = empty_sheet();
    add_lib(&mut s, "OPAMP");
    let lib = s.lib_symbols.get_mut("OPAMP").unwrap();
    let mut out_a = lib_pin("1", pt(0.0, 0.0));
    out_a.unit = 1;
    let mut out_b = lib_pin("7", pt(0.0, 0.0));
    out_b.unit = 2;
    // Unit 0: carried by every unit; 10 mm below the origin on the sheet.
    let supply = lib_pin("8", pt(0.0, -10.0));
    lib.pins = vec![out_a, out_b, supply];

    for (unit, x, uuid) in [(1, 0.0, 11), (2, 100.0, 12)] {
        part(&mut s, "U1", "OPAMP", pt(x, 40.0), uuid);
        s.symbols.last_mut().unwrap().unit = unit;
    }
    for (y, net) in [(40.0, "SIG"), (50.0, "VCC")] {
        s.wires.push(wire(pt(0.0, y), pt(5.0, y)));
        s.labels.push(label(net, pt(5.0, y), LabelType::Global));
    }
    s
}

#[test]
fn a_pin_every_unit_carries_wired_on_one_unit_is_not_also_unconnected() {
    let parts = indexed(&two_units_sharing_a_pin()).components();
    let u1 = parts.iter().find(|p| p.designator == "U1").expect("U1");
    assert_eq!(pins(u1), [("1", "SIG"), ("8", "VCC")]);
    let open: Vec<&str> = u1.unconnected.iter().map(|p| p.pin.as_str()).collect();
    assert_eq!(open, ["7"], "pin 8 is wired on unit 1, so it is not open");
    assert_eq!(u1.pin_count(), 3, "pins 1, 7 and 8, each once");
}

/// [`two_units_sharing_a_pin`] with pin 8 of unit 2 wired too, to `net`.
fn two_units_wiring_pin_8(net: &str) -> SchematicSheet {
    let mut s = two_units_sharing_a_pin();
    // Unit 2 sits at x = 100, so its pin 8 is at (100, 50).
    s.wires.push(wire(pt(100.0, 50.0), pt(105.0, 50.0)));
    s.labels
        .push(label(net, pt(105.0, 50.0), LabelType::Global));
    s
}

/// #2632: pin 8 wired on both units is reported per unit (each unit's
/// anchor finds its own pin), and still counts as one pin.
#[test]
fn a_pin_every_unit_carries_wired_on_both_units_is_one_pin() {
    let parts = indexed(&two_units_wiring_pin_8("VCC")).components();
    let u1 = parts.iter().find(|p| p.designator == "U1").expect("U1");
    assert_eq!(pins(u1), [("1", "SIG"), ("8", "VCC"), ("8", "VCC")]);
    let units: HashSet<Uuid> = (u1.pins.iter())
        .filter(|p| p.pin == "8")
        .map(|p| p.anchor.id)
        .collect();
    assert_eq!(units, HashSet::from([id(11), id(12)]));
    assert_eq!(u1.pin_count(), 3, "pins 1, 7 and 8, each once");

    let parts = indexed(&two_units_wiring_pin_8("GND")).components();
    let u1 = parts.iter().find(|p| p.designator == "U1").expect("U1");
    assert_eq!(pins(u1), [("1", "SIG"), ("8", "GND"), ("8", "VCC")]);
    assert_eq!(u1.pin_count(), 3);
}

/// #4424: a pin that lists several pads is on its net with each pad, and an
/// unwired one leaves each pad on no net; each pad counts as a pin.
#[test]
fn a_pin_listing_several_pads_reports_each_pad() {
    let mut s = empty_sheet();
    add_lib(&mut s, "Q");
    if let Some(lib) = s.lib_symbols.get_mut("Q") {
        lib.pins = vec![
            lib_pin("1, 10", pt(0.0, 0.0)),
            lib_pin("A6,B6", pt(0.0, 10.0)),
        ];
    }
    s.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    s.labels.push(label("GND", pt(5.0, 0.0), LabelType::Global));
    part(&mut s, "Q1", "Q", pt(0.0, 0.0), 21);
    let parts = indexed(&s).components();
    let q1 = parts.iter().find(|p| p.designator == "Q1").expect("Q1");
    assert_eq!(pins(q1), [("1", "GND"), ("10", "GND")]);
    let open: Vec<&str> = q1.unconnected.iter().map(|p| p.pin.as_str()).collect();
    assert_eq!(open, ["A6", "B6"]);
    assert_eq!(q1.pin_count(), 4);
}
