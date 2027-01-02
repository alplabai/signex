use std::path::Path;

use signex_types::schematic::pin_tips;
use signex_types::schematic::{
    Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet,
    Symbol, Wire,
};
use uuid::Uuid;

use super::*;

fn lib_pin(unit: u32, name: &str, number: &str, y: f64) -> LibPin {
    LibPin {
        unit,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(0.0, y),
            rotation: 0.0,
            length: 0.0,
            name: name.to_string(),
            number: number.to_string(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    }
}

/// A two-unit part: unit 1 has PA5 (number 10) and PB1 (11); unit 2 has
/// PC14 (A1).
fn mcu() -> LibSymbol {
    LibSymbol {
        id: "MCU".to_string(),
        reference: String::new(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: Vec::new(),
        pins: vec![
            lib_pin(1, "PA5/ADC1_IN5", "10", 0.0),
            lib_pin(1, "PB1", "11", 5.08),
            lib_pin(2, "PC14-OSC32_IN", "A1", 0.0),
        ],
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    }
}

/// A sheet with U1 placed as unit 1 and unit 2, and an R1 that is no part.
fn sheet() -> SchematicSheet {
    let mut doc = SchematicSheet::default();
    doc.lib_symbols.insert("MCU".to_string(), mcu());
    for (id, unit, x) in [(1, 1, 100.0), (2, 2, 150.0)] {
        doc.symbols.push(Symbol {
            uuid: Uuid::from_u128(id),
            lib_id: "MCU".to_string(),
            reference: "U1".to_string(),
            unit,
            position: Point::new(x, 50.0),
            ..Default::default()
        });
    }
    doc.symbols.push(Symbol {
        uuid: Uuid::from_u128(3),
        lib_id: "MCU".to_string(),
        reference: "R1".to_string(),
        position: Point::new(200.0, 50.0),
        ..Default::default()
    });
    doc
}

/// The tip of the pin numbered `number` on U1's unit `unit`.
fn tip(doc: &SchematicSheet, unit: u32, number: &str) -> Point {
    let symbol = doc
        .symbols
        .iter()
        .find(|s| s.reference == "U1" && s.unit == unit)
        .expect("unit");
    let lib = doc.body_of(symbol).expect("body");
    pin_tips(lib, symbol)
        .find(|(pin, _)| pin.pin.number == number)
        .map(|(_, tip)| tip)
        .expect("pin")
}

fn label(id: u128, text: &str, at: Point) -> Label {
    Label::with_id(Uuid::from_u128(id), text, at, LabelType::Net)
}

fn wire(id: u128, start: Point, end: Point) -> Wire {
    Wire {
        uuid: Uuid::from_u128(id),
        start,
        end,
        ..Default::default()
    }
}

fn file(assignments: &[(PinKey, &str)]) -> PinFile {
    PinFile {
        format: PinFormat::Csv,
        assignments: (assignments.iter().enumerate())
            .map(|(at, (key, net))| PinAssignment {
                key: key.clone(),
                net: net.to_string(),
                line: at + 2,
            })
            .collect(),
        skipped: Vec::new(),
    }
}

fn name(text: &str) -> PinKey {
    PinKey::Name(text.to_string())
}

fn number(text: &str) -> PinKey {
    PinKey::Number(text.to_string())
}

fn plan_one(doc: &SchematicSheet, assignments: &[(PinKey, &str)]) -> PinPlan {
    let path = Path::new("mcu.snxsch");
    plan(&[(path, doc)], "U1", &file(assignments)).expect("plan")
}

#[test]
fn rows_are_new_same_or_conflict_by_the_label_at_the_tip() {
    let mut doc = sheet();
    let (pa5, pb1) = (tip(&doc, 1, "10"), tip(&doc, 1, "11"));
    doc.labels.push(label(10, "LED", pa5));
    doc.labels.push(label(11, "OLD", pb1));
    let plan = plan_one(
        &doc,
        &[
            (name("PA5"), "LED"),
            (name("PB1"), "NEW"),
            (number("a1"), "XTAL"),
        ],
    );
    assert!(plan.unmatched.is_empty());
    let rows: Vec<_> = (plan.rows.iter())
        .map(|r| {
            (
                r.unit,
                r.pin_number.as_str(),
                r.net.as_str(),
                r.state.clone(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (1, "10", "LED", PinRowState::Same),
            (
                1,
                "11",
                "NEW",
                PinRowState::Conflict {
                    existing: "OLD".to_string()
                }
            ),
            (2, "A1", "XTAL", PinRowState::New),
        ]
    );
    assert_eq!(plan.rows[0].tip, pa5);
    assert_eq!(plan.rows[0].pin_name, "PA5/ADC1_IN5");
    assert_eq!(plan.rows[0].symbol_uuid, Uuid::from_u128(1));
    assert_eq!(plan.rows[2].symbol_uuid, Uuid::from_u128(2));
    assert_eq!(plan.rows[2].sheet, 0);
    assert!(plan.rows[0].replaces.is_empty(), "Same replaces nothing");
    assert_eq!(
        plan.rows[1].replaces,
        [Uuid::from_u128(11)],
        "a conflict names the label on its tip"
    );
    assert!(plan.rows[2].replaces.is_empty(), "New replaces nothing");
}

/// A tip wired to a named net, with no label on the tip itself.
#[test]
fn a_named_net_at_the_tip_is_same_or_conflict_by_its_name() {
    let mut doc = sheet();
    let (pa5, pb1) = (tip(&doc, 1, "10"), tip(&doc, 1, "11"));
    let far = |from: Point| Point::new(from.x - 10.0, from.y);
    doc.wires.push(wire(20, pa5, far(pa5)));
    doc.wires.push(wire(21, pb1, far(pb1)));
    doc.labels.push(label(20, "BUS", far(pa5)));
    doc.labels.push(label(21, "LED", far(pb1)));
    let plan = plan_one(&doc, &[(name("PA5"), "LED"), (name("PB1"), "LED")]);
    assert_eq!(
        plan.rows[0].state,
        PinRowState::Conflict {
            existing: "BUS".to_string()
        }
    );
    assert_eq!(plan.rows[1].state, PinRowState::Same);
    assert!(
        plan.rows[0].replaces.is_empty(),
        "the label further along the wire is not the tip's to replace"
    );
}

/// #3682: a tip on the net shown as `" LED "` (its one label padded) is
/// the same as an assignment of LED.
#[test]
fn a_padded_net_name_at_the_tip_is_the_same_net() {
    let mut doc = sheet();
    let pb1 = tip(&doc, 1, "11");
    let far = Point::new(pb1.x - 10.0, pb1.y);
    doc.wires.push(wire(21, pb1, far));
    doc.labels.push(label(21, " LED ", far));
    let plan = plan_one(&doc, &[(name("PB1"), "LED")]);
    assert_eq!(plan.rows[0].state, PinRowState::Same);
}

#[test]
fn a_name_matches_the_pin_name_its_first_alternate_or_its_port() {
    let doc = sheet();
    let plan = plan_one(
        &doc,
        &[
            (name("PA5"), "A"),
            (name("PA5/ADC1_IN5"), "B"),
            (name("PC14"), "C"),
            (name("PC14-OSC32_IN"), "D"),
            (name("ADC1_IN5"), "E"),
            (name("pb1"), "F"),
        ],
    );
    let nets: Vec<&str> = plan.rows.iter().map(|r| r.net.as_str()).collect();
    assert_eq!(nets, ["A", "B", "C", "D"]);
    let unmatched: Vec<(usize, &str)> = (plan.unmatched.iter())
        .map(|a| (a.line, a.net.as_str()))
        .collect();
    assert_eq!(unmatched, [(6, "E"), (7, "F")]);
}

#[test]
fn a_number_matches_in_any_case_and_either_tries_the_number_first() {
    let doc = sheet();
    let plan = plan_one(
        &doc,
        &[
            (number("a1"), "ONE"),
            (PinKey::Either("11".to_string()), "TWO"),
            (PinKey::Either("PB1".to_string()), "THREE"),
            (number("99"), "NONE"),
        ],
    );
    let rows: Vec<(&str, &str)> = (plan.rows.iter())
        .map(|r| (r.pin_number.as_str(), r.net.as_str()))
        .collect();
    assert_eq!(rows, [("A1", "ONE"), ("11", "TWO"), ("11", "THREE")]);
    assert_eq!(plan.unmatched.len(), 1);
    assert_eq!(plan.unmatched[0].net, "NONE");
}

/// #4424: the sheet with a unit-1 pin VDD that lists pads 1 and 20.
fn sheet_with_pad_list() -> SchematicSheet {
    let mut doc = sheet();
    let mcu = doc.lib_symbols.get_mut("MCU").expect("body");
    mcu.pins.push(lib_pin(1, "VDD", "1, 20", 10.16));
    doc
}

#[test]
fn a_pin_listing_pads_takes_each_pad_and_one_label() {
    let doc = sheet_with_pad_list();
    let vdd = tip(&doc, 1, "1, 20");
    let plan = plan_one(&doc, &[(number("1"), "VDD"), (number("20"), "VDD")]);
    assert!(plan.unmatched.is_empty(), "each listed pad is matched");
    let rows: Vec<_> = (plan.rows.iter())
        .map(|r| (r.pin_number.as_str(), r.net.as_str(), r.state.clone()))
        .collect();
    assert_eq!(
        rows,
        [
            ("1", "VDD", PinRowState::New),
            ("20", "VDD", PinRowState::Same),
        ],
        "the second pad's row is labelled by the first"
    );
    assert!(
        plan.rows
            .iter()
            .all(|r| r.tip == vdd && r.symbol_uuid == Uuid::from_u128(1))
    );

    // Two nets for the pads of one pin: the later one is not ticked.
    let split = plan_one(&doc, &[(number("1"), "A"), (number("20"), "B")]);
    assert_eq!(split.rows[0].state, PinRowState::New);
    assert_eq!(
        split.rows[1].state,
        PinRowState::Conflict {
            existing: "A".to_string()
        }
    );
    assert!(split.rows[1].replaces.is_empty(), "it replaces nothing");

    // A name names the pin, its number as written; no pad of the list is a
    // pin of its own, and the list as written is no pad.
    let by_name = plan_one(
        &doc,
        &[
            (name("VDD"), "VDD"),
            (number("2"), "X"),
            (number("1, 20"), "Y"),
        ],
    );
    assert_eq!(by_name.rows.len(), 1);
    assert_eq!(by_name.rows[0].pin_number, "1, 20");
    assert_eq!(by_name.unmatched.len(), 2);
}

#[test]
fn a_part_on_two_sheets_gets_a_row_on_each() {
    let (first, second) = (sheet(), sheet());
    let paths = [Path::new("a.snxsch"), Path::new("b.snxsch")];
    let plan = plan(
        &[(paths[0], &first), (paths[1], &second)],
        "U1",
        &file(&[(number("10"), "LED")]),
    )
    .expect("plan");
    let sheets: Vec<usize> = plan.rows.iter().map(|r| r.sheet).collect();
    assert_eq!(sheets, [0, 1]);
}

#[test]
fn a_reference_no_symbol_has_is_part_not_found() {
    let doc = sheet();
    let err = plan(
        &[(Path::new("mcu.snxsch"), &doc)],
        "U9",
        &file(&[(number("10"), "LED")]),
    )
    .unwrap_err();
    assert_eq!(
        err,
        PinPlanError::PartNotFound {
            part_ref: "U9".to_string()
        }
    );
}

#[test]
fn a_row_carries_the_way_its_pin_reads_outward() {
    // The fixture's pins point right from their tip into the body, so the
    // tip's outward side is left.
    let doc = sheet();
    let plan = plan_one(&doc, &[(name("PB1"), "NEW")]);
    assert_eq!(plan.rows[0].outward, (-1.0, 0.0));
}

#[test]
fn the_suggested_part_is_the_first_whose_pins_most_assignments_name() {
    let doc = sheet();
    let sheets = [(Path::new("mcu.snxsch"), &doc)];
    // U1 and R1 both own PA5 and PB1; the first in sheet order wins.
    let both = file(&[(name("PA5"), "A"), (name("PB1"), "B")]);
    assert_eq!(suggest_part(&sheets, &both).as_deref(), Some("U1"));
    // Only a unit-2 pin: U1 (unit 2 is placed) and R1 (unit 1 only) differ.
    let unit_two = file(&[(number("A1"), "X")]);
    assert_eq!(suggest_part(&sheets, &unit_two).as_deref(), Some("U1"));
    let none = file(&[(number("Z9"), "X")]);
    assert_eq!(suggest_part(&sheets, &none), None);
}
