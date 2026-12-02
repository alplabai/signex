//! `Command::ChangeComponent` (#1260): the swap, its single undo step, and
//! the preview of what it does to connected pins.

use super::change_component::{ComponentReplacement, DataChange, change_component_preview};
use crate::test_support::test_sheet;
use crate::{Command, Engine, EngineError};
use signex_types::schematic::RowStamp;
use signex_types::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, Symbol, Wire,
};
use uuid::Uuid;

pub(super) const OLD: &str = "L:OLD";
const NEW: &str = "L:NEW";

pub(super) fn lib_pin(number: &str, name: &str, x: f64) -> LibPin {
    LibPin {
        unit: 1,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(x, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: name.to_string(),
            number: number.to_string(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    }
}

fn lib_symbol(id: &str, pins: Vec<LibPin>) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_value(serde_json::json!({ "id": id })).unwrap();
    lib.pins = pins;
    lib
}

pub(super) fn replacement(pins: Vec<LibPin>) -> ComponentReplacement {
    ComponentReplacement {
        lib_symbol: lib_symbol(NEW, pins),
        library_id: Some(Uuid::from_u128(0xA)),
        row_id: Some(Uuid::from_u128(0xB)),
        library_version: "2.0".into(),
        stamp: None,
        value: "NEW-MPN".into(),
        footprint: "L:FP-NEW".into(),
        datasheet: "https://new.example/d.pdf".into(),
        fields: vec![
            ("MPN".into(), "NEW-MPN".into()),
            ("Manufacturer".into(), String::new()),
        ],
        pin_map: None,
    }
}

/// U1 at (10, 10) drawn as OLD (pins "1" at x=-2.54 and "2" at x=2.54),
/// with a wire on pin "2" (world 12.54, 10).
pub(super) fn engine_with_wired_pin_2() -> (Engine, Uuid) {
    let mut sheet = test_sheet();
    sheet.lib_symbols.insert(
        OLD.into(),
        lib_symbol(
            OLD,
            vec![lib_pin("1", "IN", -2.54), lib_pin("2", "OUT", 2.54)],
        ),
    );
    let id = Uuid::from_u128(1);
    let mut fields = std::collections::HashMap::new();
    fields.insert("Tolerance".to_string(), "1%".to_string());
    sheet.symbols.push(Symbol {
        uuid: id,
        lib_id: OLD.into(),
        reference: "U1".into(),
        value: "OLD-MPN".into(),
        footprint: "R_0603".into(),
        position: Point::new(10.0, 10.0),
        unit: 1,
        fields,
        library_id: Some(Uuid::from_u128(0x1)),
        row_id: Some(Uuid::from_u128(0x2)),
        library_version: "1.0".into(),
        library_stamp: None,
        ..Default::default()
    });
    sheet.wires.push(Wire {
        start: Point::new(12.54, 10.0),
        end: Point::new(20.0, 10.0),
        ..Default::default()
    });
    (Engine::new(sheet).unwrap(), id)
}

fn swap_pins() -> Vec<LibPin> {
    vec![lib_pin("1", "IN", -2.54), lib_pin("2", "OUT", 2.54)]
}

#[test]
fn the_swap_re_keys_the_symbol_and_replaces_part_owned_data() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let result = engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: replacement(swap_pins()),
        })
        .unwrap();
    assert!(result.changed);
    let doc = engine.document();
    let sym = &doc.symbols[0];
    assert_eq!(sym.lib_id, NEW);
    assert!(doc.body_of(sym).is_some_and(|b| b.id == NEW));
    assert!(sym.body_ref.starts_with(&format!("{NEW}#")));
    assert_eq!(sym.library_id, Some(Uuid::from_u128(0xA)));
    assert_eq!(sym.row_id, Some(Uuid::from_u128(0xB)));
    assert_eq!(sym.library_version, "2.0");
    assert_eq!(sym.value, "NEW-MPN");
    assert_eq!(sym.reference, "U1", "the designator stays");
    assert_eq!(sym.footprint, "L:FP-NEW", "the footprint is the new part's");
    assert_eq!(sym.datasheet, "https://new.example/d.pdf");
    assert_eq!(sym.fields.get("MPN").map(String::as_str), Some("NEW-MPN"));
    assert!(
        !sym.fields.contains_key("Manufacturer"),
        "an identity field the new part leaves empty is cleared, not left stale"
    );
    assert_eq!(
        sym.fields.get("Tolerance").map(String::as_str),
        Some("1%"),
        "a user parameter the new part does not define stays"
    );
    assert_eq!(sym.position, Point::new(10.0, 10.0));
}

