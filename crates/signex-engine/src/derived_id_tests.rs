//! Objects the engine derives during a command (#2429, ADR-0006): the
//! rubber band's new wires, junction autoplace, automatic sheet entries, the
//! copy fragment and a new child sheet's labels. Each scenario runs the real
//! entry point and checks the new objects' ids: never nil, never an id the
//! sheet already uses.

use std::collections::HashSet;

use signex_types::schematic::{
    ChildSheet, Point, SchematicSheet, SelectedItem, SelectedKind, Wire,
};
use uuid::Uuid;

use crate::command::SheetPort;
use crate::rubber_band_tests::{
    add_label, add_resistor, add_wire, mv, series_fixture, symbol_item,
};
use crate::test_support::test_sheet;
use crate::{Command, Engine};

/// Every object id of the kinds these scenarios add.
fn object_ids(sheet: &SchematicSheet) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = sheet.wires.iter().map(|w| w.uuid).collect();
    ids.extend(sheet.junctions.iter().map(|j| j.uuid));
    ids.extend(sheet.labels.iter().map(|l| l.uuid));
    ids.extend(sheet.symbols.iter().map(|s| s.uuid));
    for child in &sheet.child_sheets {
        ids.push(child.uuid);
        ids.extend(child.pins.iter().map(|p| p.uuid));
    }
    ids
}

/// The ids `after` holds that `before` did not, once every id of `after` is
/// checked to be non-nil and used once.
fn new_ids(site: &str, before: &SchematicSheet, after: &SchematicSheet) -> Vec<Uuid> {
    let ids = object_ids(after);
    let unique: HashSet<&Uuid> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "{site}: an id is used twice");
    assert!(!ids.contains(&Uuid::nil()), "{site}: a nil id");
    let old: HashSet<Uuid> = object_ids(before).into_iter().collect();
    ids.into_iter().filter(|id| !old.contains(id)).collect()
}

/// R1 moves down off its wires' row: each wire bends, a new leg per wire
/// (`Env::apply_plan`).
fn bend() -> (SchematicSheet, Engine) {
    let (mut engine, r1, _) = series_fixture();
    let before = engine.document().clone();
    mv(&mut engine, vec![symbol_item(r1)], 0.0, 10.0, true);
    (before, engine)
}

/// A pin on a label moves away: a new path from the label (`Env::add_path`).
fn new_path() -> (SchematicSheet, Engine) {
    let mut sheet = test_sheet();
    let r1 = add_resistor(&mut sheet, "R1", Point::new(60.0, 50.0));
    add_label(&mut sheet, "SIG", (55.0, 50.0));
    let mut engine = Engine::new(sheet).expect("engine");
    let before = engine.document().clone();
    mv(&mut engine, vec![symbol_item(r1)], 10.0, 7.5, true);
    (before, engine)
}

/// A shrinking move with a label on the dragged end: the new path overlaps
/// the old wire and the overlap is re-cut (`Env::merge_overlaps`).
fn merged_overlap() -> (SchematicSheet, Engine) {
    let mut sheet = test_sheet();
    let r1 = add_resistor(&mut sheet, "R1", Point::new(50.0, 50.0));
    add_wire(&mut sheet, (30.0, 50.0), (45.0, 50.0));
    add_label(&mut sheet, "VCC", (45.0, 50.0));
    let mut engine = Engine::new(sheet).expect("engine");
    let before = engine.document().clone();
    mv(&mut engine, vec![symbol_item(r1)], -7.5, 0.0, true);
    (before, engine)
}

/// A wire drawn to end on another one's middle: a junction dot is minted
/// (`autoplace::junction_at`).
fn autoplaced_dot() -> (SchematicSheet, Engine) {
    let mut sheet = test_sheet();
    add_wire(&mut sheet, (0.0, 0.0), (20.0, 0.0));
    let mut engine = Engine::new(sheet).expect("engine");
    let before = engine.document().clone();
    let wire = Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(10.0, 0.0),
        end: Point::new(10.0, 10.0),
        ..Default::default()
    };
    engine
        .execute(Command::PlaceWireSegment { wire })
        .expect("place");
    (before, engine)
}

fn child_sheet() -> ChildSheet {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0xC0),
        "name": "Child",
        "filename": "child.snxsch",
        "position": {"x": 10.0, "y": 20.0},
        "size": [30.0, 30.0],
    }))
    .expect("a child sheet")
}

/// Two ports the symbol has no entry for: one automatic entry each
/// (`sheet::reconcile_child_sheet_pins`).
fn reconciled_entries() -> (SchematicSheet, Engine) {
    let mut sheet = test_sheet();
    sheet.child_sheets.push(child_sheet());
    let mut engine = Engine::new(sheet).expect("engine");
    let before = engine.document().clone();
    let port = |name: &str| SheetPort {
        name: name.to_string(),
        direction: "input".to_string(),
    };
    engine
        .execute(Command::ReconcileChildSheetPins {
            child_filename: "child.snxsch".to_string(),
            ports: vec![port("SDA"), port("SCL")],
            renames: None,
        })
        .expect("reconcile");
    (before, engine)
}

/// Runs `scenario` and checks it derived objects under fresh ids.
fn assert_fresh(site: &str, scenario: fn() -> (SchematicSheet, Engine)) {
    let (before, engine) = scenario();
    let added = new_ids(site, &before, engine.document());
    assert!(!added.is_empty(), "{site}: the scenario derives an object");
}

#[test]
fn a_bend_leg_gets_a_fresh_id() {
    assert_fresh("apply_plan", bend);
}

#[test]
fn a_new_path_gets_fresh_ids() {
    assert_fresh("add_path", new_path);
}

#[test]
fn a_re_cut_overlap_gets_fresh_ids() {
    assert_fresh("merge_overlaps", merged_overlap);
}

// `Env::trim_off_locked` mints only when a free wire sticks out on both sides
// of a locked one; no command was found that gets there, so its test drives
// the rubber band's working copy (`env/overlap.rs`).

#[test]
fn an_autoplaced_dot_gets_a_fresh_id() {
    assert_fresh("junction_at", autoplaced_dot);
}

#[test]
fn an_automatic_sheet_entry_gets_a_fresh_id() {
    assert_fresh("reconcile_child_sheet_pins", reconciled_entries);
}

#[test]
fn a_copy_fragment_has_an_id_of_its_own() {
    let (engine, r1, _) = series_fixture();
    let items = [SelectedItem::new(r1, SelectedKind::Symbol)];
    let copied = engine.copy_selection(&items, 1.27).unwrap().unwrap();
    let fragment = copied.payload.fragment();
    assert!(!fragment.uuid.is_nil());
    assert_ne!(fragment.uuid, engine.document().uuid);
}

#[test]
fn a_new_child_documents_labels_get_fresh_ids() {
    let mut symbol = child_sheet();
    for name in ["A", "B"] {
        symbol.pins.push(signex_types::schematic::SheetPin {
            uuid: Uuid::now_v7(),
            name: name.to_string(),
            direction: "input".to_string(),
            position: Point::new(10.0, 25.0),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
        });
    }
    let blank = test_sheet();
    let child = crate::child_document_for_symbol(blank.clone(), &symbol);
    assert_eq!(
        new_ids("child_document_for_symbol", &blank, &child).len(),
        2
    );
}
