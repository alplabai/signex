//! #3290: a command run from the window prints its result line, as an
//! agent's answer does; a placement prints it when the part lands.

use signex_engine::PlacementPayload;
use signex_types::schematic::{SchematicSheet, Symbol};

use super::board_replay::{app_with_four_layers, run_logged, swapped_stack_args};
use super::fixtures::*;
use crate::app::state::PlacementKind;
use crate::app::{Message, Signex};
use crate::library::messages::LibraryMessage;

/// A part on the cursor of `path`'s sheet, armed the way a picker pick arms
/// it once its read lands (`arm_placement_session`).
fn arm_part(app: &mut Signex, path: &std::path::Path) {
    let fragment = SchematicSheet {
        symbols: vec![Symbol {
            uuid: uuid::Uuid::from_u128(900),
            lib_id: "lib:r".to_string(),
            reference: "R?".to_string(),
            unit: 1,
            ..Symbol::default()
        }],
        ..SchematicSheet::default()
    };
    app.arm_placement_session(
        PlacementPayload::new(fragment),
        path,
        PlacementKind::Part {
            prefix: "R".to_string(),
        },
    );
}

fn result_line(app: &Signex, seq: u64) -> Option<String> {
    app.ui_state
        .command_log
        .log
        .row(seq)
        .and_then(|row| row.result_line.clone())
}

#[test]
fn a_part_placed_from_the_window_prints_its_designator_and_position() {
    let (mut app, path) = app_with_parts();
    run(&mut app, "place_component");
    let seq = newest(&app).seq;
    assert_eq!(result_line(&app, seq), None, "nothing lands yet");

    arm_part(&mut app, &path);
    let _ = app.handle_placement_click(10.0, 20.0);

    let line = result_line(&app, seq).expect("the commit wrote the line");
    assert!(line.contains("designator=R3"), "{line}");
    assert!(line.contains("at=10"), "{line}");
    assert!(line.contains(",20"), "{line}");
}

#[test]
fn only_the_first_click_belongs_to_the_row() {
    let (mut app, path) = app_with_parts();
    run(&mut app, "place_component");
    let seq = newest(&app).seq;
    arm_part(&mut app, &path);
    let _ = app.handle_placement_click(10.0, 20.0);
    let _ = app.handle_placement_click(30.0, 40.0);
    let line = result_line(&app, seq).expect("a line");
    assert!(line.contains("designator=R3"), "{line}");
    assert!(!line.contains("R4"), "{line}");
}

#[test]
fn a_cancelled_placement_prints_none() {
    let (mut app, path) = app_with_parts();
    run(&mut app, "place_component");
    let seq = newest(&app).seq;
    arm_part(&mut app, &path);
    app.cancel_placement_session();
    // A click of a later session is not this row's.
    arm_part(&mut app, &path);
    let _ = app.handle_placement_click(10.0, 20.0);
    assert_eq!(result_line(&app, seq), None);
}

#[test]
fn a_picker_closed_without_a_pick_prints_none() {
    let (mut app, path) = app_with_parts();
    run(&mut app, "place_component");
    let seq = newest(&app).seq;
    assert!(
        app.library.picker.is_some(),
        "the command opened the picker"
    );
    let _ = app.update(Message::Library(LibraryMessage::ClosePicker));
    // A part armed later is not this row's.
    arm_part(&mut app, &path);
    let _ = app.handle_placement_click(10.0, 20.0);
    assert_eq!(result_line(&app, seq), None);
}

#[test]
fn a_command_run_on_the_selection_prints_how_many_it_acted_on() {
    let (mut app, _path) = app_with_parts();
    select(&mut app, &[1, 2]);
    run(&mut app, "delete_selection");
    let seq = newest(&app).seq;
    assert_eq!(result_line(&app, seq).as_deref(), Some("edits=2"));
}

#[test]
fn a_board_command_from_operands_prints_its_fields() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_four_layers(dir.path());
    let args = swapped_stack_args(&app, &path);
    let seq = run_logged(&mut app, "set_layer_stack", &args);
    let line = result_line(&app, seq).expect("the answer has a summary");
    assert!(line.contains("summary=4 copper layers"), "{line}");
}