#[test]
fn the_whole_swap_is_one_undo_step() {
    let (mut engine, id) = engine_with_wired_pin_2();
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: replacement(swap_pins()),
        })
        .unwrap();
    engine.undo().unwrap();
    let doc = engine.document();
    assert_eq!(doc.symbols[0].lib_id, OLD);
    assert_eq!(doc.symbols[0].value, "OLD-MPN");
    assert_eq!(doc.symbols[0].row_id, Some(Uuid::from_u128(0x2)));
    assert!(
        !doc.lib_symbols.contains_key(NEW),
        "the new drawing is gone"
    );
    assert!(!engine.can_undo(), "one undo undid all of it");
}

#[test]
fn a_copy_of_the_new_part_the_sheet_already_holds_wins() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let mut held = lib_symbol(NEW, swap_pins());
    held.description = "held".into();
    let mut doc = engine.document().clone();
    doc.lib_symbols.insert(NEW.into(), held);
    engine.set_document(doc);
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: replacement(swap_pins()),
        })
        .unwrap();
    assert_eq!(engine.document().lib_symbols[NEW].description, "held");
}

#[test]
fn an_unknown_symbol_changes_nothing() {
    let (mut engine, _) = engine_with_wired_pin_2();
    let result = engine
        .execute(Command::ChangeComponent {
            symbol_id: Uuid::from_u128(99),
            replacement: replacement(swap_pins()),
        })
        .unwrap();
    assert!(!result.changed);
    assert!(!engine.can_undo());
}

#[test]
fn pin_uuids_follow_the_mapping() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let (a, b) = (Uuid::from_u128(0xA1), Uuid::from_u128(0xB1));
    let mut doc = engine.document().clone();
    doc.symbols[0].pin_uuids.insert("1".into(), a);
    doc.symbols[0].pin_uuids.insert("2".into(), b);
    engine.set_document(doc);
    // The new part numbers the old pin "2" (OUT) as "9" and has no pin "1".
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: replacement(vec![lib_pin("9", "OUT", 2.54)]),
        })
        .unwrap();
    let uuids = &engine.document().symbols[0].pin_uuids;
    assert_eq!(uuids.get("9"), Some(&b), "a matched pin keeps its uuid");
    assert!(!uuids.contains_key("1") && !uuids.contains_key("2"));
}

#[test]
fn pin_uuids_of_pins_the_unit_does_not_show_are_carried_over() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let hidden = Uuid::from_u128(0xC1);
    let mut doc = engine.document().clone();
    doc.symbols[0].pin_uuids.insert("77".into(), hidden);
    engine.set_document(doc);
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: replacement(swap_pins()),
        })
        .unwrap();
    assert_eq!(
        engine.document().symbols[0].pin_uuids.get("77"),
        Some(&hidden)
    );
}

