//! Device sheet symbols (#3511): the port check against the library sheet,
//! Update from Library and its undo, and the symbol built for placement.

use signex_types::object_id::SequentialIds;
use signex_types::schematic::{
    ChildSheet, Label, LabelType, LibrarySheetLink, Point, SchematicSheet, SheetPin,
};

use crate::{
    Command, DevicePortChanges, Engine, MIN_CHILD_SHEET_EDGE_MM, device_port_changes,
    device_sheet_symbol, update_from_library_command,
};

const PATH: &str = "devices/buck/buck.snxsch";

fn link() -> LibrarySheetLink {
    LibrarySheetLink {
        library: "power".to_string(),
        path: PATH.to_string(),
        sheet_uuid: uuid::Uuid::from_u128(0xd1ce),
    }
}

/// A library device sheet exposing one Hierarchical port per `(name,
/// direction)`.
fn library_sheet(ports: &[(&str, &str)]) -> SchematicSheet {
    let labels = ports
        .iter()
        .enumerate()
        .map(|(row, (name, direction))| Label {
            shape: direction.to_string(),
            ..Label::new(
                *name,
                Point::new(10.0, 10.0 + 5.08 * row as f64),
                LabelType::Hierarchical,
            )
        })
        .collect();
    SchematicSheet {
        labels,
        ..SchematicSheet::default()
    }
}

fn dragged(library: &SchematicSheet) -> ChildSheet {
    device_sheet_symbol(
        library,
        link(),
        "U1",
        (Point::new(100.0, 50.0), Point::new(130.0, 100.0)),
        &mut SequentialIds::default(),
    )
}

fn entry<'a>(symbol: &'a ChildSheet, name: &str) -> Option<&'a SheetPin> {
    symbol.pins.iter().find(|pin| pin.name == name)
}

fn version_1() -> SchematicSheet {
    library_sheet(&[("A", "input"), ("B", "output"), ("C", "input")])
}

/// `A` stays, `B` turns into an input, `C` is gone and `D` is new.
fn version_2() -> SchematicSheet {
    library_sheet(&[("A", "input"), ("B", "input"), ("D", "output")])
}

#[test]
fn a_symbol_matching_its_library_sheet_has_no_changes_and_no_command() {
    let library = version_1();
    let symbol = dragged(&library);
    assert!(device_port_changes(&symbol, &library).is_empty());
    assert!(update_from_library_command(&symbol, &library).is_none());
}

#[test]
fn an_added_a_removed_and_a_changed_direction_port_are_each_detected() {
    let symbol = dragged(&version_1());
    let changes = device_port_changes(&symbol, &version_2());
    assert_eq!(
        changes,
        DevicePortChanges {
            added: vec!["D".to_string()],
            removed: vec!["C".to_string()],
            changed: vec!["B".to_string()],
        }
    );
    assert!(!changes.is_empty());
}

#[test]
fn update_from_library_keeps_adds_and_drops_entries_in_one_undo_step() {
    let symbol = dragged(&version_1());
    let a = entry(&symbol, "A").expect("A").clone();
    let b = entry(&symbol, "B").expect("B").clone();
    let library = version_2();
    let command = update_from_library_command(&symbol, &library).expect("a difference");
    let parent = SchematicSheet {
        child_sheets: vec![symbol],
        ..SchematicSheet::default()
    };
    let mut engine = Engine::new(parent).expect("engine");
    let old = engine.document().child_sheets.clone();
    assert!(engine.execute(command).expect("update").changed);

    let updated = engine.document().child_sheets[0].clone();
    let kept_a = entry(&updated, "A").expect("A kept");
    assert_eq!((kept_a.uuid, kept_a.position), (a.uuid, a.position));
    let kept_b = entry(&updated, "B").expect("B kept");
    assert_eq!((kept_b.uuid, kept_b.position), (b.uuid, b.position));
    assert_eq!(kept_b.direction, "input", "B takes the port's direction");
    assert!(entry(&updated, "C").is_none(), "C's entry is dropped");
    let added = entry(&updated, "D").expect("D gets an entry");
    assert_eq!(added.direction, "output");
    assert_eq!(updated.pins.len(), 3);
    assert!(device_port_changes(&updated, &library).is_empty());

    engine.undo().expect("undo").expect("one step recorded");
    assert_eq!(engine.document().child_sheets, old);
    assert!(
        engine.undo().expect("undo").is_none(),
        "the update is one step"
    );
    engine.redo().expect("redo").expect("the step again");
    assert_eq!(engine.document().child_sheets, vec![updated]);
}

