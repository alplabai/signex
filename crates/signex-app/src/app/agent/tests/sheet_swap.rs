//! #1261: a swap started on the schematic, asked for on the agent socket, is
//! one labelled undo step of the client's; one that changes nothing is none.

use serde_json::json;
use signex_engine::Engine;

use super::{app_in, call};
use crate::app::handlers::pcb_component::part_swap_tests::{UNIT_A, UNIT_B, sheet, tip};

#[test]
fn a_swap_is_one_step_of_the_client_and_an_empty_one_is_none() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_in(dir.path());
    let path = dir.path().join("a.snxsch");
    let before = sheet();
    let engine = Engine::new_with_path(before.clone(), Some(path.clone())).expect("a sheet");
    app.document_state.engines.insert(path.clone(), engine);
    let steps = app.document_state.engines[&path].undo_position();
    let document = path.display().to_string();

    let nothing = json!({"document": document, "ids": [UNIT_B], "pins": "3,4"});
    let reply = call(&mut app, "swap_schematic_pins", nothing);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["changed"], false, "{reply}");
    assert_eq!(app.document_state.engines[&path].undo_position(), steps);
    assert!(app.document_state.agent_edits.labels.is_empty());

    let pins = json!({"document": document, "designator": "U1", "pins": "1,2"});
    let reply = call(&mut app, "swap_schematic_pins", pins);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["changed"], true, "{reply}");
    let engine = &app.document_state.engines[&path];
    assert_eq!(engine.undo_position(), steps + 1);
    assert_eq!(
        engine.document().wires[0].start,
        tip(&before, UNIT_A, "2"),
        "pin 1's wire is on pin 2"
    );
    assert_eq!(app.document_state.agent_edits.labels.len(), 1);

    let refused = json!({"document": document, "designator": "U1", "pins": "1,3"});
    let reply = call(&mut app, "swap_schematic_pins", refused);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(app.document_state.agent_edits.labels.len(), 1);
}