/// U1 unit 1 (pin "1") and unit 2 (pin "2") of one two-unit OLD part, plus an
/// unrelated R2; a wire on each unit's pin.
fn engine_with_two_units() -> (Engine, Uuid, Uuid) {
    let (engine, first) = engine_with_wired_pin_2();
    let mut doc = engine.document().clone();
    let mut old = lib_symbol(
        OLD,
        vec![lib_pin("1", "IN", -2.54), lib_pin("2", "OUT", 2.54)],
    );
    old.pins[0].unit = 1;
    old.pins[1].unit = 2;
    doc.lib_symbols.insert(OLD.into(), old);
    let second = Uuid::from_u128(2);
    let mut unit2 = doc.symbols[0].clone();
    unit2.uuid = second;
    unit2.unit = 2;
    unit2.position = Point::new(40.0, 10.0);
    doc.symbols.push(unit2);
    let mut other = doc.symbols[0].clone();
    other.uuid = Uuid::from_u128(3);
    other.reference = "R2".into();
    doc.symbols.push(other);
    doc.wires.push(Wire {
        start: Point::new(42.54, 10.0),
        end: Point::new(50.0, 10.0),
        ..Default::default()
    });
    let engine = Engine::new(doc).unwrap();
    (engine, first, second)
}

fn two_unit_replacement() -> ComponentReplacement {
    let mut r = replacement(swap_pins());
    r.lib_symbol.pins[0].unit = 1;
    r.lib_symbol.pins[1].unit = 2;
    r
}

#[test]
fn every_placed_unit_of_the_part_is_swapped_in_one_undo_step() {
    let (mut engine, first, _second) = engine_with_two_units();
    engine
        .execute(Command::ChangeComponent {
            symbol_id: first,
            replacement: two_unit_replacement(),
        })
        .unwrap();
    let doc = engine.document();
    for sym in doc.symbols.iter().filter(|s| s.reference == "U1") {
        assert_eq!(sym.lib_id, NEW, "unit {} was left behind", sym.unit);
        assert_eq!(sym.row_id, Some(Uuid::from_u128(0xB)));
        assert_eq!(sym.value, "NEW-MPN");
        assert_eq!(sym.library_version, "2.0");
    }
    let r2 = doc.symbols.iter().find(|s| s.reference == "R2").unwrap();
    assert_eq!(r2.lib_id, OLD, "another designator is not touched");

    engine.undo().unwrap();
    assert!(engine.document().symbols.iter().all(|s| s.lib_id == OLD));
    assert!(!engine.can_undo(), "one undo undid every unit");
}

#[test]
fn the_preview_covers_the_pins_of_every_unit() {
    let (engine, first, _second) = engine_with_two_units();
    // The new part drops pin "2", which unit 2 has wired.
    let mut r = replacement(vec![lib_pin("1", "IN", -2.54)]);
    r.lib_symbol.pins[0].unit = 1;
    let p = change_component_preview(engine.document(), first, &r);
    assert_eq!(p.unmatched_connected, vec!["2".to_string()]);
}

#[test]
fn a_new_part_without_a_placed_unit_is_refused_and_nothing_changes() {
    let (mut engine, first, _second) = engine_with_two_units();
    let before = format!("{:?}", engine.document());
    // Only unit 1 exists on the new part; unit 2 is placed.
    let mut r = replacement(vec![lib_pin("1", "IN", -2.54)]);
    r.lib_symbol.pins[0].unit = 1;
    let err = engine
        .execute(Command::ChangeComponent {
            symbol_id: first,
            replacement: r,
        })
        .unwrap_err();
    assert!(err.to_string().contains("U1 unit 2"), "{err}");
    assert_eq!(format!("{:?}", engine.document()), before);
    assert!(!engine.can_undo() || engine.document().symbols[0].lib_id == OLD);
}

#[test]
fn the_preview_lists_what_is_replaced_and_what_is_kept() {
    let (engine, id) = engine_with_wired_pin_2();
    let p = change_component_preview(engine.document(), id, &replacement(swap_pins()));
    for replaced in ["Value", "Footprint", "Datasheet", "MPN"] {
        assert!(
            p.replaced.iter().any(|r| r == replaced),
            "{replaced}: {:?}",
            p.replaced
        );
    }
    assert!(p.kept.iter().any(|k| k == "Designator"));
    assert!(p.kept.iter().any(|k| k == "Tolerance"), "{:?}", p.kept);
}

