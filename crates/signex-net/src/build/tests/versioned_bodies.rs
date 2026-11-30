//! Two versions of one library symbol on one sheet (#2209): each instance
//! takes its pins from the body it draws with.

use super::*;

fn version(pins: Vec<LibPin>) -> LibSymbol {
    let mut sheet = empty_sheet();
    add_lib(&mut sheet, "R", pins);
    sheet.lib_symbols.values().next().unwrap().clone()
}

fn placed_with(body_ref: &str, reference: &str, origin: Point) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "R".into(),
        body_ref: body_ref.into(),
        reference: reference.into(),
        position: origin,
        ..Default::default()
    }
}

#[test]
fn each_instance_connects_through_the_pins_of_its_own_version() {
    let mut sheet = empty_sheet();
    // v1: pin "1" on the origin. v2: the pin was renumbered "A" and moved 5 mm.
    let v1 = sheet
        .embed_body(version(vec![lib_pin(
            "1",
            pt(0.0, 0.0),
            PinDirection::Passive,
        )]))
        .unwrap();
    let v2 = sheet
        .embed_body(version(vec![lib_pin(
            "A",
            pt(5.0, 0.0),
            PinDirection::Passive,
        )]))
        .unwrap();
    sheet.symbols.push(placed_with(&v1, "R1", pt(0.0, 0.0)));
    sheet.symbols.push(placed_with(&v2, "R2", pt(20.0, 0.0)));
    sheet.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    sheet.wires.push(wire(pt(25.0, 0.0), pt(30.0, 0.0)));

    let netlist = build_netlist(&sheet);
    let mut terminals: Vec<(&str, &str)> = netlist
        .nets
        .iter()
        .flat_map(|n| n.terminals.iter())
        .map(|t| (t.reference.as_str(), t.pin.as_str()))
        .collect();
    terminals.sort();
    assert_eq!(terminals, [("R1", "1"), ("R2", "A")]);
    assert_eq!(netlist.nets.len(), 2);
}

/// A symbol that only changes version (same `lib_id`, same position, the
/// body table untouched) has other pin tips: the incremental derive must
/// notice, not reuse the old tips.
#[test]
fn a_body_ref_only_change_refreshes_the_pin_tips() {
    let mut before = empty_sheet();
    let v1 = before
        .embed_body(version(vec![lib_pin(
            "1",
            pt(0.0, 0.0),
            PinDirection::Passive,
        )]))
        .unwrap();
    let v2 = before
        .embed_body(version(vec![lib_pin(
            "1",
            pt(5.0, 0.0),
            PinDirection::Passive,
        )]))
        .unwrap();
    before.symbols.push(placed_with(&v1, "R1", pt(0.0, 0.0)));
    before.wires.push(wire(pt(5.0, 0.0), pt(10.0, 0.0)));
    let mut cand = before.clone();
    cand.symbols[0].body_ref = v2;

    let base = crate::NetBase::new(&before);
    assert!(base.derives_incrementally(&cand));
    assert_eq!(base.derive(&cand), crate::net_signatures(&cand));
    assert_ne!(base.derive(&cand), base.derive(&before));
}

/// #2212: a sheet migrated into its project's body table (written
/// `snxsch/1.6` refs only, read back and hydrated) connects exactly as it did
/// with its bodies embedded.
#[test]
fn a_sheet_migrated_into_a_project_table_keeps_its_nets() {
    use signex_types::format::{BodyStorage, SnxSchematic};
    use signex_types::project::ProjectLibSymbols;

    let mut sheet = empty_sheet();
    let v1 = sheet
        .embed_body(version(vec![lib_pin(
            "1",
            pt(0.0, 0.0),
            PinDirection::Passive,
        )]))
        .unwrap();
    let v2 = sheet
        .embed_body(version(vec![lib_pin(
            "A",
            pt(5.0, 0.0),
            PinDirection::Passive,
        )]))
        .unwrap();
    sheet.symbols.push(placed_with(&v1, "R1", pt(0.0, 0.0)));
    sheet.symbols.push(placed_with(&v2, "R2", pt(20.0, 0.0)));
    sheet.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    sheet.wires.push(wire(pt(25.0, 0.0), pt(30.0, 0.0)));

    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([("a.snxsch", &sheet)]).unwrap();
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(BodyStorage::Project {
            table: &table,
            project_file: "Proj.snxprj",
        })
        .unwrap();
    let mut migrated = SnxSchematic::parse(&text).unwrap().sheet;
    table.hydrate(&mut migrated);

    let terminals = |s: &signex_types::schematic::SchematicSheet| {
        let mut t: Vec<(String, String)> = build_netlist(s)
            .nets
            .iter()
            .flat_map(|n| n.terminals.iter())
            .map(|t| (t.reference.clone(), t.pin.clone()))
            .collect();
        t.sort();
        t
    };
    assert_eq!(terminals(&migrated), terminals(&sheet));
    assert_eq!(
        crate::net_signatures(&migrated),
        crate::net_signatures(&sheet)
    );
}