#[test]
fn an_update_drops_a_hand_placed_entry_with_no_port() {
    let library = version_1();
    let mut symbol = dragged(&library);
    symbol.pins.push(SheetPin {
        uuid: uuid::Uuid::from_u128(0xa11),
        name: "EXTRA".to_string(),
        direction: "input".to_string(),
        position: Point::new(100.0, 90.0),
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    });
    let changes = device_port_changes(&symbol, &library);
    assert_eq!(changes.removed, vec!["EXTRA".to_string()]);
    let command = update_from_library_command(&symbol, &library).expect("a difference");
    let mut engine = Engine::new(SchematicSheet {
        child_sheets: vec![symbol],
        ..SchematicSheet::default()
    })
    .expect("engine");
    assert!(engine.execute(command).expect("update").changed);
    assert!(entry(&engine.document().child_sheets[0], "EXTRA").is_none());
}

#[test]
fn an_update_for_an_unknown_symbol_changes_nothing() {
    let mut engine = Engine::new(SchematicSheet::default()).expect("engine");
    let command = Command::ApplyLibrarySheetPorts {
        sheet_id: uuid::Uuid::from_u128(0x404),
        ports: Vec::new(),
    };
    assert!(!engine.execute(command).expect("no-op").changed);
}

#[test]
fn a_click_placed_device_symbol_is_linked_named_and_fitted_to_its_ports() {
    let library = version_1();
    let at = Point::new(40.0, 20.0);
    let symbol = device_sheet_symbol(
        &library,
        link(),
        "U7",
        (at, at),
        &mut SequentialIds::default(),
    );
    assert_eq!(symbol.library_sheet, Some(link()));
    assert_eq!(symbol.filename, PATH);
    assert_eq!(symbol.name, "U7");
    assert_eq!((symbol.position.x, symbol.position.y), (at.x, at.y));
    assert!(symbol.size.0 >= MIN_CHILD_SHEET_EDGE_MM);
    assert!(symbol.size.1 >= MIN_CHILD_SHEET_EDGE_MM);
    let mut names: Vec<&str> = symbol.pins.iter().map(|pin| pin.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["A", "B", "C"]);
}

#[test]
fn a_dragged_device_symbol_spans_its_corners_with_outputs_on_the_right_edge() {
    let symbol = dragged(&version_1());
    assert_eq!((symbol.position.x, symbol.position.y), (100.0, 50.0));
    assert_eq!(symbol.size, (30.0, 50.0));
    let output = entry(&symbol, "B").expect("B");
    assert_eq!(output.position.x, 130.0);
    assert!(
        symbol
            .pins
            .iter()
            .filter(|pin| pin.direction != "output")
            .all(|pin| pin.position.x == 100.0)
    );
}

/// The library sheet is a shared borrow in every function here, so the
/// compiler already forbids writing it; this checks the value too.
#[test]
fn the_library_sheet_is_never_written() {
    let library = version_2();
    let before = format!("{library:?}");
    let symbol = dragged(&version_1());
    assert!(!device_port_changes(&symbol, &library).is_empty());
    assert!(update_from_library_command(&symbol, &library).is_some());
    let placed = device_sheet_symbol(
        &library,
        link(),
        "U2",
        (Point::new(0.0, 0.0), Point::new(0.0, 0.0)),
        &mut SequentialIds::default(),
    );
    assert_eq!(placed.pins.len(), 3);
    assert_eq!(format!("{library:?}"), before);
}