#[test]
fn preview_of_a_faithful_swap_is_clean() {
    let (engine, id) = engine_with_wired_pin_2();
    let p = change_component_preview(engine.document(), id, &replacement(swap_pins()));
    assert!(p.is_clean(), "{p:?}");
    assert_eq!(p.mapping.pairs.len(), 2);
}

#[test]
fn preview_reports_a_connected_pin_with_no_match() {
    let (engine, id) = engine_with_wired_pin_2();
    // The new part has no pin "2" / "OUT".
    let p = change_component_preview(
        engine.document(),
        id,
        &replacement(vec![lib_pin("1", "IN", -2.54)]),
    );
    assert_eq!(p.unmatched_connected, vec!["2".to_string()]);
    assert!(p.moved_connected.is_empty());
}

#[test]
fn preview_ignores_an_unmatched_pin_nothing_is_connected_to() {
    let (engine, id) = engine_with_wired_pin_2();
    // Pin "1" is unwired, so losing it costs no connection.
    let p = change_component_preview(
        engine.document(),
        id,
        &replacement(vec![lib_pin("2", "OUT", 2.54)]),
    );
    assert!(p.is_clean(), "{p:?}");
    assert_eq!(p.mapping.unmatched, vec!["1".to_string()]);
}

#[test]
fn preview_reports_a_matched_pin_whose_tip_moved() {
    let (engine, id) = engine_with_wired_pin_2();
    // Pin "2" exists on the new part but 5.08 mm further out.
    let p = change_component_preview(
        engine.document(),
        id,
        &replacement(vec![lib_pin("1", "IN", -2.54), lib_pin("2", "OUT", 7.62)]),
    );
    assert_eq!(p.moved_connected, vec!["2".to_string()]);
    assert!(p.unmatched_connected.is_empty());
}

#[test]
fn preview_reports_a_new_pin_landing_on_a_foreign_connection() {
    let (engine, id) = engine_with_wired_pin_2();
    // The old pin "2" is matched by name to "9" elsewhere, while a new
    // pin "3" lands on the wire's end where old pin "2" used to be.
    let p = change_component_preview(
        engine.document(),
        id,
        &replacement(vec![lib_pin("9", "OUT", 9.0), lib_pin("3", "X", 2.54)]),
    );
    assert_eq!(p.gained, vec!["3".to_string()]);
}

#[test]
fn preview_reports_a_unit_the_new_part_lacks() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let mut doc = engine.document().clone();
    doc.symbols[0].unit = 3;
    doc.lib_symbols.insert(OLD.into(), lib_symbol(OLD, vec![]));
    engine.set_document(doc);
    let p = change_component_preview(engine.document(), id, &replacement(swap_pins()));
    assert_eq!(p.missing_unit, Some(3));
}

fn change(label: &str, old: &str, new: &str) -> DataChange {
    DataChange {
        label: label.into(),
        old: old.into(),
        new: new.into(),
    }
}

#[test]
fn the_preview_names_the_old_value_of_part_data_that_is_cleared_or_changed() {
    let (engine, id) = engine_with_wired_pin_2();
    let mut r = replacement(swap_pins());
    r.footprint = String::new();
    let p = change_component_preview(engine.document(), id, &r);
    assert!(
        p.changed_data.contains(&change("Footprint", "R_0603", "")),
        "{:?}",
        p.changed_data
    );
    assert!(
        p.changed_data
            .contains(&change("Value", "OLD-MPN", "NEW-MPN"))
    );
    assert!(
        p.changed_data.iter().all(|c| !c.old.is_empty()),
        "filling an empty field loses nothing: {:?}",
        p.changed_data
    );
}

