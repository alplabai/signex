//! #2326: an alignment, a turn and a drawing order asked for on the agent
//! socket, each one labelled undo step of the client's on the objects it
//! names; one that changes nothing is none, and `revert` takes one back.

use serde_json::{Value, json};
use signex_types::schematic::{Point, SelectedItem, SelectedKind};

use super::{app_in, call, uid};
use crate::app::Signex;

/// Two sheets open, and the path of `a`: a part at (20, 20), a note at
/// (5, 30).
fn at_work(dir: &std::path::Path) -> (Signex, std::path::PathBuf) {
    (app_in(dir), dir.join("a.snxsch"))
}

fn places(app: &Signex, path: &std::path::Path) -> (Point, Point, f64) {
    let sheet = app.document_state.engines[path].document();
    let part = &sheet.symbols[0];
    (part.position, sheet.text_notes[0].position, part.rotation)
}

fn done(reply: Value) -> Value {
    assert_eq!(reply["status"], "answered", "{reply}");
    reply["data"].clone()
}

#[test]
fn each_command_is_one_step_of_the_client_and_revert_takes_it_back() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = at_work(dir.path());
    let document = path.display().to_string();
    let sheet = app.document_state.engines[&path].document();
    let (part, note) = (sheet.symbols[0].uuid, sheet.text_notes[0].uuid);
    // The person has something else selected, on whatever sheet they see.
    let selected = vec![SelectedItem::new(note, SelectedKind::TextNote)];
    app.interaction_state.active_canvas_mut().selected = selected.clone();
    let steps = app.document_state.engines[&path].undo_position();
    let at_first = places(&app, &path);

    for (nth, command) in ["align_left", "rotate_clockwise"].into_iter().enumerate() {
        let args = json!({"document": document, "ids": [part, note]});
        let answer = done(call(&mut app, command, args));
        assert_eq!(answer["changed"], true, "{command}: {answer}");
        let engine = &app.document_state.engines[&path];
        assert_eq!(engine.undo_position(), steps + nth + 1, "{command}");
        let labels = &app.document_state.agent_edits.labels;
        assert_eq!(labels.len(), nth + 1, "{command}");
        assert!(labels.values().any(|label| label.contains(command)));
    }
    assert_eq!(app.interaction_state.active_canvas().selected, selected);

    for _ in 0..2 {
        let engine = &app.document_state.engines[&path];
        let group = engine.next_undo_group().expect("the client's step").get();
        let args = json!({"document": document, "group": group});
        let answer = done(call(&mut app, "revert", args));
        assert_eq!(answer["reverted"], true, "{answer}");
    }
    assert_eq!(places(&app, &path), at_first);
    assert_eq!(app.document_state.engines[&path].undo_position(), steps);
}

#[test]
fn a_command_that_changes_nothing_is_no_step_and_an_unknown_id_is_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = at_work(dir.path());
    let document = path.display().to_string();
    let part = app.document_state.engines[&path].document().symbols[0].uuid;
    let steps = app.document_state.engines[&path].undo_position();

    let one = json!({"document": document, "ids": [part]});
    let answer = done(call(&mut app, "align_left", one));
    assert_eq!(answer["changed"], false, "one part is in line: {answer}");

    let nothing = json!({"document": document, "ids": [part, uid(0xdead)]});
    let reply = call(&mut app, "rotate_clockwise", nothing);
    assert_eq!(reply["status"], "refused", "{reply}");

    // Never on the person's selection: a client names the sheet.
    let selected = vec![SelectedItem::new(part, SelectedKind::Symbol)];
    app.interaction_state.active_canvas_mut().selected = selected;
    for args in [json!({}), json!({"ids": [part]})] {
        let reply = call(&mut app, "rotate_clockwise", args);
        assert_ne!(reply["status"], "answered", "{reply}");
        assert!(reply.to_string().contains("document"), "{reply}");
    }

    assert_eq!(app.document_state.engines[&path].undo_position(), steps);
    assert!(app.document_state.agent_edits.labels.is_empty());
}