#[test]
fn the_part_data_preview_covers_every_unit() {
    let (mut engine, first, _second) = engine_with_two_units();
    let mut doc = engine.document().clone();
    doc.symbols[1].footprint = "FP-OF-UNIT-2".into();
    engine.set_document(doc);
    let mut r = two_unit_replacement();
    r.footprint = String::new();
    let p = change_component_preview(engine.document(), first, &r);
    assert!(p.changed_data.contains(&change("Footprint", "R_0603", "")));
    assert!(
        p.changed_data
            .contains(&change("Footprint", "FP-OF-UNIT-2", ""))
    );
}

/// The engine of `engine_with_wired_pin_2` plus a second symbol of the same
/// drawing named `second_reference`/`second_unit`, and the first renamed.
fn two_symbols(first_ref: &str, second_ref: &str, second_unit: u32) -> (Engine, Uuid, Uuid) {
    let (engine, first) = engine_with_wired_pin_2();
    let mut doc = engine.document().clone();
    doc.symbols[0].reference = first_ref.into();
    let mut other = doc.symbols[0].clone();
    other.uuid = Uuid::from_u128(2);
    other.reference = second_ref.into();
    other.unit = second_unit;
    other.position = Point::new(60.0, 10.0);
    doc.symbols.push(other);
    (Engine::new(doc).unwrap(), first, Uuid::from_u128(2))
}

fn swap(engine: &mut Engine, id: Uuid) {
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: replacement(swap_pins()),
        })
        .unwrap();
}

#[test]
fn two_unannotated_parts_are_two_parts_and_only_the_picked_one_changes() {
    let (mut engine, first, second) = two_symbols("U?", "U?", 2);
    swap(&mut engine, first);
    let lib_of = |e: &Engine, id| {
        e.document()
            .symbols
            .iter()
            .find(|s| s.uuid == id)
            .unwrap()
            .lib_id
            .clone()
    };
    assert_eq!(lib_of(&engine, first), NEW);
    assert_eq!(lib_of(&engine, second), OLD, "the other U? is another part");
}

#[test]
fn a_duplicate_designator_with_the_same_unit_is_another_part() {
    // Two U5 symbols, both unit 1: a duplicate designator, not a second unit.
    let (mut engine, first, second) = two_symbols("U5", "U5", 1);
    swap(&mut engine, first);
    let other = engine
        .document()
        .symbols
        .iter()
        .find(|s| s.uuid == second)
        .unwrap();
    assert_eq!(other.lib_id, OLD);
    assert_eq!(other.value, "OLD-MPN");
}

#[test]
fn a_real_second_unit_under_one_designator_still_moves_with_it() {
    let (mut engine, first, _second) = two_symbols("U5", "U5", 2);
    engine
        .execute(Command::ChangeComponent {
            symbol_id: first,
            replacement: two_unit_replacement(),
        })
        .unwrap();
    assert!(engine.document().symbols.iter().all(|s| s.lib_id == NEW));
}

#[test]
fn the_lock_covers_only_the_units_of_the_picked_part() {
    // A locked duplicate-designator U5 is another part and does not block.
    let (mut engine, first, second) = two_symbols("U5", "U5", 1);
    let mut doc = engine.document().clone();
    doc.symbols
        .iter_mut()
        .find(|s| s.uuid == second)
        .unwrap()
        .locked = true;
    engine.set_document(doc);
    swap(&mut engine, first);
}

#[test]
fn a_fan_out_mapping_never_gives_two_pins_one_uuid() {
    use signex_types::schematic::{PinMapping, PinMatchedBy, PinPair};
    let (engine, _) = engine_with_wired_pin_2();
    let mut sym = engine.document().symbols[0].clone();
    let shared = Uuid::from_u128(0xD1);
    sym.pin_uuids.insert("1".into(), shared);
    let pair = |new: &str| PinPair {
        old: "1".into(),
        new: new.into(),
        by: PinMatchedBy::Number,
    };
    let mapping = PinMapping {
        pairs: vec![pair("A"), pair("B")],
        unmatched: vec![],
    };
    let shown = lib_pin("1", "IN", 0.0);
    let out = super::change_component::remap_pin_uuids(
        &sym,
        &[&shown],
        &mapping,
        &mut signex_types::object_id::SequentialIds::default(),
    );
    assert_eq!(out["A"], shared);
    assert_ne!(out["B"], shared);
}

/// Two pins sharing one uuid (as a hand-edited file can have) through a
/// swap: the first keeps it, the second gets a fresh one (#2429).
fn swap_a_shared_pin_uuid() -> (Engine, Uuid) {
    let (mut engine, id) = engine_with_wired_pin_2();
    let shared = Uuid::from_u128(0xD1);
    let mut doc = engine.document().clone();
    doc.symbols[0].pin_uuids = [("1".into(), shared), ("2".into(), shared)].into();
    engine.set_document(doc);
    // The host's source, past the fixture's own small ids.
    use signex_types::object_id::{IdSource, SequentialIds};
    let mut ids = SequentialIds::default();
    for _ in 0..0x100 {
        ids.next_id();
    }
    engine.set_id_source(Box::new(ids));
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: replacement(swap_pins()),
        })
        .expect("swap");
    (engine, shared)
}

#[test]
fn a_swap_gives_a_repeated_pin_uuid_a_fresh_one() {
    let (engine, shared) = swap_a_shared_pin_uuid();
    let pins = &engine.document().symbols[0].pin_uuids;
    assert_eq!(pins["1"], shared);
    assert_ne!(pins["2"], shared);
    assert!(!pins["2"].is_nil());
    assert_ne!(pins["2"], engine.document().symbols[0].uuid);
    assert!(
        (0x101..0x200).contains(&pins["2"].as_u128()),
        "drawn from the host's source: {}",
        pins["2"]
    );
}

fn stamp(row: u128, mpn: &str) -> RowStamp {
    RowStamp {
        mpn: Some(mpn.into()),
        version: Some("2.0".into()),
        ..RowStamp::new(Uuid::from_u128(row))
    }
}

#[test]
fn the_swap_replaces_the_value_stamp_and_undo_restores_it() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let mut doc = engine.document().clone();
    doc.symbols[0].library_stamp = Some(stamp(0x2, "OLD-MPN"));
    engine.set_document(doc);
    let mut swap = replacement(swap_pins());
    swap.stamp = Some(stamp(0xB, "NEW-MPN"));
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: swap,
        })
        .unwrap();
    assert_eq!(
        engine.document().symbols[0].library_stamp,
        Some(stamp(0xB, "NEW-MPN")),
        "the old part's stamp described another row"
    );
    engine.undo().unwrap();
    assert_eq!(
        engine.document().symbols[0].library_stamp,
        Some(stamp(0x2, "OLD-MPN"))
    );
}

#[test]
fn a_swap_to_a_part_with_no_library_leaves_no_stamp() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let mut doc = engine.document().clone();
    doc.symbols[0].library_stamp = Some(stamp(0x2, "OLD-MPN"));
    engine.set_document(doc);
    let mut swap = replacement(swap_pins());
    swap.library_id = None;
    swap.row_id = None;
    swap.stamp = Some(stamp(0xB, "NEW-MPN"));
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: swap,
        })
        .unwrap();
    assert_eq!(engine.document().symbols[0].library_stamp, None);
}

#[test]
fn the_swap_tags_the_stamp_with_the_version_it_travels_with() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let mut swap = replacement(swap_pins());
    swap.stamp = Some(RowStamp {
        version: Some("9.9".into()),
        ..stamp(0xB, "NEW-MPN")
    });
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: swap,
        })
        .unwrap();
    let part = &engine.document().symbols[0];
    assert_eq!(part.library_version, "2.0");
    assert!(
        part.valid_stamp().is_some(),
        "the stamp matches the version"
    );
}

#[test]
fn a_swap_to_an_embedded_ref_held_by_another_body_is_refused_and_changes_nothing() {
    let (mut engine, id) = engine_with_wired_pin_2();
    let r = replacement(swap_pins());
    let mut squatter = r.lib_symbol.clone();
    squatter.description = "squatter".into();
    // The ref is taken by a body with other content (as only a hash
    // collision could do); embedding is skipped when the key is present, so
    // the check has to run anyway.
    let mut doc = engine.document().clone();
    doc.lib_symbols.insert(r.lib_symbol.body_ref(), squatter);
    engine.set_document(doc);
    let before = engine.document().clone();
    let err = engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: r,
        })
        .expect_err("collision");
    assert!(
        matches!(err, EngineError::LibSymbolBodyCollision(_)),
        "{err}"
    );
    assert_eq!(engine.document().symbols, before.symbols);
    assert!(
        engine
            .document()
            .lib_symbols
            .shares_storage_with(&before.lib_symbols)
    );
}

/// U1 of `engine_with_wired_pin_2` with a user note and an MPN the new part
/// also supplies.
fn engine_with_user_parameters() -> (Engine, Uuid) {
    let (engine, id) = engine_with_wired_pin_2();
    let mut sheet = engine.document().clone();
    let fields = &mut sheet.symbols[0].fields;
    fields.insert("Note".into(), "FB divider, sets 3.3 V".into());
    fields.insert("MPN".into(), "OLD-MPN".into());
    (Engine::new(sheet).unwrap(), id)
}

#[test]
fn user_parameters_are_the_ones_the_new_part_does_not_supply() {
    let (engine, id) = engine_with_user_parameters();
    let names = replacement(swap_pins()).user_parameters(engine.document(), id);
    assert_eq!(names, ["Note", "Tolerance"], "MPN comes from the new part");
}

#[test]
fn the_swap_keeps_exactly_the_ticked_user_parameters_and_replaces_library_fields() {
    let (mut engine, id) = engine_with_user_parameters();
    let swap =
        replacement(swap_pins()).keeping_parameters(engine.document(), id, &["Note".to_string()]);
    engine
        .execute(Command::ChangeComponent {
            symbol_id: id,
            replacement: swap,
        })
        .unwrap();
    let sym = &engine.document().symbols[0];
    assert_eq!(
        sym.fields.get("Note").map(String::as_str),
        Some("FB divider, sets 3.3 V")
    );
    assert!(!sym.fields.contains_key("Tolerance"), "unticked: cleared");
    assert_eq!(sym.fields.get("MPN").map(String::as_str), Some("NEW-MPN"));
    assert_eq!(sym.footprint, "L:FP-NEW");
    engine.undo().unwrap();
    let back = &engine.document().symbols[0];
    assert_eq!(back.fields.get("Tolerance").map(String::as_str), Some("1%"));
}

#[test]
fn keeping_every_user_parameter_is_the_plain_swap() {
    let (engine, id) = engine_with_user_parameters();
    let all = replacement(swap_pins()).user_parameters(engine.document(), id);
    let kept = replacement(swap_pins()).keeping_parameters(engine.document(), id, &all);
    assert_eq!(kept.fields, replacement(swap_pins()).fields);
}

#[test]
fn several_parts_change_in_one_batch_as_one_undo_step() {
    let (engine, first) = engine_with_wired_pin_2();
    let mut sheet = engine.document().clone();
    let second = Uuid::from_u128(2);
    let mut copy = sheet.symbols[0].clone();
    copy.uuid = second;
    copy.reference = "U2".into();
    copy.position = Point::new(40.0, 10.0);
    sheet.symbols.push(copy);
    let mut engine = Engine::new(sheet).unwrap();
    engine
        .execute_batch([first, second].map(|symbol_id| Command::ChangeComponent {
            symbol_id,
            replacement: replacement(swap_pins()),
        }))
        .unwrap();
    assert!(engine.document().symbols.iter().all(|s| s.lib_id == NEW));
    engine.undo().unwrap();
    assert!(engine.document().symbols.iter().all(|s| s.lib_id == OLD));
    assert!(!engine.can_undo());
}
